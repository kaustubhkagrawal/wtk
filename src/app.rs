use std::collections::BTreeSet;
use std::env;
use std::ffi::OsString;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use clap::{Args, CommandFactory, Parser, Subcommand};
use clap_complete::{Shell, generate};

use crate::config::{
    AddWorktreeOptions, CONFIG_DIR_NAME, ConfigBundle, HookEvent, HookTrustState, WorktreeConfig,
    add_worktree_to_config, load_config_bundle, remove_trusted_hook_fingerprint,
    remove_worktree_from_config, rename_worktree_in_config, sample_config,
    save_trusted_hook_fingerprint,
};
use crate::copy::copy_project_files;
use crate::git::{
    BranchStatus, GitWorktreeEntry, GitWorktreeMap, RemoveOutcome, branch_status,
    discover_repo_root, ensure_worktree, find_git_root_from, list_git_worktrees,
    move_worktree_path, prune_worktrees, remove_worktree, rename_branch,
};
use crate::runner::{
    run_configured_commands, run_hook_commands, run_shell_command, run_shell_expression,
    run_interactive_command,
};
use crate::tui::run_tui;

const HELP_TEXT: &str = "\
wtk

Usage:
  wtk <worktree> <command...>
  wtk <worktree> up [--copy] [--setup] [--dry-run]
  wtk <worktree> copy [--dry-run] [-- <pattern...>]
  wtk <worktree> rm [--delete-branch] [--force] [--dry-run]
  wtk <worktree> setup [--dry-run]
  wtk <worktree> run [--dry-run]
  wtk <worktree> task <task-name> [--dry-run]
  wtk <worktree> shell [--dry-run] <command>
  wtk add <name> [--repo <path>] [--copy-from <name>] [--local] [--branch <name>] [--from <ref>] [--path <path>] [--up] [--dry-run]
  wtk exec <selector> [--repo <path>] [--dry-run] [--shell <command> | -- <command...>]
  wtk path <selector> [--repo <path>]
  wtk prune [--repo <path>] [--dry-run]
  wtk reconcile [--repo <path>] [--porcelain] [--drop-missing] [--adopt-unmanaged] [--local] [--dry-run]
  wtk rename <old> <new> [--repo <path>]
  wtk drop <name> [--repo <path>] [--rm] [--delete-branch] [--force]
  wtk list [--repo <path>] [--porcelain]
  wtk ui [--repo <path>]
  wtk init [--repo <path>] [--force]
  wtk doctor [--repo <path>]
  wtk trust [--repo <path>] [--yes]
  wtk untrust [--repo <path>]
  wtk clean [--repo <path>] [--merged] [--dry-run]
  wtk mcp print <client> [--repo <path>]
  wtk completion <shell>
  wtk shell-init <shell>

Selectors:
  alpha
  alpha,beta
  all
  *

Notes:
  Proxy commands only work from inside a configured git repository.
  Config lives in .wtk/config.toml with optional .wtk/config.local.toml overrides.
";

#[derive(Parser, Debug)]
#[command(
    name = "wtk",
    version,
    about = "Repo-scoped git worktree proxy and manager."
)]
struct Cli {
    #[command(subcommand)]
    command: Option<ManagementCommand>,
}

#[derive(Subcommand, Debug)]
enum ManagementCommand {
    Init(InitArgs),
    Add(AddArgs),
    Exec(ExecArgs),
    Path(PathArgs),
    Prune(PruneArgs),
    Reconcile(ReconcileArgs),
    Rename(RenameArgs),
    Drop(DropArgs),
    List(ListArgs),
    Ui(RepoArgs),
    Doctor(RepoArgs),
    Trust(TrustArgs),
    Untrust(RepoArgs),
    Mcp(McpArgs),
    Clean(CleanArgs),
    /// Generate shell completion scripts
    Completion(CompletionArgs),
    /// Generate shell integration (wtk-cd function)
    ShellInit(ShellInitArgs),
}

#[derive(Args, Debug)]
struct CompletionArgs {
    /// Shell to generate completions for (bash, zsh, fish)
    shell: Shell,
}

#[derive(Args, Debug)]
struct ShellInitArgs {
    /// Shell to generate integration for (bash, zsh, fish)
    shell: Shell,
}

#[derive(Args, Debug)]
struct CleanArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    /// Remove worktrees whose branches are merged into trunk (local check)
    #[arg(long)]
    merged: bool,
    /// Remove worktrees whose PRs/MRs are closed or merged on the remote forge
    #[arg(long)]
    closed: bool,
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args, Debug)]
struct RepoArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct ListArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    porcelain: bool,
}

#[derive(Args, Debug)]
struct InitArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct AddArgs {
    name: String,
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    copy_from: Option<String>,
    #[arg(long)]
    local: bool,
    #[arg(long)]
    branch: Option<String>,
    #[arg(long)]
    from: Option<String>,
    #[arg(long)]
    path: Option<String>,
    #[arg(long)]
    up: bool,
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args, Debug)]
struct ExecArgs {
    selector: String,
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
    #[arg(long, conflicts_with = "command")]
    shell: Option<String>,
    #[arg(trailing_var_arg = true, allow_hyphen_values = true)]
    command: Vec<String>,
}

#[derive(Args, Debug)]
struct PathArgs {
    selector: String,
    #[arg(long)]
    repo: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct PruneArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args, Debug)]
struct ReconcileArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    porcelain: bool,
    #[arg(long)]
    drop_missing: bool,
    #[arg(long)]
    adopt_unmanaged: bool,
    #[arg(long)]
    local: bool,
    #[arg(long)]
    dry_run: bool,
}

#[derive(Args, Debug)]
struct RenameArgs {
    old_name: String,
    new_name: String,
    #[arg(long)]
    repo: Option<PathBuf>,
}

#[derive(Args, Debug)]
struct DropArgs {
    name: String,
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    rm: bool,
    #[arg(long)]
    delete_branch: bool,
    #[arg(long)]
    force: bool,
}

#[derive(Args, Debug)]
struct TrustArgs {
    #[arg(long)]
    repo: Option<PathBuf>,
    #[arg(long)]
    yes: bool,
}

#[derive(Args, Debug)]
struct McpArgs {
    #[command(subcommand)]
    command: McpSubcommand,
}

#[derive(Subcommand, Debug)]
enum McpSubcommand {
    Print(McpPrintArgs),
}

#[derive(Args, Debug)]
struct McpPrintArgs {
    client: String,
    #[arg(long)]
    repo: Option<PathBuf>,
}

