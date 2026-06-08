use std::io;
use std::time::Duration;

use anyhow::Result;
use crossterm::event::{self, Event, KeyCode};
use crossterm::execute;
use crossterm::terminal::{
    EnterAlternateScreen, LeaveAlternateScreen, disable_raw_mode, enable_raw_mode,
};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use ratatui::layout::{Constraint, Direction, Layout};
use ratatui::style::{Modifier, Style};
use ratatui::text::{Line, Text};
use ratatui::widgets::{Block, Borders, List, ListItem, ListState, Paragraph};

use crate::app::{
    ReconcileActionOptions, format_branch_sync, format_port, run_copy_action, run_reconcile_action,
    run_remove_action,
};
use crate::config::WorktreeConfig;
use crate::config::{ConfigBundle, load_config_bundle};
use crate::git::{
    EnsureOutcome, branch_status, ensure_worktree, list_git_worktrees, prune_worktrees,
};
use crate::runner::run_configured_commands;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum UiAction {
    EnsureSelected,
    CopySelected,
    RemoveSelected,
    SetupSelected,
    RunSelected,
    PruneRepo,
    ReconcileRepo,
    AdoptUnmanagedRepo,
    DropMissingRepo,
}

pub fn run_tui(bundle: &ConfigBundle) -> Result<()> {
    enable_raw_mode()?;
    let mut stdout = std::io::stdout();
    execute!(stdout, EnterAlternateScreen)?;
    let backend = CrosstermBackend::new(stdout);
    let mut terminal = Terminal::new(backend)?;

    let result = run_event_loop(&mut terminal, bundle);

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    result
}

fn clamp_selection(selected: usize, worktree_count: usize) -> Option<usize> {
    if worktree_count == 0 {
        None
    } else {
        Some(selected.min(worktree_count - 1))
    }
}

fn next_selection(selected: usize, worktree_count: usize) -> Option<usize> {
    match clamp_selection(selected, worktree_count) {
        Some(current) if current + 1 < worktree_count => Some(current + 1),
        value => value,
    }
}

