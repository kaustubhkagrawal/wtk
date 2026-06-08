use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use tempfile::{TempDir, tempdir};

fn wtk_bin() -> PathBuf {
    std::env::var_os("CARGO_BIN_EXE_wtk")
        .map(PathBuf::from)
        .expect("CARGO_BIN_EXE_wtk not set")
}

fn run_wtk(args: &[&str]) -> std::process::Output {
    Command::new(wtk_bin())
        .args(args)
        .output()
        .expect("failed to run wtk")
}

fn run_wtk_in(repo_root: &Path, args: &[&str]) -> std::process::Output {
    Command::new(wtk_bin())
        .current_dir(repo_root)
        .args(args)
        .output()
        .expect("failed to run wtk")
}

fn run_wtk_with_input(args: &[&str], input: &str) -> std::process::Output {
    let mut child = Command::new(wtk_bin())
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("failed to run wtk with input");

    child
        .stdin
        .as_mut()
        .expect("stdin not captured")
        .write_all(input.as_bytes())
        .expect("failed to write stdin");

    child.wait_with_output().expect("failed to wait on wtk")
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

fn init_repo_with_wtk(parent: &TempDir, name: &str) -> PathBuf {
    let repo_root = parent.path().join(name);
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let output = run_wtk(&[
        "init",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "wtk init failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    repo_root
}

fn write_legacy_config(repo_root: &Path) {
    fs::create_dir_all(repo_root.join(".wtk")).expect("create .wtk dir");
    fs::write(
        repo_root.join(".wtk/config.toml"),
        r#"
worktrees_dir = "../worktrees"

[[worktrees]]
name = "alpha"
"#,
    )
    .expect("write legacy config");
}

fn write_wtk_config(repo_root: &Path, contents: &str) {
    fs::create_dir_all(repo_root.join(".wtk")).expect("create .wtk dir");
    fs::write(repo_root.join(".wtk/config.toml"), contents).expect("write config");
}

fn write_wtk_local_config(repo_root: &Path, contents: &str) {
    fs::create_dir_all(repo_root.join(".wtk")).expect("create .wtk dir");
    fs::write(repo_root.join(".wtk/config.local.toml"), contents).expect("write local config");
}

#[test]
fn help_includes_proxy_usage() {
    let output = run_wtk(&["--help"]);
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("wtk <worktree> <command...>"), "{stdout}");
    assert!(
        stdout.contains("wtk <worktree> up [--copy] [--setup] [--dry-run]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk <worktree> copy [--dry-run] [-- <pattern...>]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk <worktree> rm [--delete-branch] [--force] [--dry-run]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk <worktree> shell [--dry-run] <command>"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk add <name> [--repo <path>] [--copy-from <name>] [--local] [--branch <name>] [--from <ref>] [--path <path>] [--up] [--dry-run]"),
        "{stdout}"
    );
    assert!(
        stdout.contains(
            "wtk exec <selector> [--repo <path>] [--dry-run] [--shell <command> | -- <command...>]"
        ),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk path <selector> [--repo <path>]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk prune [--repo <path>] [--dry-run]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk reconcile [--repo <path>] [--porcelain] [--drop-missing] [--adopt-unmanaged] [--local] [--dry-run]"),
        "{stdout}"
    );
    assert!(
        stdout.contains("wtk rename <old> <new> [--repo <path>]"),
        "{stdout}"
    );
    assert!(stdout.contains("wtk untrust [--repo <path>]"), "{stdout}");
    assert!(
        stdout.contains("wtk drop <name> [--repo <path>] [--rm] [--delete-branch] [--force]"),
        "{stdout}"
    );
}

#[test]
fn proxy_help_works_without_repo_context() {
    let output = run_wtk(&["alpha", "--help"]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("wtk <worktree> <command...>"), "{stdout}");
    assert!(stdout.contains("Selectors:"), "{stdout}");
}

#[test]
fn init_force_overwrites_existing_config() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../old"

[[worktrees]]
name = "legacy"
"#,
    );

    let output = run_wtk(&[
        "init",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--force",
    ]);
    assert!(
        output.status.success(),
        "init --force failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let config_text = fs::read_to_string(repo_root.join(".wtk/config.toml")).expect("read config");
    assert!(config_text.contains("name = \"alpha\""), "{config_text}");
    assert!(!config_text.contains("name = \"legacy\""), "{config_text}");
}

#[test]
fn mcp_print_codex_renders_toml_snippet() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[mcp_servers.superset]
transport = "http"
url = "https://example.com/mcp"

[mcp_servers.secure]
transport = "http"
url = "https://secure.example.com/mcp"
headers = { Authorization = "Bearer token" }

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "codex",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "mcp print codex failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("[mcp_servers.superset]"), "{stdout}");
    assert!(
        stdout.contains("url = \"https://example.com/mcp\""),
        "{stdout}"
    );
    assert!(
        stdout.contains("# add headers manually for Codex if required by this server."),
        "{stdout}"
    );
}

#[test]
fn mcp_print_claude_renders_json_with_headers() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[mcp_servers.secure]
transport = "http"
url = "https://secure.example.com/mcp"
headers = { Authorization = "Bearer token" }

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "claude",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "mcp print claude failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("\"mcpServers\""), "{stdout}");
    assert!(stdout.contains("\"secure\""), "{stdout}");
    assert!(
        stdout.contains("\"Authorization\": \"Bearer token\""),
        "{stdout}"
    );
}