#[derive(Debug, Clone)]
enum ProxyAction {
    Help,
    Inspect,
    Up {
        setup: bool,
        copy: bool,
        dry_run: bool,
    },
    Copy {
        patterns: Vec<String>,
        dry_run: bool,
    },
    Remove {
        delete_branch: bool,
        force: bool,
        dry_run: bool,
    },
    Setup {
        dry_run: bool,
    },
    Run {
        dry_run: bool,
    },
    Task {
        task_name: String,
        dry_run: bool,
    },
    ShellText {
        command: String,
        dry_run: bool,
    },
    Shell {
        args: Vec<String>,
        dry_run: bool,
    },
    Editor {
        dry_run: bool,
    },
    Ai {
        dry_run: bool,
    },
}

#[derive(Debug, Clone)]
struct ProxyRequest {
    selector: String,
    action: ProxyAction,
}

#[derive(Debug)]
struct RepoContext {
    bundle: ConfigBundle,
}

#[derive(Debug, Clone)]
struct DriftState {
    missing_configured: Vec<WorktreeConfig>,
    unmanaged_git: Vec<GitWorktreeEntry>,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ReconcileActionOptions {
    pub porcelain: bool,
    pub drop_missing: bool,
    pub adopt_unmanaged: bool,
    pub local: bool,
    pub dry_run: bool,
}

pub fn run() -> Result<()> {
    let raw_args: Vec<String> = env::args().collect();

    if raw_args.len() <= 1 {
        println!("{HELP_TEXT}");
        return Ok(());
    }

    if raw_args.len() == 2 && matches!(raw_args[1].as_str(), "--help" | "-h" | "help") {
        println!("{HELP_TEXT}");
        return Ok(());
    }

    if let Some(request) = try_parse_proxy_request(&raw_args[1..])? {
        if matches!(request.action, ProxyAction::Help) {
            println!("{HELP_TEXT}");
            return Ok(());
        }
        return run_proxy(request);
    }

    let cli = Cli::parse();

    match cli.command {
        Some(ManagementCommand::Init(args)) => handle_init(args),
        Some(ManagementCommand::Add(args)) => handle_add(args),
        Some(ManagementCommand::Exec(args)) => handle_exec(args),
        Some(ManagementCommand::Path(args)) => handle_path(args),
        Some(ManagementCommand::Prune(args)) => handle_prune(args),
        Some(ManagementCommand::Reconcile(args)) => handle_reconcile(args),
        Some(ManagementCommand::Rename(args)) => handle_rename(args),
        Some(ManagementCommand::Drop(args)) => handle_drop(args),
        Some(ManagementCommand::List(args)) => handle_list(args),
        Some(ManagementCommand::Ui(args)) => handle_ui(args),
        Some(ManagementCommand::Doctor(args)) => handle_doctor(args),
        Some(ManagementCommand::Trust(args)) => handle_trust(args),
        Some(ManagementCommand::Untrust(args)) => handle_untrust(args),
        Some(ManagementCommand::Mcp(args)) => handle_mcp(args),
        Some(ManagementCommand::Clean(args)) => handle_clean(args),
        Some(ManagementCommand::Completion(args)) => handle_completion(args),
        Some(ManagementCommand::ShellInit(args)) => handle_shell_init(args),
        None => {
            println!("{HELP_TEXT}");
            Ok(())
        }
    }
}

fn try_parse_proxy_request(args: &[String]) -> Result<Option<ProxyRequest>> {
    if args.is_empty() {
        return Ok(None);
    }

    let first = args[0].as_str();
    let management_words: BTreeSet<&str> = [
        "init",
        "list",
        "add",
        "exec",
        "path",
        "prune",
        "reconcile",
        "rename",
        "drop",
        "ui",
        "doctor",
        "trust",
        "untrust",
        "mcp",
        "clean",
        "completion",
        "shell-init",
        "help",
        "--help",
        "-h",
        "--version",
        "-V",
    ]
    .into_iter()
    .collect();

    if first.starts_with('-') || management_words.contains(first) {
        return Ok(None);
    }

    let selector = first.to_string();

    if args.len() == 1 {
        return Ok(Some(ProxyRequest {
            selector,
            action: ProxyAction::Inspect,
        }));
    }

    if matches!(args[1].as_str(), "--help" | "-h") {
        return Ok(Some(ProxyRequest {
            selector,
            action: ProxyAction::Help,
        }));
    }

    let verb = args[1].as_str();
    let tail = &args[2..];

    let request = match verb {
        "up" => {
            let (dry_run, setup, copy, remainder) = parse_flags(tail, true, true)?;
            if !remainder.is_empty() {
                bail!("'up' does not accept extra arguments after flags.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Up {
                    setup,
                    copy,
                    dry_run,
                },
            }
        }
        "copy" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            let patterns = strip_pattern_separator(remainder);
            ProxyRequest {
                selector,
                action: ProxyAction::Copy { patterns, dry_run },
            }
        }
        "rm" => {
            let (dry_run, delete_branch, force, remainder) = parse_remove_flags(tail)?;
            if !remainder.is_empty() {
                bail!("'rm' does not accept extra arguments after flags.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Remove {
                    delete_branch,
                    force,
                    dry_run,
                },
            }
        }
        "setup" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if !remainder.is_empty() {
                bail!("'setup' does not accept extra arguments after flags.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Setup { dry_run },
            }
        }
        "run" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if !remainder.is_empty() {
                bail!("'run' does not accept extra arguments after flags.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Run { dry_run },
            }
        }
        "task" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if remainder.is_empty() {
                bail!("'task' requires a task name.");
            }
            if remainder.len() > 1 {
                bail!("'task' only accepts one task name.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Task {
                    task_name: remainder[0].clone(),
                    dry_run,
                },
            }
        }
        "shell" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if remainder.len() != 1 {
                bail!("'shell' requires exactly one quoted command string.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::ShellText {
                    command: remainder[0].clone(),
                    dry_run,
                },
            }
        }
        "editor" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if !remainder.is_empty() {
                bail!("'editor' does not accept extra arguments.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Editor { dry_run },
            }
        }
        "ai" => {
            let (dry_run, _, _, remainder) = parse_flags(tail, false, false)?;
            if !remainder.is_empty() {
                bail!("'ai' does not accept extra arguments.");
            }
            ProxyRequest {
                selector,
                action: ProxyAction::Ai { dry_run },
            }
        }
        _ => {
            let (dry_run, _, _, remainder) = parse_flags(&args[1..], false, false)?;
            ProxyRequest {
                selector,
                action: ProxyAction::Shell {
                    args: remainder,
                    dry_run,
                },
            }
        }
    };

    Ok(Some(request))
}

fn parse_flags(
    args: &[String],
    allow_setup: bool,
    allow_copy: bool,
) -> Result<(bool, bool, bool, Vec<String>)> {
    let mut dry_run = false;
    let mut setup = false;
    let mut copy = false;
    let mut remaining = Vec::new();

    for arg in args {
        if arg == "--dry-run" {
            dry_run = true;
            continue;
        }

        if allow_setup && arg == "--setup" {
            setup = true;
            continue;
        }

        if allow_copy && arg == "--copy" {
            copy = true;
            continue;
        }

        remaining.push(arg.clone());
    }

    Ok((dry_run, setup, copy, remaining))
}