fn run_event_loop(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    bundle: &ConfigBundle,
) -> Result<()> {
    let mut selected = 0usize;
    let mut status_message = String::from("ready");

    loop {
        let current_bundle = load_config_bundle(&bundle.repo_root)?;
        let git_map = list_git_worktrees(&current_bundle.repo_root)?;
        let selected_index = clamp_selection(selected, current_bundle.worktrees.len());
        if let Some(index) = selected_index {
            selected = index;
        } else {
            selected = 0;
        }

        terminal.draw(|frame| {
            let chunks = Layout::default()
                .direction(Direction::Vertical)
                .constraints([
                    Constraint::Length(4),
                    Constraint::Min(10),
                    Constraint::Length(5),
                ])
                .split(frame.area());

            let header = Paragraph::new(Text::from(vec![
                Line::from(format!("wtk ui  repo: {}", current_bundle.repo_root.display())),
                Line::from(
                    "Keys: q quit, r refresh, j/k move, u create, c copy, d remove, s setup, x run, p prune, g reconcile, a adopt, m drop-missing",
                ),
                Line::from(format!("Status: {status_message}")),
            ]))
            .block(Block::default().title("Overview").borders(Borders::ALL));
            frame.render_widget(header, chunks[0]);

            let items = current_bundle
                .worktrees
                .iter()
                .map(|worktree| {
                    let status = if git_map.contains_key(&worktree.path) {
                        "present"
                    } else {
                        "missing"
                    };
                    ListItem::new(format!(
                        "{}  {}  {}{}  {}  path={}",
                        worktree.name,
                        status,
                        worktree.branch,
                        format_branch_sync(branch_status(&worktree.path).ok().flatten()),
                        format_port(&current_bundle, "web", worktree.port),
                        worktree.path.display()
                    ))
                })
                .collect::<Vec<_>>();

            let mut state = ListState::default();
            state.select(selected_index);

            let list = List::new(items)
                .block(Block::default().title("Worktrees").borders(Borders::ALL))
                .highlight_style(Style::default().add_modifier(Modifier::REVERSED));

            frame.render_stateful_widget(list, chunks[1], &mut state);

            let footer_text = if let Some(worktree) = selected_index
                .and_then(|index| current_bundle.worktrees.get(index))
            {
                format!(
                    "selected: {} | branch: {} | ports: {} | path: {}",
                    worktree.name,
                    format!(
                        "{}{}",
                        worktree.branch,
                        format_branch_sync(branch_status(&worktree.path).ok().flatten())
                    ),
                    worktree
                        .ports
                        .iter()
                        .map(|(name, value)| format_port(&current_bundle, name, *value))
                        .collect::<Vec<_>>()
                        .join(", "),
                    worktree.path.display()
                )
            } else {
                "no worktrees configured".to_string()
            };
            let footer = Paragraph::new(footer_text)
                .block(Block::default().title("Details").borders(Borders::ALL));
            frame.render_widget(footer, chunks[2]);
        })?;

        if event::poll(Duration::from_millis(200))? {
            match event::read()? {
                Event::Key(key) => match key.code {
                    KeyCode::Char('q') => break,
                    KeyCode::Char('j') | KeyCode::Down => {
                        if let Some(index) =
                            next_selection(selected, current_bundle.worktrees.len())
                        {
                            selected = index;
                        }
                    }
                    KeyCode::Char('k') | KeyCode::Up => {
                        selected = selected.saturating_sub(1);
                    }
                    KeyCode::Char('r') => {
                        status_message = "refreshed".to_string();
                    }
                    KeyCode::Char('u') => {
                        let selected_worktree = current_bundle.worktrees.get(selected);
                        match run_action_from_tui(
                            terminal,
                            &current_bundle,
                            selected_worktree,
                            UiAction::EnsureSelected,
                        ) {
                            Ok(Some(message)) => status_message = message,
                            Ok(None) => {}
                            Err(error) => status_message = format!("error: {error}"),
                        }
                    }
                    KeyCode::Char('s') => {
                        let selected_worktree = current_bundle.worktrees.get(selected);
                        match run_action_from_tui(
                            terminal,
                            &current_bundle,
                            selected_worktree,
                            UiAction::SetupSelected,
                        ) {
                            Ok(Some(message)) => status_message = message,
                            Ok(None) => {}
                            Err(error) => status_message = format!("error: {error}"),
                        }
                    }
                    KeyCode::Char('c') => {
                        let selected_worktree = current_bundle.worktrees.get(selected);
                        match run_action_from_tui(
                            terminal,
                            &current_bundle,
                            selected_worktree,
                            UiAction::CopySelected,
                        ) {
                            Ok(Some(message)) => status_message = message,
                            Ok(None) => {}
                            Err(error) => status_message = format!("error: {error}"),
                        }
                    }
                    KeyCode::Char('d') => {
                        let selected_worktree = current_bundle.worktrees.get(selected);
                        match run_action_from_tui(
                            terminal,
                            &current_bundle,
                            selected_worktree,
                            UiAction::RemoveSelected,
                        ) {
                            Ok(Some(message)) => status_message = message,
                            Ok(None) => {}
                            Err(error) => status_message = format!("error: {error}"),
                        }
                    }
                    KeyCode::Char('x') => {
                        let selected_worktree = current_bundle.worktrees.get(selected);
                        match run_action_from_tui(
                            terminal,
                            &current_bundle,
                            selected_worktree,
                            UiAction::RunSelected,
                        ) {
                            Ok(Some(message)) => status_message = message,
                            Ok(None) => {}
                            Err(error) => status_message = format!("error: {error}"),
                        }
                    }
                    KeyCode::Char('p') => match run_action_from_tui(
                        terminal,
                        &current_bundle,
                        current_bundle.worktrees.get(selected),
                        UiAction::PruneRepo,
                    ) {
                        Ok(Some(message)) => status_message = message,
                        Ok(None) => {}
                        Err(error) => status_message = format!("error: {error}"),
                    },
                    KeyCode::Char('g') => match run_action_from_tui(
                        terminal,
                        &current_bundle,
                        current_bundle.worktrees.get(selected),
                        UiAction::ReconcileRepo,
                    ) {
                        Ok(Some(message)) => status_message = message,
                        Ok(None) => {}
                        Err(error) => status_message = format!("error: {error}"),
                    },
                    KeyCode::Char('a') => match run_action_from_tui(
                        terminal,
                        &current_bundle,
                        current_bundle.worktrees.get(selected),
                        UiAction::AdoptUnmanagedRepo,
                    ) {
                        Ok(Some(message)) => status_message = message,
                        Ok(None) => {}
                        Err(error) => status_message = format!("error: {error}"),
                    },
                    KeyCode::Char('m') => match run_action_from_tui(
                        terminal,
                        &current_bundle,
                        current_bundle.worktrees.get(selected),
                        UiAction::DropMissingRepo,
                    ) {
                        Ok(Some(message)) => status_message = message,
                        Ok(None) => {}
                        Err(error) => status_message = format!("error: {error}"),
                    },
                    _ => {}
                },
                _ => {}
            }
        }
    }

    Ok(())
}