#[test]
fn mcp_print_claude_code_alias_renders_json() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[mcp_servers.secure]
transport = "http"
url = "https://secure.example.com/mcp"
headers = { Authorization = "Bearer token" }

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "claude-code",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "mcp print claude-code failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("\"mcpServers\""), "{stdout}");
    assert!(stdout.contains("\"secure\""), "{stdout}");
    assert!(
        stdout.contains("\"Authorization\": \"Bearer token\""),
        "{stdout}"
    );
}

#[test]
fn mcp_print_cursor_alias_renders_json() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[mcp_servers.secure]
transport = "http"
url = "https://secure.example.com/mcp"
headers = { Authorization = "Bearer token" }

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "cursor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "mcp print cursor failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("\"mcpServers\""), "{stdout}");
    assert!(stdout.contains("\"secure\""), "{stdout}");
    assert!(
        stdout.contains("\"Authorization\": \"Bearer token\""),
        "{stdout}"
    );
}

#[test]
fn mcp_print_rejects_unknown_client() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[mcp_servers.superset]
transport = "http"
url = "https://example.com/mcp"

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "unknown",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(!output.status.success(), "expected unknown client to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Unsupported client"), "{stderr}");
}

#[test]
fn init_without_force_rejects_existing_config() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk(&[
        "init",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        !output.status.success(),
        "expected init without force to fail"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("Config already exists"), "{stderr}");
}

#[test]
fn trust_without_committed_hooks_reports_noop() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("No committed hooks are defined"),
        "{stdout}"
    );
}

#[test]
fn trust_when_already_trusted_reports_noop() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > committed.txt"]

[[worktrees]]
name = "alpha"
"#,
    );

    let first = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(first.status.success());

    let second = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(second.status.success());

    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(stdout.contains("already trusted"), "{stdout}");
}

#[test]
fn trust_without_yes_can_be_aborted() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > committed.txt"]

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk_with_input(
        &[
            "trust",
            "--repo",
            repo_root.to_str().expect("repo path utf-8"),
        ],
        "n\n",
    );
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Aborted."), "{stdout}");
}

#[test]
fn mcp_print_rejects_missing_servers() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "mcp",
        "print",
        "codex",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        !output.status.success(),
        "expected missing mcp servers to fail"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No [mcp_servers.*] entries"), "{stderr}");
}

#[test]
fn list_reports_empty_config_state() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("No configured worktrees."), "{stdout}");
}

#[test]
fn list_porcelain_reports_empty_config_state() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        output.status.success(),
        "list porcelain failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert_eq!(stdout.trim(), "status empty", "{stdout}");
}

#[test]
fn doctor_warns_when_no_worktrees_are_configured() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk(&[
        "doctor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "doctor failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("configured_worktrees = 0"), "{stdout}");
    assert!(
        stdout.contains("warning: no worktrees are configured"),
        "{stdout}"
    );
}

#[test]
fn path_rejects_empty_config_with_clear_error() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk(&[
        "path",
        "all",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(!output.status.success(), "expected path to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No worktrees are configured"), "{stderr}");
}

#[test]
fn proxy_up_rejects_empty_config_with_clear_error() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(&repo_root, r#"worktrees_dir = "../worktrees/repo-alpha""#);

    let output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(!output.status.success(), "expected proxy up to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("No worktrees are configured"), "{stderr}");
}

#[test]
fn add_creates_new_configured_worktree_entry() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("gamma"), "{stdout}");
}

#[test]
fn add_copy_from_clones_worktree_specific_overrides() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[commands]
lint = ["printf global > global.txt"]

[[worktrees]]
name = "alpha"

[worktrees.env]
ALPHA_ENV = "1"

[worktrees.commands]
test = ["printf copied > copied.txt"]
"#,
    );

    let add_output = run_wtk(&[
        "add",
        "beta",
        "--copy-from",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let up_output = run_wtk_in(&repo_root, &["beta", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let task_output = run_wtk_in(&repo_root, &["beta", "task", "test"]);
    assert!(
        task_output.status.success(),
        "task failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&task_output.stdout),
        String::from_utf8_lossy(&task_output.stderr)
    );

    let copied_file = temp.path().join("worktrees/repo-alpha/beta/copied.txt");
    assert!(copied_file.exists(), "expected copied task override to run");
}

#[test]
fn add_up_creates_worktree_immediately() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--up",
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/gamma");
    assert!(
        worktree_root.exists(),
        "expected gamma worktree to be created"
    );
}

#[test]
fn add_accepts_explicit_branch_from_and_path() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--branch",
        "feature/gamma",
        "--from",
        "develop",
        "--path",
        "custom/gamma",
    ]);
    assert!(
        output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("worktree gamma"), "{stdout}");
    assert!(stdout.contains("branch feature/gamma"), "{stdout}");
    assert!(stdout.contains("from develop"), "{stdout}");
    assert!(
        stdout.contains("/worktrees/repo-alpha/custom/gamma"),
        "{stdout}"
    );
}