fn strip_pattern_separator(mut args: Vec<String>) -> Vec<String> {
    if args.first().map(String::as_str) == Some("--") {
        args.remove(0);
    }
    args
}

fn parse_remove_flags(args: &[String]) -> Result<(bool, bool, bool, Vec<String>)> {
    let mut dry_run = false;
    let mut delete_branch = false;
    let mut force = false;
    let mut remaining = Vec::new();

    for arg in args {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--delete-branch" => delete_branch = true,
            "--force" => force = true,
            _ => remaining.push(arg.clone()),
        }
    }

    Ok((dry_run, delete_branch, force, remaining))
}

fn run_proxy(request: ProxyRequest) -> Result<()> {
    let repo_root = discover_repo_root()
        .context("Proxy worktree commands only work inside a configured git repository.")?;
    let context = RepoContext {
        bundle: load_config_bundle(&repo_root)?,
    };

    let worktrees = select_worktrees(&context.bundle, &request.selector)?;

    match request.action {
        ProxyAction::Help => {
            println!("{HELP_TEXT}");
            Ok(())
        }
        ProxyAction::Inspect => print_worktree_statuses(&context.bundle, &worktrees),
        ProxyAction::Up {
            setup,
            copy,
            dry_run,
        } => run_up_action(&context.bundle, &worktrees, dry_run, setup, copy),
        ProxyAction::Copy { patterns, dry_run } => {
            run_copy_action(&context.bundle, &worktrees, &patterns, dry_run)
        }
        ProxyAction::Remove {
            delete_branch,
            force,
            dry_run,
        } => run_remove_action(&context.bundle, &worktrees, delete_branch, force, dry_run),
        ProxyAction::Setup { dry_run } => run_setup_action(&context.bundle, &worktrees, dry_run),
        ProxyAction::Run { dry_run } => run_run_action(&context.bundle, &worktrees, dry_run),
        ProxyAction::Task { task_name, dry_run } => {
            run_task_action(&context.bundle, &worktrees, &task_name, dry_run)
        }
        ProxyAction::ShellText { command, dry_run } => {
            run_exec_shell_expression_action(&context.bundle, &worktrees, &command, dry_run)
        }
        ProxyAction::Shell { args, dry_run } => {
            run_exec_argv_action(&context.bundle, &worktrees, &args, dry_run)
        }
        ProxyAction::Editor { dry_run } => run_editor_action(&context.bundle, &worktrees, dry_run),
        ProxyAction::Ai { dry_run } => run_ai_action(&context.bundle, &worktrees, dry_run),
    }
}

fn handle_init(args: InitArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    let config_dir = repo_root.join(CONFIG_DIR_NAME);
    let config_path = config_dir.join("config.toml");

    if config_path.exists() && !args.force {
        bail!(
            "Config already exists at {}. Use --force to overwrite it.",
            config_path.display()
        );
    }

    std::fs::create_dir_all(&config_dir).with_context(|| {
        format!(
            "Failed to create config directory at {}",
            config_dir.display()
        )
    })?;
    std::fs::write(&config_path, sample_config(&repo_root))
        .with_context(|| format!("Failed to write sample config to {}", config_path.display()))?;

    println!("Wrote {}", config_path.display());
    Ok(())
}

fn handle_add(args: AddArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    let options = AddWorktreeOptions {
        name: args.name.clone(),
        copy_from: args.copy_from.clone(),
        branch: args.branch.clone(),
        from: args.from.clone(),
        path: args.path.clone(),
        local: args.local,
    };

    if args.dry_run {
        let config_path = repo_root.join(CONFIG_DIR_NAME).join("config.toml");
        println!("Would update {}", config_path.display());
        println!(
            "Would add worktree '{}'{}{}{}{}",
            options.name,
            options
                .copy_from
                .as_deref()
                .map(|value| format!(" copy-from={value}"))
                .unwrap_or_default(),
            options
                .branch
                .as_deref()
                .map(|value| format!(" branch={value}"))
                .unwrap_or_default(),
            options
                .from
                .as_deref()
                .map(|value| format!(" from={value}"))
                .unwrap_or_default(),
            options
                .path
                .as_deref()
                .map(|value| format!(" path={value}"))
                .unwrap_or_default()
        );
        if args.up {
            println!("Would create the worktree immediately after updating config.");
        }
        return Ok(());
    }

    let config_path = add_worktree_to_config(&repo_root, options)?;

    println!("Updated {}", config_path.display());

    if args.up {
        let context = load_repo_context(Some(&repo_root))?;
        let worktrees = select_worktrees(&context.bundle, &args.name)?;
        run_up_action(&context.bundle, &worktrees, false, false, false)?;
    }

    Ok(())
}

fn handle_exec(args: ExecArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let worktrees = select_worktrees(&context.bundle, &args.selector)?;

    if let Some(command) = args.shell.as_deref() {
        return run_exec_shell_expression_action(
            &context.bundle,
            &worktrees,
            command,
            args.dry_run,
        );
    }

    run_exec_argv_action(&context.bundle, &worktrees, &args.command, args.dry_run)
}

fn handle_path(args: PathArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let worktrees = select_worktrees(&context.bundle, &args.selector)?;

    for worktree in worktrees {
        println!("{}", worktree.path.display());
    }

    Ok(())
}

fn handle_prune(args: PruneArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    println!("{}", prune_worktrees(&repo_root, args.dry_run)?);
    Ok(())
}

fn handle_clean(args: CleanArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    let context = load_repo_context(Some(&repo_root))?;
    let trunk = &context.bundle.trunk;

    if !args.merged && !args.closed {
        println!(
            "Please specify a cleanup strategy:\n  \
             --merged   Remove worktrees whose branches are merged into '{}'\n  \
             --closed   Remove worktrees whose PRs/MRs are closed or merged on the remote",
            trunk
        );
        return Ok(());
    }

    // Detect forge once if --closed is requested
    let forge = if args.closed {
        Some(crate::forge::detect_forge(&repo_root)?)
    } else {
        None
    };

    let mut cleaned_any = false;
    for worktree in &context.bundle.worktrees {
        let mut reason: Option<String> = None;

        // Check local merge status
        if args.merged {
            let is_merged = crate::git::is_branch_merged(&repo_root, &worktree.branch, trunk)?;
            if is_merged {
                reason = Some(format!("branch '{}' is merged into '{}'", worktree.branch, trunk));
            }
        }

        // Check remote PR/MR status
        if reason.is_none() && args.closed {
            if let Some(forge) = forge {
                match crate::forge::query_pr_status(&repo_root, forge, &worktree.branch)? {
                    Some(pr) if pr.state == crate::forge::PrState::Merged => {
                        let kind = match forge {
                            crate::forge::Forge::GitHub => "PR",
                            crate::forge::Forge::GitLab => "MR",
                        };
                        reason = Some(format!("{} #{} {}", kind, pr.number, pr.state));
                    }
                    Some(pr) if pr.state == crate::forge::PrState::Closed => {
                        let kind = match forge {
                            crate::forge::Forge::GitHub => "PR",
                            crate::forge::Forge::GitLab => "MR",
                        };
                        reason = Some(format!("{} #{} {}", kind, pr.number, pr.state));
                    }
                    _ => {}
                }
            }
        }

        if let Some(reason) = &reason {
            if args.dry_run {
                println!(
                    "[dry-run] Would clean worktree '{}' ({})",
                    worktree.name, reason
                );
            } else {
                println!("Cleaning worktree '{}' ({})...", worktree.name, reason);
                run_remove_action(
                    &context.bundle,
                    std::slice::from_ref(worktree),
                    true,
                    true,
                    false,
                )?;
                remove_worktree_from_config(&repo_root, &worktree.name)?;
                cleaned_any = true;
            }
        }
    }

    if !cleaned_any && !args.dry_run {
        println!("No worktrees found to clean.");
    }

    Ok(())
}