fn run_action_from_tui(
    terminal: &mut Terminal<CrosstermBackend<std::io::Stdout>>,
    bundle: &ConfigBundle,
    selected_worktree: Option<&WorktreeConfig>,
    action: UiAction,
) -> Result<Option<String>> {
    if !action_requires_terminal_pause(action) {
        return execute_action(bundle, selected_worktree, action);
    }

    disable_raw_mode()?;
    execute!(terminal.backend_mut(), LeaveAlternateScreen)?;
    terminal.show_cursor()?;

    println!("wtk ui: running action...");
    let result = execute_action(bundle, selected_worktree, action);

    println!();
    println!("Press Enter to return to wtk ui...");
    let mut buffer = String::new();
    let _ = io::stdin().read_line(&mut buffer);

    execute!(terminal.backend_mut(), EnterAlternateScreen)?;
    enable_raw_mode()?;
    terminal.hide_cursor()?;

    result
}

fn action_requires_terminal_pause(action: UiAction) -> bool {
    matches!(
        action,
        UiAction::CopySelected
            | UiAction::SetupSelected
            | UiAction::RunSelected
            | UiAction::PruneRepo
            | UiAction::ReconcileRepo
            | UiAction::AdoptUnmanagedRepo
            | UiAction::DropMissingRepo
    )
}