#[test]
fn add_dry_run_does_not_write_config() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--dry-run",
    ]);
    assert!(
        output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Would update"), "{stdout}");

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let list_stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(!list_stdout.contains("gamma"), "{list_stdout}");
}

#[test]
fn add_local_writes_worktree_to_local_override_only() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--local",
    ]);
    assert!(
        output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let base_config = fs::read_to_string(repo_root.join(".wtk/config.toml")).expect("read base");
    let local_config =
        fs::read_to_string(repo_root.join(".wtk/config.local.toml")).expect("read local");

    assert!(!base_config.contains("gamma"), "{base_config}");
    assert!(local_config.contains("gamma"), "{local_config}");

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("gamma"), "{stdout}");
}

#[test]
fn add_local_up_creates_worktree_from_local_override() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--local",
        "--up",
    ]);
    assert!(
        output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/gamma");
    assert!(
        worktree_root.exists(),
        "expected gamma worktree to be created"
    );
}

#[test]
fn add_rejects_duplicate_worktree_names() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "add",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(!output.status.success(), "expected duplicate add to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");
}

#[test]
fn add_copy_from_resets_default_branch_and_path_to_new_name() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--copy-from",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("worktree gamma"), "{stdout}");
    assert!(stdout.contains("branch wtk/gamma"), "{stdout}");
    assert!(stdout.contains("path "), "{stdout}");
    assert!(stdout.contains("/worktrees/repo-alpha/gamma"), "{stdout}");
}

#[test]
fn rename_updates_configured_worktree_name_in_list_output() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "rename",
        "alpha",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "rename failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("gamma"), "{stdout}");
    assert!(!stdout.contains("alpha  "), "{stdout}");
}

#[test]
fn rename_rejects_existing_target_name() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "rename",
        "alpha",
        "beta",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        !output.status.success(),
        "expected duplicate rename to fail"
    );

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("already exists"), "{stderr}");
}

#[test]
fn rename_moves_existing_worktree_path_and_default_branch() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let old_worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    let new_worktree_root = parent.path().join("worktrees/repo-alpha/gamma");
    assert!(
        old_worktree_root.exists(),
        "expected alpha worktree to exist"
    );

    let rename_output = run_wtk(&[
        "rename",
        "alpha",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        rename_output.status.success(),
        "rename failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&rename_output.stdout),
        String::from_utf8_lossy(&rename_output.stderr)
    );

    assert!(
        !old_worktree_root.exists(),
        "old worktree path should be gone"
    );
    assert!(new_worktree_root.exists(), "new worktree path should exist");

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(stdout.contains("worktree gamma"), "{stdout}");
    assert!(stdout.contains("branch wtk/gamma"), "{stdout}");
    assert!(stdout.contains("/worktrees/repo-alpha/gamma"), "{stdout}");

    let old_branch_output = Command::new("git")
        .args(["branch", "--list", "wtk/alpha"])
        .current_dir(&repo_root)
        .output()
        .expect("git branch failed");
    assert!(old_branch_output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&old_branch_output.stdout).trim(),
        ""
    );

    let new_branch_output = Command::new("git")
        .args(["branch", "--list", "wtk/gamma"])
        .current_dir(&repo_root)
        .output()
        .expect("git branch failed");
    assert!(new_branch_output.status.success());
    assert!(String::from_utf8_lossy(&new_branch_output.stdout).contains("wtk/gamma"));
}

#[test]
fn drop_removes_configured_worktree_entry_when_missing() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "drop",
        "beta",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "drop failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(!stdout.contains("beta"), "{stdout}");
}

#[test]
fn drop_rejects_present_worktree_without_rm() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk(&[
        "drop",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(!output.status.success(), "expected drop to fail");

    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("--rm"), "{stderr}");
}

#[test]
fn drop_with_rm_removes_worktree_and_config_entry() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(worktree_root.exists(), "expected alpha worktree to exist");

    let output = run_wtk(&[
        "drop",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--rm",
        "--delete-branch",
    ]);
    assert!(
        output.status.success(),
        "drop failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(!worktree_root.exists(), "expected worktree to be removed");

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        list_output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&list_output.stdout),
        String::from_utf8_lossy(&list_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(!stdout.contains("worktree alpha"), "{stdout}");

    let branch_output = Command::new("git")
        .args(["branch", "--list", "wtk/alpha"])
        .current_dir(&repo_root)
        .output()
        .expect("git branch failed");
    assert!(branch_output.status.success());
    assert_eq!(String::from_utf8_lossy(&branch_output.stdout).trim(), "");
}