fn handle_completion(args: CompletionArgs) -> Result<()> {
    let mut cmd = Cli::command();
    generate(args.shell, &mut cmd, "wtk", &mut io::stdout());
    Ok(())
}

fn handle_shell_init(args: ShellInitArgs) -> Result<()> {
    let script = match args.shell {
        Shell::Bash => SHELL_INIT_BASH,
        Shell::Zsh => SHELL_INIT_ZSH,
        Shell::Fish => SHELL_INIT_FISH,
        _ => bail!("Unsupported shell. Supported: bash, zsh, fish."),
    };
    print!("{script}");
    Ok(())
}

const SHELL_INIT_BASH: &str = r#"# wtk shell integration — add to ~/.bashrc:
#   eval "$(wtk shell-init bash)"

wtk-cd() {
    local selector="$1"
    local target

    if [ -n "$selector" ]; then
        target="$(wtk path "$selector" 2>/dev/null)"
        if [ -z "$target" ]; then
            echo "wtk-cd: unknown worktree '$selector'" >&2
            return 1
        fi
        cd "$target" || return 1
        return 0
    fi

    # Interactive picker
    local names
    names="$(wtk list --porcelain 2>/dev/null | awk '/^worktree /{print $2}')"
    if [ -z "$names" ]; then
        echo "wtk-cd: no worktrees configured" >&2
        return 1
    fi

    if command -v fzf >/dev/null 2>&1; then
        selector="$(echo "$names" | fzf \
            --prompt="wtk cd> " \
            --preview='wtk path {} 2>/dev/null && echo && wtk {} 2>/dev/null' \
            --preview-window=right:50%:wrap \
            --header='ctrl-e:editor | ctrl-a:ai | ctrl-y:copy path' \
            --bind='ctrl-e:execute-silent(wtk {} editor)+abort' \
            --bind='ctrl-a:execute-silent(wtk {} ai)+abort' \
            --bind='ctrl-y:execute-silent(wtk path {} | tr -d "\n" | ${CLIPBOARD_COPY:-xclip -selection clipboard})+abort')"
        if [ -z "$selector" ]; then
            return 0
        fi
    else
        # Fallback: numbered menu
        local IFS=$'\n'
        local items=($names)
        unset IFS
        local i
        for i in "${!items[@]}"; do
            printf "  %d) %s\n" $((i + 1)) "${items[$i]}" >&2
        done
        printf "Select worktree [1-%d]: " "${#items[@]}" >&2
        local choice
        read -r choice
        if ! [[ "$choice" =~ ^[0-9]+$ ]] || [ "$choice" -lt 1 ] || [ "$choice" -gt "${#items[@]}" ]; then
            echo "wtk-cd: invalid selection" >&2
            return 1
        fi
        selector="${items[$((choice - 1))]}"
    fi

    target="$(wtk path "$selector" 2>/dev/null)"
    if [ -n "$target" ]; then
        cd "$target" || return 1
    fi
}
"#;

const SHELL_INIT_ZSH: &str = r#"# wtk shell integration — add to ~/.zshrc:
#   eval "$(wtk shell-init zsh)"