fn execute_action(
    bundle: &ConfigBundle,
    selected_worktree: Option<&WorktreeConfig>,
    action: UiAction,
) -> Result<Option<String>> {
    match action {
        UiAction::EnsureSelected => {
            let Some(worktree) = selected_worktree else {
                return Ok(Some("no worktree selected".to_string()));
            };

            let outcome = ensure_worktree(bundle, worktree, false)?;
            let message = match outcome {
                EnsureOutcome::Exists => {
                    format!("[{}] existing {}", worktree.name, worktree.path.display())
                }
                EnsureOutcome::Created => {
                    format!("[{}] created {}", worktree.name, worktree.path.display())
                }
                EnsureOutcome::DryRun(command) => format!("[{}] {}", worktree.name, command),
            };

            Ok(Some(message))
        }
        UiAction::CopySelected => {
            let Some(worktree) = selected_worktree else {
                return Ok(Some("no worktree selected".to_string()));
            };

            ensure_worktree(bundle, worktree, false)?;
            run_copy_action(bundle, std::slice::from_ref(worktree), &[], false)?;

            Ok(Some(format!("[{}] copy complete", worktree.name)))
        }
        UiAction::RemoveSelected => {
            let Some(worktree) = selected_worktree else {
                return Ok(Some("no worktree selected".to_string()));
            };

            run_remove_action(bundle, std::slice::from_ref(worktree), false, false, false)?;
            Ok(Some(format!(
                "[{}] removed {}",
                worktree.name,
                worktree.path.display()
            )))
        }
        UiAction::SetupSelected => {
            let Some(worktree) = selected_worktree else {
                return Ok(Some("no worktree selected".to_string()));
            };

            ensure_worktree(bundle, worktree, false)?;
            run_configured_commands(
                bundle,
                std::slice::from_ref(worktree),
                |wt| Ok(wt.setup_commands.clone()),
                false,
            )?;

            Ok(Some(format!("[{}] setup complete", worktree.name)))
        }
        UiAction::RunSelected => {
            let Some(worktree) = selected_worktree else {
                return Ok(Some("no worktree selected".to_string()));
            };

            ensure_worktree(bundle, worktree, false)?;
            run_configured_commands(
                bundle,
                std::slice::from_ref(worktree),
                |wt| Ok(wt.run_commands.clone()),
                false,
            )?;

            Ok(Some(format!("[{}] run complete", worktree.name)))
        }
        UiAction::PruneRepo => {
            let output = prune_worktrees(&bundle.repo_root, false)?;
            println!("{output}");
            Ok(Some("repo prune complete".to_string()))
        }
        UiAction::ReconcileRepo => {
            let report = run_reconcile_action(
                bundle,
                ReconcileActionOptions {
                    porcelain: false,
                    drop_missing: false,
                    adopt_unmanaged: false,
                    local: false,
                    dry_run: false,
                },
            )?;
            println!("{report}");
            Ok(Some("repo reconcile complete".to_string()))
        }
        UiAction::AdoptUnmanagedRepo => {
            let report = run_reconcile_action(
                bundle,
                ReconcileActionOptions {
                    porcelain: false,
                    drop_missing: false,
                    adopt_unmanaged: true,
                    local: false,
                    dry_run: false,
                },
            )?;
            println!("{report}");
            Ok(Some("repo adopt complete".to_string()))
        }
        UiAction::DropMissingRepo => {
            let report = run_reconcile_action(
                bundle,
                ReconcileActionOptions {
                    porcelain: false,
                    drop_missing: true,
                    adopt_unmanaged: false,
                    local: false,
                    dry_run: false,
                },
            )?;
            println!("{report}");
            Ok(Some("repo drop-missing complete".to_string()))
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;
    use std::process::Command;

    use tempfile::tempdir;

    use crate::config::{ConfigBundle, load_config_bundle, sample_config};

    use super::{UiAction, clamp_selection, execute_action, next_selection};

    struct TestBundle {
        _temp: tempfile::TempDir,
        bundle: ConfigBundle,
    }

    fn init_git_repo(root: &Path) {
        let status = Command::new("git")
            .arg("init")
            .arg("-b")
            .arg("main")
            .current_dir(root)
            .status()
            .expect("git init failed");
        assert!(status.success());

        let status = Command::new("git")
            .args(["config", "user.email", "test@example.com"])
            .current_dir(root)
            .status()
            .expect("git config user.email failed");
        assert!(status.success());

        let status = Command::new("git")
            .args(["config", "user.name", "Test User"])
            .current_dir(root)
            .status()
            .expect("git config user.name failed");
        assert!(status.success());

        fs::write(root.join("README.md"), "test\n").expect("write README");

        let status = Command::new("git")
            .args(["add", "README.md"])
            .current_dir(root)
            .status()
            .expect("git add failed");
        assert!(status.success());

        let status = Command::new("git")
            .args(["commit", "-m", "init"])
            .current_dir(root)
            .status()
            .expect("git commit failed");
        assert!(status.success());
    }

    fn load_test_bundle_with_config(config_text: String) -> TestBundle {
        let temp = tempdir().expect("tempdir");
        let repo_root = temp.path().join("repo-alpha");
        fs::create_dir_all(repo_root.join(".wtk")).expect("create .wtk");
        init_git_repo(&repo_root);
        fs::write(repo_root.join(".wtk/config.toml"), config_text).expect("write config");

        TestBundle {
            _temp: temp,
            bundle: load_config_bundle(&repo_root).expect("load config"),
        }
    }

    fn load_test_bundle() -> TestBundle {
        let temp = tempdir().expect("tempdir");
        let repo_root = temp.path().join("repo-alpha");
        let config_text = sample_config(&repo_root);
        drop(temp);
        load_test_bundle_with_config(config_text)
    }

    #[test]
    fn execute_action_creates_selected_worktree() {
        let test_bundle = load_test_bundle();
        let bundle = &test_bundle.bundle;

        let message = execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::EnsureSelected,
        )
        .expect("execute action")
        .expect("message");

        assert!(message.contains("created"), "{message}");
        assert!(bundle.worktrees[0].path.exists());
    }

    #[test]
    fn execute_action_reports_existing_selected_worktree() {
        let test_bundle = load_test_bundle();
        let bundle = &test_bundle.bundle;

        execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::EnsureSelected,
        )
        .expect("first ensure");
        let message = execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::EnsureSelected,
        )
        .expect("second ensure")
        .expect("message");

        assert!(message.contains("existing"), "{message}");
    }

    #[test]
    fn execute_action_setup_selected_ensures_worktree_and_runs_setup() {
        let test_bundle = load_test_bundle_with_config(
            r#"
worktrees_dir = "../worktrees/repo-alpha"
setup = ["printf done > setup.txt"]

[[worktrees]]
name = "alpha"
"#
            .to_string(),
        );
        let bundle = &test_bundle.bundle;

        let message = execute_action(&bundle, Some(&bundle.worktrees[0]), UiAction::SetupSelected)
            .expect("setup action")
            .expect("message");

        assert!(message.contains("setup complete"), "{message}");
        assert!(bundle.worktrees[0].path.join("setup.txt").exists());
    }

    #[test]
    fn execute_action_run_selected_ensures_worktree_and_runs_run_commands() {
        let test_bundle = load_test_bundle_with_config(
            r#"
worktrees_dir = "../worktrees/repo-alpha"
run = ["printf ready > run.txt"]

[[worktrees]]
name = "alpha"
"#
            .to_string(),
        );
        let bundle = &test_bundle.bundle;

        let message = execute_action(&bundle, Some(&bundle.worktrees[0]), UiAction::RunSelected)
            .expect("run action")
            .expect("message");

        assert!(message.contains("run complete"), "{message}");
        assert!(bundle.worktrees[0].path.join("run.txt").exists());
    }

    #[test]
    fn execute_action_copy_selected_ensures_worktree_and_copies_files() {
        let test_bundle = load_test_bundle_with_config(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env"]

[[worktrees]]
name = "alpha"
"#
            .to_string(),
        );
        let bundle = &test_bundle.bundle;
        fs::write(bundle.repo_root.join(".env"), "ROOT=1\n").expect("write .env");

        let message = execute_action(&bundle, Some(&bundle.worktrees[0]), UiAction::CopySelected)
            .expect("copy action")
            .expect("message");

        assert!(message.contains("copy complete"), "{message}");
        assert!(bundle.worktrees[0].path.join(".env").exists());
    }

    #[test]
    fn execute_action_remove_selected_removes_existing_worktree() {
        let test_bundle = load_test_bundle();
        let bundle = &test_bundle.bundle;

        execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::EnsureSelected,
        )
        .expect("ensure action");
        let message = execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::RemoveSelected,
        )
        .expect("remove action")
        .expect("message");

        assert!(message.contains("removed"), "{message}");
        assert!(!bundle.worktrees[0].path.exists());
    }

    #[test]
    fn execute_action_prune_repo_removes_stale_registration() {
        let test_bundle = load_test_bundle();
        let bundle = &test_bundle.bundle;

        execute_action(
            &bundle,
            Some(&bundle.worktrees[0]),
            UiAction::EnsureSelected,
        )
        .expect("ensure action");
        fs::remove_dir_all(&bundle.worktrees[0].path).expect("remove worktree dir");

        let message = execute_action(&bundle, None, UiAction::PruneRepo)
            .expect("prune action")
            .expect("message");

        assert!(message.contains("prune complete"), "{message}");

        let git_output = Command::new("git")
            .args(["worktree", "list", "--porcelain"])
            .current_dir(&bundle.repo_root)
            .output()
            .expect("git worktree list failed");
        assert!(git_output.status.success());
        let git_stdout = String::from_utf8_lossy(&git_output.stdout);
        assert!(
            !git_stdout.contains(&bundle.worktrees[0].path.display().to_string()),
            "{git_stdout}"
        );
    }

    #[test]
    fn execute_action_reconcile_repo_reports_drift() {
        let test_bundle = load_test_bundle_with_config(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"

[[worktrees]]
name = "gamma"
"#
            .to_string(),
        );
        let bundle = &test_bundle.bundle;
        let unmanaged_path = bundle
            .repo_root
            .parent()
            .expect("repo parent")
            .join("worktrees/repo-alpha/manual");

        let git_output = Command::new("git")
            .args([
                "worktree",
                "add",
                unmanaged_path.to_str().expect("path utf-8"),
                "-b",
                "manual",
                "main",
            ])
            .current_dir(&bundle.repo_root)
            .output()
            .expect("git worktree add failed");
        assert!(git_output.status.success());

        let message = execute_action(&bundle, None, UiAction::ReconcileRepo)
            .expect("reconcile action")
            .expect("message");

        assert!(message.contains("reconcile complete"), "{message}");
    }

    #[test]
    fn execute_action_adopt_unmanaged_repo_updates_config() {
        let test_bundle = load_test_bundle();
        let bundle = &test_bundle.bundle;
        let unmanaged_path = bundle
            .repo_root
            .parent()
            .expect("repo parent")
            .join("worktrees/repo-alpha/manual");

        let git_output = Command::new("git")
            .args([
                "worktree",
                "add",
                unmanaged_path.to_str().expect("path utf-8"),
                "-b",
                "manual",
                "main",
            ])
            .current_dir(&bundle.repo_root)
            .output()
            .expect("git worktree add failed");
        assert!(git_output.status.success());

        let message = execute_action(&bundle, None, UiAction::AdoptUnmanagedRepo)
            .expect("adopt action")
            .expect("message");

        assert!(message.contains("adopt complete"), "{message}");

        let config_text =
            fs::read_to_string(bundle.repo_root.join(".wtk/config.toml")).expect("read config");
        assert!(config_text.contains("manual"), "{config_text}");
    }

    #[test]
    fn execute_action_drop_missing_repo_updates_config() {
        let test_bundle = load_test_bundle_with_config(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"

[[worktrees]]
name = "gamma"
"#
            .to_string(),
        );
        let bundle = &test_bundle.bundle;

        let message = execute_action(&bundle, None, UiAction::DropMissingRepo)
            .expect("drop-missing action")
            .expect("message");

        assert!(message.contains("drop-missing complete"), "{message}");

        let config_text =
            fs::read_to_string(bundle.repo_root.join(".wtk/config.toml")).expect("read config");
        assert!(!config_text.contains("gamma"), "{config_text}");
    }

    #[test]
    fn clamp_selection_tracks_current_worktree_count() {
        assert_eq!(clamp_selection(0, 0), None);
        assert_eq!(clamp_selection(0, 1), Some(0));
        assert_eq!(clamp_selection(3, 1), Some(0));
        assert_eq!(clamp_selection(3, 2), Some(1));
    }

    #[test]
    fn next_selection_uses_current_worktree_count() {
        assert_eq!(next_selection(0, 0), None);
        assert_eq!(next_selection(0, 1), Some(0));
        assert_eq!(next_selection(0, 2), Some(1));
        assert_eq!(next_selection(1, 2), Some(1));
    }
}