#[test]
fn default_init_avoids_cross_repo_worktree_collisions() {
    let parent = tempdir().expect("tempdir");
    let repo_alpha = init_repo_with_wtk(&parent, "repo-alpha");
    let repo_beta = init_repo_with_wtk(&parent, "repo-beta");

    let output_alpha = run_wtk_in(&repo_alpha, &["alpha", "up"]);
    assert!(
        output_alpha.status.success(),
        "first repo up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output_alpha.stdout),
        String::from_utf8_lossy(&output_alpha.stderr)
    );

    let output_beta = run_wtk_in(&repo_beta, &["alpha", "up"]);
    assert!(
        output_beta.status.success(),
        "second repo up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output_beta.stdout),
        String::from_utf8_lossy(&output_beta.stderr)
    );
}

#[test]
fn repeated_up_reports_existing_worktree() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let first = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        first.status.success(),
        "first up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );

    let second = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        second.status.success(),
        "second up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&second.stdout),
        String::from_utf8_lossy(&second.stderr)
    );

    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(stdout.contains("[alpha] existing"), "{stdout}");
}

#[test]
fn up_recreates_worktree_after_manual_deletion() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let first = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        first.status.success(),
        "first up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&first.stdout),
        String::from_utf8_lossy(&first.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(worktree_root.exists(), "expected alpha worktree to exist");
    fs::remove_dir_all(&worktree_root).expect("remove worktree dir");
    assert!(!worktree_root.exists(), "expected worktree dir to be gone");

    let second = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        second.status.success(),
        "second up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&second.stdout),
        String::from_utf8_lossy(&second.stderr)
    );

    let stdout = String::from_utf8_lossy(&second.stdout);
    assert!(stdout.contains("[alpha] created"), "{stdout}");
    assert!(
        worktree_root.exists(),
        "expected pruned worktree to be recreated"
    );
}

#[test]
fn prune_command_removes_stale_worktree_registration() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    fs::remove_dir_all(&worktree_root).expect("remove worktree dir");

    let dry_run = run_wtk(&[
        "prune",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--dry-run",
    ]);
    assert!(
        dry_run.status.success(),
        "prune dry-run failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&dry_run.stdout),
        String::from_utf8_lossy(&dry_run.stderr)
    );
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(
        dry_stdout.contains("Removing worktrees/alpha"),
        "{dry_stdout}"
    );

    let output = run_wtk(&[
        "prune",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "prune failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("Removing worktrees/alpha"), "{stdout}");

    let git_output = Command::new("git")
        .args(["worktree", "list", "--porcelain"])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree list failed");
    assert!(git_output.status.success());
    let git_stdout = String::from_utf8_lossy(&git_output.stdout);
    assert!(
        !git_stdout.contains("/worktrees/repo-alpha/alpha"),
        "{git_stdout}"
    );
}

#[test]
fn doctor_warns_about_shared_legacy_worktrees_dir() {
    let temp = tempdir().expect("tempdir");
    let repo_root = temp.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);
    write_legacy_config(&repo_root);

    let output = run_wtk(&[
        "doctor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "stderr={}",
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("warning:"), "{stdout}");
    assert!(stdout.contains("shared across sibling repos"), "{stdout}");
}

#[test]
fn list_porcelain_reports_machine_readable_worktree_state() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(
        output.status.success(),
        "list failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("worktree alpha"), "{stdout}");
    assert!(stdout.contains("status present"), "{stdout}");
    assert!(stdout.contains("branch wtk/alpha"), "{stdout}");
    assert!(stdout.contains("path "), "{stdout}");
}

#[test]
fn untrusted_repo_skips_committed_hooks_but_runs_local_hooks() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let committed_marker = repo_root.join("committed.txt");
    let local_marker = repo_root.join("local.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > {committed_marker}"]

[[worktrees]]
name = "alpha"
"#,
            committed_marker = committed_marker.display(),
        ),
    );
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[hooks]
post_up = ["printf local > {local_marker}"]
"#,
            local_marker = local_marker.display(),
        ),
    );

    let output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(
        !committed_marker.exists(),
        "committed hook marker should not exist"
    );
    assert!(local_marker.exists(), "local hook marker should exist");
}

#[test]
fn trust_command_allows_committed_hooks_to_run() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let committed_marker = repo_root.join("committed.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > {committed_marker}"]

[[worktrees]]
name = "alpha"
"#,
            committed_marker = committed_marker.display(),
        ),
    );

    let trust_output = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(
        trust_output.status.success(),
        "trust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&trust_output.stdout),
        String::from_utf8_lossy(&trust_output.stderr)
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    assert!(
        committed_marker.exists(),
        "committed hook marker should exist after trust"
    );
}

#[test]
fn untrust_revokes_committed_hook_execution() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let committed_marker = repo_root.join("committed.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > {committed_marker}"]