wtk-cd() {
    local selector="$1"
    local target

    if [[ -n "$selector" ]]; then
        target="$(wtk path "$selector" 2>/dev/null)"
        if [[ -z "$target" ]]; then
            echo "wtk-cd: unknown worktree '$selector'" >&2
            return 1
        fi
        cd "$target" || return 1
        return 0
    fi

    # Interactive picker
    local names
    names="$(wtk list --porcelain 2>/dev/null | awk '/^worktree /{print $2}')"
    if [[ -z "$names" ]]; then
        echo "wtk-cd: no worktrees configured" >&2
        return 1
    fi

    if (( $+commands[fzf] )); then
        selector="$(echo "$names" | fzf \
            --prompt="wtk cd> " \
            --preview='wtk path {} 2>/dev/null && echo && wtk {} 2>/dev/null' \
            --preview-window=right:50%:wrap \
            --header='ctrl-e:editor | ctrl-a:ai | ctrl-y:copy path' \
            --bind='ctrl-e:execute-silent(wtk {} editor)+abort' \
            --bind='ctrl-a:execute-silent(wtk {} ai)+abort' \
            --bind='ctrl-y:execute-silent(wtk path {} | tr -d "\n" | ${CLIPBOARD_COPY:-xclip -selection clipboard})+abort')"
        if [[ -z "$selector" ]]; then
            return 0
        fi
    else
        # Fallback: numbered menu
        local items=("${(@f)names}")
        local i
        for i in {1..${#items[@]}}; do
            printf "  %d) %s\n" "$i" "${items[$i]}" >&2
        done
        printf "Select worktree [1-%d]: " "${#items[@]}" >&2
        local choice
        read -r choice
        if ! [[ "$choice" =~ ^[0-9]+$ ]] || (( choice < 1 || choice > ${#items[@]} )); then
            echo "wtk-cd: invalid selection" >&2
            return 1
        fi
        selector="${items[$choice]}"
    fi

    target="$(wtk path "$selector" 2>/dev/null)"
    if [[ -n "$target" ]]; then
        cd "$target" || return 1
    fi
}
"#;

const SHELL_INIT_FISH: &str = r#"# wtk shell integration — add to ~/.config/fish/config.fish:
#   wtk shell-init fish | source

function wtk-cd
    set -l selector $argv[1]
    set -l target

    if test -n "$selector"
        set target (wtk path "$selector" 2>/dev/null)
        if test -z "$target"
            echo "wtk-cd: unknown worktree '$selector'" >&2
            return 1
        end
        cd "$target"; or return 1
        return 0
    end

    # Interactive picker
    set -l names (wtk list --porcelain 2>/dev/null | awk '/^worktree /{print $2}')
    if test (count $names) -eq 0
        echo "wtk-cd: no worktrees configured" >&2
        return 1
    end

    if command -q fzf
        set selector (printf '%s\n' $names | fzf \
            --prompt="wtk cd> " \
            --preview='wtk path {} 2>/dev/null && echo && wtk {} 2>/dev/null' \
            --preview-window=right:50%:wrap \
            --header='ctrl-e:editor | ctrl-a:ai | ctrl-y:copy path' \
            --bind='ctrl-e:execute-silent(wtk {} editor)+abort' \
            --bind='ctrl-a:execute-silent(wtk {} ai)+abort' \
            --bind='ctrl-y:execute-silent(wtk path {} | tr -d "\n" | xclip -selection clipboard)+abort')
        if test -z "$selector"
            return 0
        end
    else
        # Fallback: numbered menu
        set -l i 1
        for name in $names
            printf "  %d) %s\n" $i $name >&2
            set i (math $i + 1)
        end
        printf "Select worktree [1-%d]: " (count $names) >&2
        read -l choice
        if not string match -qr '^[0-9]+$' -- "$choice"; or test "$choice" -lt 1; or test "$choice" -gt (count $names)
            echo "wtk-cd: invalid selection" >&2
            return 1
        end
        set selector $names[$choice]
    end

    set target (wtk path "$selector" 2>/dev/null)
    if test -n "$target"
        cd "$target"; or return 1
    end
end
"#;

fn handle_reconcile(args: ReconcileArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let output = run_reconcile_action(
        &context.bundle,
        ReconcileActionOptions {
            porcelain: args.porcelain,
            drop_missing: args.drop_missing,
            adopt_unmanaged: args.adopt_unmanaged,
            local: args.local,
            dry_run: args.dry_run,
        },
    )?;
    print!("{output}");
    Ok(())
}

fn handle_rename(args: RenameArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    let old_context = load_repo_context(Some(&repo_root))?;
    let old_worktree = select_worktrees(&old_context.bundle, &args.old_name)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("Worktree '{}' was not found.", args.old_name))?;
    let was_present =
        list_git_worktrees(&old_context.bundle.repo_root)?.contains_key(&old_worktree.path);

    let config_path = rename_worktree_in_config(&repo_root, &args.old_name, &args.new_name)?;
    println!("Updated {}", config_path.display());

    let new_context = load_repo_context(Some(&repo_root))?;
    let new_worktree = select_worktrees(&new_context.bundle, &args.new_name)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("Worktree '{}' was not found after rename.", args.new_name))?;

    if was_present {
        if old_worktree.path != new_worktree.path {
            move_worktree_path(&repo_root, &old_worktree.path, &new_worktree.path)?;
            println!(
                "Moved worktree {} -> {}",
                old_worktree.path.display(),
                new_worktree.path.display()
            );
        }

        if old_worktree.branch != new_worktree.branch {
            rename_branch(&repo_root, &old_worktree.branch, &new_worktree.branch)?;
            println!(
                "Renamed branch {} -> {}",
                old_worktree.branch, new_worktree.branch
            );
        }
    }

    Ok(())
}

fn handle_drop(args: DropArgs) -> Result<()> {
    let repo_root = resolve_repo_root(args.repo.as_deref())?;
    let context = load_repo_context(Some(&repo_root))?;
    let worktree = select_worktrees(&context.bundle, &args.name)?
        .into_iter()
        .next()
        .ok_or_else(|| anyhow!("Worktree '{}' was not found.", args.name))?;
    let is_present = list_git_worktrees(&context.bundle.repo_root)?.contains_key(&worktree.path);

    if is_present && !args.rm {
        bail!(
            "Worktree '{}' still exists at {}. Re-run with --rm to remove the live worktree first.",
            worktree.name,
            worktree.path.display()
        );
    }

    if args.rm {
        run_remove_action(
            &context.bundle,
            std::slice::from_ref(&worktree),
            args.delete_branch,
            args.force,
            false,
        )?;
    }

    let config_path = remove_worktree_from_config(&repo_root, &args.name)?;
    println!("Updated {}", config_path.display());
    Ok(())
}

fn handle_list(args: ListArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let worktrees = context.bundle.worktrees.clone();
    if args.porcelain {
        print_worktree_statuses_porcelain(&context.bundle, &worktrees)
    } else {
        print_worktree_statuses(&context.bundle, &worktrees)
    }
}

fn handle_ui(args: RepoArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    run_tui(&context.bundle)
}

fn handle_doctor(args: RepoArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let git_map = list_git_worktrees(&context.bundle.repo_root)?;
    let drift = collect_drift_state(&context.bundle)?;

    println!("repo_root = {}", context.bundle.repo_root.display());
    println!("config_path = {}", context.bundle.config_path.display());
    println!(
        "local_override = {}",
        context.bundle.local_config_path.display()
    );
    println!("worktrees_dir = {}", context.bundle.worktrees_dir.display());
    println!("configured_worktrees = {}", context.bundle.worktrees.len());
    println!("git_worktrees = {}", git_map.len());
    println!("configured_missing = {}", drift.missing_configured.len());
    println!("git_unmanaged = {}", drift.unmanaged_git.len());
    println!(
        "hook_trust = {}",
        match context.bundle.hook_trust.state {
            HookTrustState::None => "none",
            HookTrustState::Trusted => "trusted",
            HookTrustState::Untrusted => "untrusted",
        }
    );
    println!("trust_path = {}", context.bundle.trust_path.display());

    if uses_shared_sibling_worktrees_dir(&context.bundle) {
        println!(
            "warning: worktrees_dir is shared across sibling repos; use a repo-namespaced path like ../worktrees/<repo-name>"
        );
    }

    if context.bundle.hook_trust.state == HookTrustState::Untrusted {
        println!(
            "warning: committed hooks are defined but not trusted; run `wtk trust --repo <path>` to approve them"
        );
    }

    if !drift.missing_configured.is_empty() {
        println!(
            "warning: some configured worktrees are missing on disk or not registered in git; run `wtk reconcile --repo <path>`"
        );
    }

    if !drift.unmanaged_git.is_empty() {
        println!(
            "warning: some git worktrees are not configured in wtk; run `wtk reconcile --repo <path>`"
        );
    }

    if context.bundle.worktrees.is_empty() {
        println!("warning: no worktrees are configured; use `wtk add <name>` to create one");
    }

    for worktree in &context.bundle.worktrees {
        let status = if git_map.contains_key(&worktree.path) {
            "present"
        } else {
            "missing"
        };
        println!(
            "  {} -> {} ({status})",
            worktree.name,
            worktree.path.display()
        );
    }

    Ok(())
}

fn handle_mcp(args: McpArgs) -> Result<()> {
    match args.command {
        McpSubcommand::Print(args) => handle_mcp_print(args),
    }
}

fn handle_trust(args: TrustArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let Some(fingerprint) = context.bundle.hook_trust.fingerprint.as_deref() else {
        println!("No committed hooks are defined in .wtk/config.toml.");
        return Ok(());
    };

    if context.bundle.hook_trust.state == HookTrustState::Trusted {
        println!(
            "Committed hooks are already trusted for {}.",
            context.bundle.repo_root.display()
        );
        return Ok(());
    }

    if !args.yes && !confirm_trust(&context.bundle.repo_root)? {
        println!("Aborted.");
        return Ok(());
    }

    let path = save_trusted_hook_fingerprint(&context.bundle.repo_root, fingerprint)?;
    println!("Trusted committed hooks. Wrote {}", path.display());
    Ok(())
}

fn handle_untrust(args: RepoArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    let path = remove_trusted_hook_fingerprint(&context.bundle.repo_root)?;
    println!("Removed {}", path.display());
    Ok(())
}

fn handle_mcp_print(args: McpPrintArgs) -> Result<()> {
    let context = load_repo_context(args.repo.as_deref())?;
    println!(
        "{}",
        render_mcp_client_config(&context.bundle, &args.client.to_ascii_lowercase())?
    );
    Ok(())
}

fn load_repo_context(repo_override: Option<&Path>) -> Result<RepoContext> {
    let repo_root = resolve_repo_root(repo_override)?;
    let bundle = load_config_bundle(&repo_root)?;
    Ok(RepoContext { bundle })
}

fn resolve_repo_root(repo_override: Option<&Path>) -> Result<PathBuf> {
    match repo_override {
        Some(path) => find_git_root_from(path),
        None => discover_repo_root(),
    }
}

fn select_worktrees(bundle: &ConfigBundle, selector: &str) -> Result<Vec<WorktreeConfig>> {
    if bundle.worktrees.is_empty() {
        bail!("No worktrees are configured.");
    }

    let selected_names: Vec<&str> = if selector == "*" || selector == "all" {
        bundle
            .worktrees
            .iter()
            .map(|worktree| worktree.name.as_str())
            .collect()
    } else {
        selector
            .split(',')
            .map(str::trim)
            .filter(|value| !value.is_empty())
            .collect()
    };

    if selected_names.is_empty() {
        bail!("No worktrees were selected.");
    }

    let mut selected = Vec::new();

    for name in selected_names {
        let Some(worktree) = bundle.worktrees.iter().find(|entry| entry.name == name) else {
            bail!("Unknown worktree '{name}'.");
        };

        selected.push(worktree.clone());
    }

    Ok(selected)
}

fn collect_drift_state(bundle: &ConfigBundle) -> Result<DriftState> {
    let git_map = list_git_worktrees(&bundle.repo_root)?;
    let configured_paths = bundle
        .worktrees
        .iter()
        .map(|worktree| worktree.path.clone())
        .collect::<BTreeSet<_>>();

    let missing_configured = bundle
        .worktrees
        .iter()
        .filter(|worktree| !git_map.contains_key(&worktree.path))
        .cloned()
        .collect::<Vec<_>>();

    let unmanaged_git = git_map
        .values()
        .filter(|entry| entry.path != bundle.repo_root && !configured_paths.contains(&entry.path))
        .cloned()
        .collect::<Vec<_>>();

    Ok(DriftState {
        missing_configured,
        unmanaged_git,
    })
}

fn build_unmanaged_adoption_plan(
    bundle: &ConfigBundle,
    unmanaged_git: &[GitWorktreeEntry],
    existing_names: &BTreeSet<String>,
    local: bool,
) -> Result<Vec<AddWorktreeOptions>> {
    let mut reserved_names = existing_names.clone();
    let mut plan = Vec::new();

    for entry in unmanaged_git {
        let base_name = infer_worktree_name(entry);
        let name = unique_worktree_name(&base_name, &mut reserved_names);
        let branch = entry
            .branch
            .as_deref()
            .map(strip_branch_ref_prefix)
            .unwrap_or_else(|| name.clone());
        let path = infer_config_path(bundle, &entry.path);

        plan.push(AddWorktreeOptions {
            name,
            copy_from: None,
            branch: Some(branch),
            from: None,
            path: Some(path),
            local,
        });
    }

    Ok(plan)
}

fn infer_worktree_name(entry: &GitWorktreeEntry) -> String {
    entry
        .path
        .file_name()
        .and_then(|value| value.to_str())
        .filter(|value| !value.is_empty())
        .map(|value| value.to_string())
        .or_else(|| {
            entry
                .branch
                .as_deref()
                .map(strip_branch_ref_prefix)
                .map(|value| value.replace('/', "-"))
        })
        .unwrap_or_else(|| "worktree".to_string())
}

fn unique_worktree_name(base: &str, reserved_names: &mut BTreeSet<String>) -> String {
    if reserved_names.insert(base.to_string()) {
        return base.to_string();
    }

    let mut index = 2usize;
    loop {
        let candidate = format!("{base}-{index}");
        if reserved_names.insert(candidate.clone()) {
            return candidate;
        }
        index += 1;
    }
}

fn infer_config_path(bundle: &ConfigBundle, path: &Path) -> String {
    if let Ok(relative) = path.strip_prefix(&bundle.worktrees_dir) {
        let value = relative.to_string_lossy().to_string();
        if !value.is_empty() {
            return value;
        }
    }

    path.to_string_lossy().to_string()
}

fn strip_branch_ref_prefix(value: &str) -> String {
    value
        .strip_prefix("refs/heads/")
        .unwrap_or(value)
        .to_string()
}

pub(crate) fn run_reconcile_action(
    bundle: &ConfigBundle,
    options: ReconcileActionOptions,
) -> Result<String> {
    let mut output = String::new();
    let mut drift = collect_drift_state(bundle)?;

    if options.adopt_unmanaged {
        if drift.unmanaged_git.is_empty() {
            output.push_str("No unmanaged git worktrees to adopt.\n");
        } else {
            let existing_names = bundle
                .worktrees
                .iter()
                .map(|worktree| worktree.name.clone())
                .collect::<BTreeSet<_>>();
            let adoption_plan = build_unmanaged_adoption_plan(
                bundle,
                &drift.unmanaged_git,
                &existing_names,
                options.local,
            )?;

            for planned in &adoption_plan {
                if options.dry_run {
                    output.push_str(&format!(
                        "Would adopt unmanaged worktree '{}' branch={} path={}\n",
                        planned.name,
                        planned.branch.as_deref().unwrap_or("-"),
                        planned.path.as_deref().unwrap_or("-")
                    ));
                } else {
                    let config_path = add_worktree_to_config(&bundle.repo_root, planned.clone())?;
                    output.push_str(&format!(
                        "Adopted unmanaged worktree '{}' into {}\n",
                        planned.name,
                        config_path.display()
                    ));
                }
            }

            if !options.dry_run {
                let refreshed = load_config_bundle(&bundle.repo_root)?;
                drift = collect_drift_state(&refreshed)?;
            }
        }
    }

    if options.drop_missing {
        if drift.missing_configured.is_empty() {
            output.push_str("No missing config entries to remove.\n");
        } else {
            for worktree in &drift.missing_configured {
                if options.dry_run {
                    output.push_str(&format!(
                        "Would remove missing config entry '{}'\n",
                        worktree.name
                    ));
                } else {
                    let config_path =
                        remove_worktree_from_config(&bundle.repo_root, &worktree.name)?;
                    output.push_str(&format!(
                        "Removed missing config entry '{}' from {}\n",
                        worktree.name,
                        config_path.display()
                    ));
                }
            }

            if !options.dry_run {
                let refreshed = load_config_bundle(&bundle.repo_root)?;
                drift = collect_drift_state(&refreshed)?;
            }
        }
    }

    output.push_str(&format_reconcile_state(&drift, options.porcelain));
    Ok(output)
}

fn format_reconcile_state(drift: &DriftState, porcelain: bool) -> String {
    if porcelain {
        if drift.missing_configured.is_empty() && drift.unmanaged_git.is_empty() {
            return "status in_sync\n".to_string();
        }

        let mut out = String::new();
        for worktree in &drift.missing_configured {
            out.push_str("kind configured_missing\n");
            out.push_str(&format!("name {}\n", worktree.name));
            out.push_str(&format!("path {}\n", worktree.path.display()));
            out.push_str(&format!("branch {}\n", worktree.branch));
            out.push_str(&format!("from {}\n\n", worktree.from));
        }

        for entry in &drift.unmanaged_git {
            out.push_str("kind git_unmanaged\n");
            out.push_str(&format!("path {}\n", entry.path.display()));
            if let Some(branch) = &entry.branch {
                out.push_str(&format!("branch {branch}\n"));
            }
            out.push('\n');
        }

        return out;
    }

    if drift.missing_configured.is_empty() && drift.unmanaged_git.is_empty() {
        return "Configuration and git worktrees are in sync.\n".to_string();
    }

    let mut out = String::new();
    if !drift.missing_configured.is_empty() {
        out.push_str("missing configured worktrees:\n");
        for worktree in &drift.missing_configured {
            out.push_str(&format!(
                "  {} -> {} branch={} from={}\n",
                worktree.name,
                worktree.path.display(),
                worktree.branch,
                worktree.from
            ));
        }
    }

    if !drift.unmanaged_git.is_empty() {
        out.push_str("unmanaged git worktrees:\n");
        for entry in &drift.unmanaged_git {
            let branch = entry.branch.as_deref().unwrap_or("-");
            out.push_str(&format!("  {} branch={branch}\n", entry.path.display()));
        }
    }

    out
}

fn print_worktree_statuses(bundle: &ConfigBundle, worktrees: &[WorktreeConfig]) -> Result<()> {
    if worktrees.is_empty() {
        println!("No configured worktrees.");
        return Ok(());
    }

    let git_map = list_git_worktrees(&bundle.repo_root)?;

    for worktree in worktrees {
        let status = if git_map.contains_key(&worktree.path) {
            "present"
        } else {
            "missing"
        };
        let ports = worktree
            .ports
            .iter()
            .map(|(name, value)| format_port(bundle, name, *value))
            .collect::<Vec<_>>()
            .join(", ");
        let branch_sync = format_branch_sync(branch_status(&worktree.path).ok().flatten());

        println!(
            "{}  {}  branch={}{}  path={}  ports={}",
            worktree.name,
            status,
            worktree.branch,
            branch_sync,
            worktree.path.display(),
            ports
        );
    }

    Ok(())
}

fn print_worktree_statuses_porcelain(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
) -> Result<()> {
    if worktrees.is_empty() {
        println!("status empty");
        return Ok(());
    }

    let git_map = list_git_worktrees(&bundle.repo_root)?;

    for worktree in worktrees {
        let status = if git_map.contains_key(&worktree.path) {
            "present"
        } else {
            "missing"
        };

        println!("worktree {}", worktree.name);
        println!("status {status}");
        println!("branch {}", worktree.branch);
        println!("path {}", worktree.path.display());
        println!("from {}", worktree.from);
        println!("port {}", worktree.port);

        for (name, value) in &worktree.ports {
            println!("port.{name} {value}");
        }

        if let Some(sync) = branch_status(&worktree.path)? {
            println!("ahead {}", sync.ahead);
            println!("behind {}", sync.behind);
        }

        println!();
    }

    Ok(())
}

fn run_up_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    dry_run: bool,
    setup: bool,
    copy: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreUp, dry_run)?;

    for worktree in worktrees {
        let outcome = ensure_worktree(bundle, worktree, dry_run)?;
        match outcome {
            crate::git::EnsureOutcome::Exists => {
                println!("[{}] existing {}", worktree.name, worktree.path.display())
            }
            crate::git::EnsureOutcome::DryRun(command) => {
                println!("[{}] {}", worktree.name, command)
            }
            crate::git::EnsureOutcome::Created => {
                println!("[{}] created {}", worktree.name, worktree.path.display())
            }
        }
    }

    if copy {
        copy_project_files(bundle, worktrees, &[], dry_run)?;
    }

    run_hook_commands(bundle, worktrees, HookEvent::PostUp, dry_run)?;

    if setup {
        run_setup_action(bundle, worktrees, dry_run)?;
    }

    Ok(())
}

pub(crate) fn run_copy_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    patterns: &[String],
    dry_run: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreCopy, dry_run)?;
    copy_project_files(bundle, worktrees, patterns, dry_run)?;
    run_hook_commands(bundle, worktrees, HookEvent::PostCopy, dry_run)
}

