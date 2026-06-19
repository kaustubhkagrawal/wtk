use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;

use anyhow::{Context, Result, anyhow, bail};

use crate::config::{ConfigBundle, HookEvent, WorktreeConfig};
use crate::template::render_commands;

pub fn run_configured_commands<F>(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    select_commands: F,
    dry_run: bool,
) -> Result<()>
where
    F: Fn(&WorktreeConfig) -> Result<Vec<String>>,
{
    let jobs = worktrees
        .iter()
        .map(|worktree| {
            let commands = select_commands(worktree)?;
            if commands.is_empty() {
                bail!(
                    "No configured commands found for worktree '{}'.",
                    worktree.name
                );
            }
            Ok(PreparedJob {
                worktree: worktree.clone(),
                cwd: worktree.path.clone(),
                commands,
                announce_prefix: "$".to_string(),
            })
        })
        .collect::<Result<Vec<_>>>()?;

    run_jobs(bundle, jobs, dry_run)
}

pub fn run_shell_command(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    args: &[String],
    dry_run: bool,
) -> Result<()> {
    let shell_command = join_shell_words(args);
    let jobs = worktrees
        .iter()
        .cloned()
        .map(|worktree| PreparedJob {
            cwd: worktree.path.clone(),
            worktree,
            commands: vec![shell_command.clone()],
            announce_prefix: "$".to_string(),
        })
        .collect::<Vec<_>>();

    run_jobs(bundle, jobs, dry_run)
}

pub fn run_shell_expression(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    command: &str,
    dry_run: bool,
) -> Result<()> {
    let jobs = worktrees
        .iter()
        .cloned()
        .map(|worktree| PreparedJob {
            cwd: worktree.path.clone(),
            worktree,
            commands: vec![command.to_string()],
            announce_prefix: "$".to_string(),
        })
        .collect::<Vec<_>>();

    run_jobs(bundle, jobs, dry_run)
}

pub fn run_hook_commands(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    event: HookEvent,
    dry_run: bool,
) -> Result<()> {
    let jobs = worktrees
        .iter()
        .filter_map(|worktree| {
            worktree.hooks.get(&event).map(|commands| PreparedJob {
                worktree: worktree.clone(),
                cwd: if event.runs_in_repo_root() {
                    bundle.repo_root.clone()
                } else {
                    worktree.path.clone()
                },
                commands: commands.clone(),
                announce_prefix: format!("hook {}:", event.key()),
            })
        })
        .collect::<Vec<_>>();

    run_jobs(bundle, jobs, dry_run)
}

struct PreparedJob {
    worktree: WorktreeConfig,
    cwd: PathBuf,
    commands: Vec<String>,
    announce_prefix: String,
}

fn run_jobs(bundle: &ConfigBundle, jobs: Vec<PreparedJob>, dry_run: bool) -> Result<()> {
    let output_lock = Arc::new(Mutex::new(()));
    let mut handles = Vec::new();

    for job in jobs {
        let PreparedJob {
            worktree,
            cwd,
            commands: raw_commands,
            announce_prefix,
        } = job;
        let rendered = render_commands(bundle, &worktree, &raw_commands)?;
        let command_text = rendered.join(" && ");

        if dry_run {
            println!("[{}] {} {}", worktree.name, announce_prefix, command_text);
            continue;
        }

        let shell = bundle.shell.clone();
        let env_map = worktree.env.clone();
        let name = worktree.name.clone();
        let output_lock = Arc::clone(&output_lock);
        let announce_prefix = announce_prefix.clone();

        let handle = thread::spawn(move || -> Result<()> {
            print_locked(
                &output_lock,
                &format!("[{name}] {announce_prefix} {command_text}"),
                false,
            );

            let mut child = Command::new(&shell)
                .arg("-lc")
                .arg(&command_text)
                .current_dir(&cwd)
                .envs(flatten_env(&env_map))
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
                .with_context(|| format!("Failed to start command in {}", cwd.display()))?;

            let stdout = child.stdout.take().context("Failed to capture stdout.")?;
            let stderr = child.stderr.take().context("Failed to capture stderr.")?;

            let stdout_lock = Arc::clone(&output_lock);
            let stderr_lock = Arc::clone(&output_lock);
            let stdout_name = name.clone();
            let stderr_name = name.clone();

            let stdout_thread =
                thread::spawn(move || stream_lines(stdout, stdout_lock, stdout_name, false));
            let stderr_thread =
                thread::spawn(move || stream_lines(stderr, stderr_lock, stderr_name, true));

            let status = child.wait()?;
            stdout_thread
                .join()
                .map_err(|_| anyhow!("stdout thread panicked"))??;
            stderr_thread
                .join()
                .map_err(|_| anyhow!("stderr thread panicked"))??;

            if !status.success() {
                bail!("[{name}] exited with status {status}");
            }

            Ok(())
        });

        handles.push(handle);
    }

    let mut failures = Vec::new();

    for handle in handles {
        match handle.join() {
            Ok(Ok(())) => {}
            Ok(Err(error)) => failures.push(error.to_string()),
            Err(_) => failures.push("worker thread panicked".to_string()),
        }
    }

    if failures.is_empty() {
        Ok(())
    } else {
        Err(anyhow!(failures.join("\n")))
    }
}

fn stream_lines<R: std::io::Read>(
    reader: R,
    lock: Arc<Mutex<()>>,
    name: String,
    is_stderr: bool,
) -> Result<()> {
    let buffered = BufReader::new(reader);

    for line in buffered.lines() {
        let line = line?;
        let prefix = if is_stderr {
            format!("[{name}] ! {line}")
        } else {
            format!("[{name}] {line}")
        };
        print_locked(&lock, &prefix, is_stderr);
    }

    Ok(())
}

fn print_locked(lock: &Arc<Mutex<()>>, message: &str, is_stderr: bool) {
    let _guard = lock.lock().expect("output lock poisoned");

    if is_stderr {
        eprintln!("{message}");
    } else {
        println!("{message}");
    }

    let _ = std::io::stdout().flush();
    let _ = std::io::stderr().flush();
}

fn flatten_env(env_map: &BTreeMap<String, String>) -> BTreeMap<String, String> {
    let mut flattened = std::env::vars().collect::<BTreeMap<_, _>>();

    for (key, value) in env_map {
        flattened.insert(key.clone(), value.clone());
    }

    flattened
}

fn join_shell_words(args: &[String]) -> String {
    args.iter()
        .map(|arg| shell_escape(arg))
        .collect::<Vec<_>>()
        .join(" ")
}

fn shell_escape(value: &str) -> String {
    if value.chars().all(|character| {
        character.is_ascii_alphanumeric()
            || character == '-'
            || character == '_'
            || character == '/'
            || character == '.'
    }) {
        return value.to_string();
    }

    format!("'{}'", value.replace('\'', r#"'\''"#))
}

pub fn run_interactive_command(
    _bundle: &ConfigBundle,
    worktree: &WorktreeConfig,
    command_str: &str,
    args: &[String],
    dry_run: bool,
) -> Result<()> {
    if dry_run {
        println!("[{}] $ {} {}", worktree.name, command_str, args.join(" "));
        return Ok(());
    }

    let mut cmd = Command::new(command_str);
    cmd.args(args)
        .current_dir(&worktree.path)
        .envs(flatten_env(&worktree.env));

    let status = cmd.status().with_context(|| {
        format!(
            "Failed to run interactive command {} in {}",
            command_str,
            worktree.path.display()
        )
    })?;

    if !status.success() {
        bail!("Interactive command exited with status: {}", status);
    }
    Ok(())
}