[[worktrees]]
name = "alpha"
"#,
            committed_marker = committed_marker.display(),
        ),
    );

    let trust_output = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(
        trust_output.status.success(),
        "trust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&trust_output.stdout),
        String::from_utf8_lossy(&trust_output.stderr)
    );

    let untrust_output = run_wtk(&[
        "untrust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        untrust_output.status.success(),
        "untrust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&untrust_output.stdout),
        String::from_utf8_lossy(&untrust_output.stderr)
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    assert!(
        !committed_marker.exists(),
        "committed hook should not run after untrust"
    );
}

#[test]
fn untrust_removes_trust_file_and_doctor_reports_untrusted() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > committed.txt"]

[[worktrees]]
name = "alpha"
"#,
    );

    let trust_output = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(
        trust_output.status.success(),
        "trust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&trust_output.stdout),
        String::from_utf8_lossy(&trust_output.stderr)
    );

    let untrust_output = run_wtk(&[
        "untrust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        untrust_output.status.success(),
        "untrust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&untrust_output.stdout),
        String::from_utf8_lossy(&untrust_output.stderr)
    );

    assert!(
        !repo_root.join(".wtk/trust.toml").exists(),
        "expected trust file to be removed"
    );

    let doctor_output = run_wtk(&[
        "doctor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        doctor_output.status.success(),
        "doctor failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&doctor_output.stdout),
        String::from_utf8_lossy(&doctor_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&doctor_output.stdout);
    assert!(stdout.contains("hook_trust = untrusted"), "{stdout}");
}

#[test]
fn doctor_reports_hook_trust_state() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[hooks]
post_up = ["printf committed > committed.txt"]

[[worktrees]]
name = "alpha"
"#,
    );

    let output = run_wtk(&[
        "doctor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "doctor failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("hook_trust = untrusted"), "{stdout}");
}

#[test]
fn reconcile_reports_missing_and_unmanaged_worktrees() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(
        git_output.status.success(),
        "git worktree add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&git_output.stdout),
        String::from_utf8_lossy(&git_output.stderr)
    );

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("missing configured worktrees:"), "{stdout}");
    assert!(stdout.contains("gamma"), "{stdout}");
    assert!(stdout.contains("unmanaged git worktrees:"), "{stdout}");
    assert!(stdout.contains("manual"), "{stdout}");
}

#[test]
fn reconcile_reports_in_sync_when_no_drift_exists() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");
    let up_output = run_wtk_in(&repo_root, &["all", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Configuration and git worktrees are in sync."),
        "{stdout}"
    );
}

#[test]
fn reconcile_drop_missing_removes_missing_config_entries() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        add_output.status.success(),
        "add failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&add_output.stdout),
        String::from_utf8_lossy(&add_output.stderr)
    );

    let dry_run = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--drop-missing",
        "--dry-run",
    ]);
    assert!(
        dry_run.status.success(),
        "reconcile dry-run failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&dry_run.stdout),
        String::from_utf8_lossy(&dry_run.stderr)
    );
    let dry_stdout = String::from_utf8_lossy(&dry_run.stdout);
    assert!(
        dry_stdout.contains("Would remove missing config entry 'gamma'"),
        "{dry_stdout}"
    );

    let dry_list = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(dry_list.status.success());
    let dry_list_stdout = String::from_utf8_lossy(&dry_list.stdout);
    assert!(dry_list_stdout.contains("gamma"), "{dry_list_stdout}");

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--drop-missing",
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Removed missing config entry 'gamma'"),
        "{stdout}"
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(list_output.status.success());
    let list_stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(!list_stdout.contains("gamma"), "{list_stdout}");
}

#[test]
fn reconcile_drop_missing_noops_when_nothing_is_missing() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");
    let up_output = run_wtk_in(&repo_root, &["all", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--drop-missing",
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("No missing config entries to remove."),
        "{stdout}"
    );
    assert!(
        stdout.contains("Configuration and git worktrees are in sync."),
        "{stdout}"
    );
}

#[test]
fn reconcile_porcelain_reports_machine_readable_drift() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(add_output.status.success());

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(git_output.status.success());

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(output.status.success());

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("kind configured_missing"), "{stdout}");
    assert!(stdout.contains("name gamma"), "{stdout}");
    assert!(stdout.contains("kind git_unmanaged"), "{stdout}");
    assert!(stdout.contains("branch refs/heads/manual"), "{stdout}");
}