fn run_setup_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    dry_run: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreSetup, dry_run)?;
    run_configured_commands(
        bundle,
        worktrees,
        |wt| Ok(wt.setup_commands.clone()),
        dry_run,
    )?;
    run_hook_commands(bundle, worktrees, HookEvent::PostSetup, dry_run)
}

fn run_run_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    dry_run: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreRun, dry_run)?;
    run_configured_commands(bundle, worktrees, |wt| Ok(wt.run_commands.clone()), dry_run)?;
    run_hook_commands(bundle, worktrees, HookEvent::PostRun, dry_run)
}

fn run_task_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    task_name: &str,
    dry_run: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreTask, dry_run)?;
    run_configured_commands(
        bundle,
        worktrees,
        |wt| {
            wt.commands.get(task_name).cloned().ok_or_else(|| {
                anyhow!(
                    "Task '{task_name}' is not defined for worktree '{}'.",
                    wt.name
                )
            })
        },
        dry_run,
    )?;
    run_hook_commands(bundle, worktrees, HookEvent::PostTask, dry_run)
}

fn run_exec_argv_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    args: &[String],
    dry_run: bool,
) -> Result<()> {
    if args.is_empty() {
        bail!("No command was provided to proxy into the worktree.");
    }

    run_hook_commands(bundle, worktrees, HookEvent::PreExec, dry_run)?;
    run_shell_command(bundle, worktrees, args, dry_run)?;
    run_hook_commands(bundle, worktrees, HookEvent::PostExec, dry_run)
}

fn run_editor_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    dry_run: bool,
) -> Result<()> {
    let editor = bundle
        .editor
        .clone()
        .or_else(|| env::var("WTK_EDITOR").ok())
        .or_else(|| env::var("EDITOR").ok())
        .unwrap_or_else(|| "code".to_string());

    for wt in worktrees {
        println!("[{}] Opening worktree in editor '{}'...", wt.name, editor);
        run_interactive_command(bundle, wt, &editor, &[wt.path.display().to_string()], dry_run)?;
    }
    Ok(())
}

fn run_ai_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    dry_run: bool,
) -> Result<()> {
    let ai_tool = bundle
        .ai
        .clone()
        .or_else(|| env::var("WTK_AI").ok())
        .unwrap_or_else(|| "claude".to_string());

    for wt in worktrees {
        println!("[{}] Starting AI tool '{}'...", wt.name, ai_tool);
        run_interactive_command(bundle, wt, &ai_tool, &[], dry_run)?;
    }
    Ok(())
}

fn run_exec_shell_expression_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    command: &str,
    dry_run: bool,
) -> Result<()> {
    if command.trim().is_empty() {
        bail!("No shell command was provided to proxy into the worktree.");
    }

    run_hook_commands(bundle, worktrees, HookEvent::PreExec, dry_run)?;
    run_shell_expression(bundle, worktrees, command, dry_run)?;
    run_hook_commands(bundle, worktrees, HookEvent::PostExec, dry_run)
}