#[test]
fn doctor_reports_reconcile_drift_counts() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let add_output = run_wtk(&[
        "add",
        "gamma",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(add_output.status.success());

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(git_output.status.success());

    let output = run_wtk(&[
        "doctor",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "doctor failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("configured_missing = 3"), "{stdout}");
    assert!(stdout.contains("git_unmanaged = 1"), "{stdout}");
    assert!(
        stdout.contains("warning: some configured worktrees are missing"),
        "{stdout}"
    );
    assert!(
        stdout.contains("warning: some git worktrees are not configured"),
        "{stdout}"
    );
}

#[test]
fn reconcile_adopt_unmanaged_adds_configured_worktree_entries() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(git_output.status.success());

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--adopt-unmanaged",
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Adopted unmanaged worktree 'manual'"),
        "{stdout}"
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(list_output.status.success());
    let list_stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(list_stdout.contains("worktree manual"), "{list_stdout}");
    assert!(list_stdout.contains("branch manual"), "{list_stdout}");

    let reconcile_output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(reconcile_output.status.success());
    let reconcile_stdout = String::from_utf8_lossy(&reconcile_output.stdout);
    assert!(
        !reconcile_stdout.contains("unmanaged git worktrees:"),
        "{reconcile_stdout}"
    );
}

#[test]
fn reconcile_adopt_unmanaged_local_writes_to_local_override() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(git_output.status.success());

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--adopt-unmanaged",
        "--local",
    ]);
    assert!(output.status.success());

    let base_config = fs::read_to_string(repo_root.join(".wtk/config.toml")).expect("read base");
    let local_config =
        fs::read_to_string(repo_root.join(".wtk/config.local.toml")).expect("read local");

    assert!(!base_config.contains("manual"), "{base_config}");
    assert!(local_config.contains("manual"), "{local_config}");
}

#[test]
fn reconcile_adopt_unmanaged_dry_run_does_not_write_config() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let unmanaged_path = parent.path().join("worktrees/repo-alpha/manual");
    let git_output = Command::new("git")
        .args([
            "worktree",
            "add",
            unmanaged_path.to_str().expect("path utf-8"),
            "-b",
            "manual",
            "main",
        ])
        .current_dir(&repo_root)
        .output()
        .expect("git worktree add failed");
    assert!(git_output.status.success());

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--adopt-unmanaged",
        "--dry-run",
    ]);
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("Would adopt unmanaged worktree 'manual'"),
        "{stdout}"
    );

    let list_output = run_wtk(&[
        "list",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--porcelain",
    ]);
    assert!(list_output.status.success());
    let list_stdout = String::from_utf8_lossy(&list_output.stdout);
    assert!(!list_stdout.contains("worktree manual"), "{list_stdout}");
}

#[test]
fn reconcile_adopt_unmanaged_noops_when_nothing_is_unmanaged() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");
    let up_output = run_wtk_in(&repo_root, &["all", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk(&[
        "reconcile",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--adopt-unmanaged",
    ]);
    assert!(
        output.status.success(),
        "reconcile failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        stdout.contains("No unmanaged git worktrees to adopt."),
        "{stdout}"
    );
    assert!(
        stdout.contains("Configuration and git worktrees are in sync."),
        "{stdout}"
    );
}

#[test]
fn shell_proxy_runs_pre_and_post_exec_hooks() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let pre_marker = repo_root.join("pre.txt");
    let cmd_marker = repo_root.join("command.txt");
    let post_marker = repo_root.join("post.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"

[worktrees.hooks]
pre_exec = ["printf pre > {pre_marker}"]
post_exec = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[[worktrees]]
name = "alpha"

[worktrees.hooks]
pre_exec = ["printf pre > {pre_marker}"]
post_exec = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk_in(
        &repo_root,
        &[
            "alpha",
            "sh",
            "-lc",
            &format!("printf command > {}", cmd_marker.display()),
        ],
    );
    assert!(
        output.status.success(),
        "exec failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(pre_marker.exists(), "pre-exec marker should exist");
    assert!(cmd_marker.exists(), "proxied command marker should exist");
    assert!(post_marker.exists(), "post-exec marker should exist");
}

#[test]
fn shell_proxy_mode_runs_real_shell_expressions() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let cmd_marker = parent.path().join("command.txt");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk_in(
        &repo_root,
        &[
            "alpha",
            "shell",
            &format!("printf shell-mode > {}", cmd_marker.display()),
        ],
    );
    assert!(
        output.status.success(),
        "shell mode failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let marker_contents = fs::read_to_string(&cmd_marker).expect("read marker");
    assert_eq!(marker_contents, "shell-mode");
}

#[test]
fn exec_command_runs_shell_mode_from_repo_override() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let cmd_marker = parent.path().join("managed.txt");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let exec_output = run_wtk(&[
        "exec",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--shell",
        &format!("printf managed > {}", cmd_marker.display()),
    ]);
    assert!(
        exec_output.status.success(),
        "exec failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&exec_output.stdout),
        String::from_utf8_lossy(&exec_output.stderr)
    );

    let marker_contents = fs::read_to_string(&cmd_marker).expect("read marker");
    assert_eq!(marker_contents, "managed");
}

#[test]
fn exec_command_runs_argv_proxy_from_repo_override() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let exec_output = run_wtk(&[
        "exec",
        "alpha",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--",
        "pwd",
    ]);
    assert!(
        exec_output.status.success(),
        "exec failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&exec_output.stdout),
        String::from_utf8_lossy(&exec_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&exec_output.stdout);
    assert!(
        stdout.contains(
            &parent
                .path()
                .join("worktrees/repo-alpha/alpha")
                .display()
                .to_string()
        ),
        "{stdout}"
    );
}

#[test]
fn path_command_prints_selected_worktree_paths() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let output = run_wtk(&[
        "path",
        "alpha,beta",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
    ]);
    assert!(
        output.status.success(),
        "path failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    let lines = stdout.lines().collect::<Vec<_>>();
    assert_eq!(lines.len(), 2, "{stdout}");
    assert!(
        lines[0].ends_with("/worktrees/repo-alpha/alpha"),
        "{stdout}"
    );
    assert!(lines[1].ends_with("/worktrees/repo-alpha/beta"), "{stdout}");
}

#[test]
fn run_action_executes_pre_and_post_run_hooks() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let pre_marker = repo_root.join("pre-run.txt");
    let run_marker = repo_root.join("run.txt");
    let post_marker = repo_root.join("post-run.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"
run = ["printf run > {run_marker}"]

[[worktrees]]
name = "alpha"
"#,
            run_marker = run_marker.display(),
        ),
    );
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[hooks]
pre_run = ["printf pre > {pre_marker}"]
post_run = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk_in(&repo_root, &["alpha", "run"]);
    assert!(
        output.status.success(),
        "run failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    assert!(pre_marker.exists(), "pre-run marker should exist");
    assert!(run_marker.exists(), "run marker should exist");
    assert!(post_marker.exists(), "post-run marker should exist");
}

#[test]
fn dry_run_prints_hooks_without_executing_them() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let pre_marker = repo_root.join("dry-pre.txt");
    let run_marker = repo_root.join("dry-run.txt");
    let post_marker = repo_root.join("dry-post.txt");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"
run = ["printf run > {run_marker}"]

[[worktrees]]
name = "alpha"
"#,
            run_marker = run_marker.display(),
        ),
    );
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[hooks]
pre_run = ["printf pre > {pre_marker}"]
post_run = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let output = run_wtk_in(&repo_root, &["alpha", "run", "--dry-run"]);
    assert!(
        output.status.success(),
        "dry-run failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(stdout.contains("hook pre_run:"), "{stdout}");
    assert!(stdout.contains("hook post_run:"), "{stdout}");
    assert!(!pre_marker.exists(), "pre-run marker should not exist");
    assert!(!run_marker.exists(), "run marker should not exist");
    assert!(!post_marker.exists(), "post-run marker should not exist");
}

#[test]
fn configured_copy_patterns_sync_repo_files_into_worktree() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    fs::create_dir_all(repo_root.join("config")).expect("create config dir");
    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    fs::write(repo_root.join("config/app.json"), "{ \"ok\": true }\n").expect("write app.json");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env", "config/*.json"]

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        worktree_root.join(".env").exists(),
        "expected .env to be copied"
    );
    assert!(
        worktree_root.join("config/app.json").exists(),
        "expected nested json to be copied"
    );
}

#[test]
fn explicit_copy_patterns_override_config_defaults() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    fs::create_dir_all(repo_root.join("settings")).expect("create settings dir");
    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    fs::write(repo_root.join("settings/dev.yaml"), "ok: true\n").expect("write yaml");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env"]

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy", "--", "settings/*.yaml"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        !worktree_root.join(".env").exists(),
        "default include should not run when explicit patterns are passed"
    );
    assert!(
        worktree_root.join("settings/dev.yaml").exists(),
        "explicit yaml pattern should be copied"
    );
}

#[test]
fn copy_dry_run_prints_target_paths_without_writing_files() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env"]

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy", "--dry-run"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&copy_output.stdout);
    assert!(stdout.contains(".env ->"), "{stdout}");

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        !worktree_root.join(".env").exists(),
        "dry-run should not write target files"
    );
}

#[test]
fn copy_preserves_nested_relative_paths() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    fs::create_dir_all(repo_root.join("config/dev")).expect("create nested config dir");
    fs::write(repo_root.join("config/dev/app.json"), "{ \"ok\": true }\n")
        .expect("write nested json");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy", "--", "config/dev/*.json"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        worktree_root.join("config/dev/app.json").exists(),
        "expected nested relative path to be preserved"
    );
}

#[test]
fn copy_skips_files_excluded_by_config() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    fs::write(repo_root.join(".env.local"), "SECRET=1\n").expect("write .env.local");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env*"]
exclude = [".env.local"]

[[worktrees]]
name = "alpha"
"#,
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        worktree_root.join(".env").exists(),
        "expected .env to be copied"
    );
    assert!(
        !worktree_root.join(".env.local").exists(),
        "excluded file should not be copied"
    );
}

#[test]
fn copy_runs_pre_and_post_copy_hooks() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let pre_marker = repo_root.join("pre-copy.txt");
    let post_marker = repo_root.join("post-copy.txt");
    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    write_wtk_config(
        &repo_root,
        r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env"]

[[worktrees]]
name = "alpha"
"#,
    );
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[hooks]
pre_copy = ["printf pre > {pre_marker}"]
post_copy = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    assert!(pre_marker.exists(), "pre-copy marker should exist");
    assert!(post_marker.exists(), "post-copy marker should exist");
}

#[test]
fn up_with_copy_runs_copy_before_setup_commands() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let setup_marker = repo_root.join("setup-marker.txt");
    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"
setup = ["test -f .env && printf setup > {setup_marker}"]

[copy]
include = [".env"]

[[worktrees]]
name = "alpha"
"#,
            setup_marker = setup_marker.display(),
        ),
    );

    let output = run_wtk_in(&repo_root, &["alpha", "up", "--copy", "--setup"]);
    assert!(
        output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        worktree_root.join(".env").exists(),
        "expected .env to be copied"
    );
    assert!(
        setup_marker.exists(),
        "setup should have observed the copied file and written its marker"
    );
}

#[test]
fn rm_runs_pre_and_post_remove_hooks() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let pre_marker = repo_root.join("pre-rm.txt");
    let post_marker = repo_root.join("post-rm.txt");
    write_wtk_local_config(
        &repo_root,
        &format!(
            r#"
[hooks]
pre_rm = ["printf pre > {pre_marker}"]
post_rm = ["printf post > {post_marker}"]
"#,
            pre_marker = pre_marker.display(),
            post_marker = post_marker.display(),
        ),
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let rm_output = run_wtk_in(&repo_root, &["alpha", "rm"]);
    assert!(
        rm_output.status.success(),
        "rm failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&rm_output.stdout),
        String::from_utf8_lossy(&rm_output.stderr)
    );

    assert!(pre_marker.exists(), "pre-rm marker should exist");
    assert!(post_marker.exists(), "post-rm marker should exist");
}

#[test]
fn trusted_committed_copy_hooks_run_after_trust() {
    let parent = tempdir().expect("tempdir");
    let repo_root = parent.path().join("repo-alpha");
    fs::create_dir_all(&repo_root).expect("create repo dir");
    init_git_repo(&repo_root);

    let committed_marker = repo_root.join("committed-copy.txt");
    fs::write(repo_root.join(".env"), "ROOT=1\n").expect("write .env");
    write_wtk_config(
        &repo_root,
        &format!(
            r#"
worktrees_dir = "../worktrees/repo-alpha"

[copy]
include = [".env"]

[hooks]
post_copy = ["printf committed > {committed_marker}"]

[[worktrees]]
name = "alpha"
"#,
            committed_marker = committed_marker.display(),
        ),
    );

    let trust_output = run_wtk(&[
        "trust",
        "--repo",
        repo_root.to_str().expect("repo path utf-8"),
        "--yes",
    ]);
    assert!(
        trust_output.status.success(),
        "trust failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&trust_output.stdout),
        String::from_utf8_lossy(&trust_output.stderr)
    );

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let copy_output = run_wtk_in(&repo_root, &["alpha", "copy"]);
    assert!(
        copy_output.status.success(),
        "copy failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&copy_output.stdout),
        String::from_utf8_lossy(&copy_output.stderr)
    );

    assert!(
        committed_marker.exists(),
        "trusted committed copy hook should have executed"
    );
}

#[test]
fn rm_removes_existing_worktree() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    assert!(
        worktree_root.exists(),
        "expected worktree to exist before rm"
    );

    let rm_output = run_wtk_in(&repo_root, &["alpha", "rm"]);
    assert!(
        rm_output.status.success(),
        "rm failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&rm_output.stdout),
        String::from_utf8_lossy(&rm_output.stderr)
    );

    assert!(
        !worktree_root.exists(),
        "expected worktree path to be removed by rm"
    );
}

#[test]
fn rm_dry_run_does_not_remove_worktree() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let worktree_root = parent.path().join("worktrees/repo-alpha/alpha");
    let rm_output = run_wtk_in(&repo_root, &["alpha", "rm", "--dry-run"]);
    assert!(
        rm_output.status.success(),
        "rm failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&rm_output.stdout),
        String::from_utf8_lossy(&rm_output.stderr)
    );

    let stdout = String::from_utf8_lossy(&rm_output.stdout);
    assert!(stdout.contains("git -C"), "{stdout}");
    assert!(worktree_root.exists(), "dry-run should not remove worktree");
}

#[test]
fn rm_delete_branch_removes_branch_ref() {
    let parent = tempdir().expect("tempdir");
    let repo_root = init_repo_with_wtk(&parent, "repo-alpha");

    let up_output = run_wtk_in(&repo_root, &["alpha", "up"]);
    assert!(
        up_output.status.success(),
        "up failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&up_output.stdout),
        String::from_utf8_lossy(&up_output.stderr)
    );

    let rm_output = run_wtk_in(&repo_root, &["alpha", "rm", "--delete-branch"]);
    assert!(
        rm_output.status.success(),
        "rm failed: stdout={}\nstderr={}",
        String::from_utf8_lossy(&rm_output.stdout),
        String::from_utf8_lossy(&rm_output.stderr)
    );

    let branch_output = Command::new("git")
        .args(["branch", "--list", "wtk/alpha"])
        .current_dir(&repo_root)
        .output()
        .expect("git branch failed");
    assert!(branch_output.status.success());
    assert_eq!(
        String::from_utf8_lossy(&branch_output.stdout).trim(),
        "",
        "expected wtk/alpha branch to be deleted"
    );
}