pub(crate) fn run_remove_action(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    delete_branch: bool,
    force: bool,
    dry_run: bool,
) -> Result<()> {
    run_hook_commands(bundle, worktrees, HookEvent::PreRemove, dry_run)?;

    for worktree in worktrees {
        match remove_worktree(bundle, worktree, delete_branch, force, dry_run)? {
            RemoveOutcome::Missing => {
                println!("[{}] missing {}", worktree.name, worktree.path.display())
            }
            RemoveOutcome::DryRun(commands) => {
                for command in commands {
                    println!("[{}] {}", worktree.name, command);
                }
            }
            RemoveOutcome::Removed => {
                println!("[{}] removed {}", worktree.name, worktree.path.display())
            }
        }
    }

    run_hook_commands(bundle, worktrees, HookEvent::PostRemove, dry_run)
}

pub(crate) fn format_port(bundle: &ConfigBundle, name: &str, value: u16) -> String {
    if let Some(label) = bundle.port_labels.get(name) {
        format!("{name}={value} ({label})")
    } else {
        format!("{name}={value}")
    }
}

pub(crate) fn format_branch_sync(status: Option<BranchStatus>) -> String {
    match status {
        Some(status) => {
            let mut parts = Vec::new();
            if status.ahead > 0 {
                parts.push(format!("↑{}", status.ahead));
            }
            if status.behind > 0 {
                parts.push(format!("↓{}", status.behind));
            }

            if parts.is_empty() {
                " [in sync]".to_string()
            } else {
                format!(" [{}]", parts.join(" "))
            }
        }
        None => String::new(),
    }
}

fn render_mcp_client_config(bundle: &ConfigBundle, client: &str) -> Result<String> {
    if bundle.mcp_servers.is_empty() {
        bail!("No [mcp_servers.*] entries are defined in .wtk/config.toml.");
    }

    match client {
        "codex" => {
            let mut out = String::new();

            for (name, server) in &bundle.mcp_servers {
                out.push_str(&format!("[mcp_servers.{name}]\n"));
                out.push_str(&format!("url = \"{}\"\n", escape_toml(&server.url)));
                if !server.headers.is_empty() {
                    out.push_str("# add headers manually for Codex if required by this server.\n");
                }
                out.push('\n');
            }

            Ok(out.trim_end().to_string())
        }
        "claude" | "claude-code" | "cursor" => {
            let mut body = String::from("{\n  \"mcpServers\": {\n");

            for (index, (name, server)) in bundle.mcp_servers.iter().enumerate() {
                if index > 0 {
                    body.push_str(",\n");
                }

                body.push_str(&format!(
                    "    \"{}\": {{\n      \"type\": \"{}\",\n      \"url\": \"{}\"",
                    escape_json(name),
                    escape_json(&server.transport),
                    escape_json(&server.url)
                ));

                if !server.headers.is_empty() {
                    body.push_str(",\n      \"headers\": {\n");
                    for (header_index, (header, value)) in server.headers.iter().enumerate() {
                        if header_index > 0 {
                            body.push_str(",\n");
                        }
                        body.push_str(&format!(
                            "        \"{}\": \"{}\"",
                            escape_json(header),
                            escape_json(value)
                        ));
                    }
                    body.push_str("\n      }");
                }

                body.push_str("\n    }");
            }

            body.push_str("\n  }\n}");
            Ok(body)
        }
        _ => bail!("Unsupported client '{client}'. Use codex, claude, claude-code, or cursor."),
    }
}

fn uses_shared_sibling_worktrees_dir(bundle: &ConfigBundle) -> bool {
    normalize_path_lexically(&bundle.worktrees_dir)
        == normalize_path_lexically(
            &bundle
                .repo_root
                .parent()
                .unwrap_or(&bundle.repo_root)
                .join("worktrees"),
        )
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    use std::path::Component;

    let mut normalized = if path.is_absolute() {
        PathBuf::from(std::path::MAIN_SEPARATOR.to_string())
    } else {
        PathBuf::new()
    };
    let mut parts: Vec<OsString> = Vec::new();

    for component in path.components() {
        match component {
            Component::RootDir | Component::Prefix(_) => {}
            Component::CurDir => {}
            Component::ParentDir => {
                if !parts.is_empty() {
                    parts.pop();
                }
            }
            Component::Normal(part) => parts.push(part.to_os_string()),
        }
    }

    for part in parts {
        normalized.push(part);
    }

    normalized
}

fn escape_json(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn escape_toml(value: &str) -> String {
    value.replace('\\', "\\\\").replace('"', "\\\"")
}

fn confirm_trust(repo_root: &Path) -> Result<bool> {
    print!("Trust committed hooks for {}? [y/N]: ", repo_root.display());
    io::stdout().flush()?;

    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let answer = answer.trim().to_ascii_lowercase();
    Ok(matches!(answer.as_str(), "y" | "yes"))
}

#[allow(dead_code)]
fn _git_map_status(git_map: &GitWorktreeMap, path: &Path) -> bool {
    git_map.contains_key(path)
}
