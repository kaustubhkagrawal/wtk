use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, anyhow, bail};

use crate::config::{ConfigBundle, WorktreeConfig};

pub type GitWorktreeMap = BTreeMap<PathBuf, GitWorktreeEntry>;

#[derive(Debug, Clone)]
pub struct GitWorktreeEntry {
    pub path: PathBuf,
    pub branch: Option<String>,
    pub head: Option<String>,
    pub prunable: bool,
}

#[derive(Debug, Clone)]
pub struct BranchStatus {
    pub ahead: usize,
    pub behind: usize,
}

#[derive(Debug)]
pub enum EnsureOutcome {
    Exists,
    DryRun(String),
    Created,
}

#[derive(Debug)]
pub enum RemoveOutcome {
    Missing,
    DryRun(Vec<String>),
    Removed,
}

pub fn discover_repo_root() -> Result<PathBuf> {
    find_git_root_from(Path::new("."))
}

pub fn find_git_root_from(path: &Path) -> Result<PathBuf> {
    let output = Command::new("git")
        .arg("-C")
        .arg(path)
        .arg("rev-parse")
        .arg("--show-toplevel")
        .output()
        .with_context(|| format!("Failed to run git in {}", path.display()))?;

    if !output.status.success() {
        bail!(
            "{}",
            String::from_utf8_lossy(&output.stderr).trim().to_string()
        );
    }

    let stdout = String::from_utf8(output.stdout)?;
    Ok(PathBuf::from(stdout.trim()))
}

pub fn list_git_worktrees(repo_root: &Path) -> Result<GitWorktreeMap> {
    let output = run_git(repo_root, &["worktree", "list", "--porcelain"])?;
    let mut map = BTreeMap::new();
    let mut current: Option<GitWorktreeEntry> = None;

    for line in output.lines() {
        if let Some(rest) = line.strip_prefix("worktree ") {
            if let Some(entry) = current.take() {
                if !entry.prunable {
                    map.insert(entry.path.clone(), entry);
                }
            }

            current = Some(GitWorktreeEntry {
                path: PathBuf::from(rest),
                branch: None,
                head: None,
                prunable: false,
            });
            continue;
        }

        if let Some(rest) = line.strip_prefix("branch ") {
            if let Some(entry) = current.as_mut() {
                entry.branch = Some(rest.to_string());
            }
            continue;
        }

        if let Some(rest) = line.strip_prefix("HEAD ") {
            if let Some(entry) = current.as_mut() {
                entry.head = Some(rest.to_string());
            }
            continue;
        }

        if line.starts_with("prunable ") {
            if let Some(entry) = current.as_mut() {
                entry.prunable = true;
            }
        }
    }

    if let Some(entry) = current.take() {
        if !entry.prunable {
            map.insert(entry.path.clone(), entry);
        }
    }

    Ok(map)
}

pub fn ensure_worktree(
    bundle: &ConfigBundle,
    worktree: &WorktreeConfig,
    dry_run: bool,
) -> Result<EnsureOutcome> {
    let git_map = list_git_worktrees(&bundle.repo_root)?;

    if git_map.contains_key(&worktree.path) {
        return Ok(EnsureOutcome::Exists);
    }

    if !dry_run && !worktree.path.exists() {
        let _ = prune_worktrees(&bundle.repo_root, false)?;
    }

    if worktree.path.exists() {
        bail!(
            "Path exists but is not a registered git worktree: {}",
            worktree.path.display()
        );
    }

    let branch_ref = format!("refs/heads/{}", worktree.branch);
    let branch_exists = Command::new("git")
        .arg("-C")
        .arg(&bundle.repo_root)
        .arg("show-ref")
        .arg("--verify")
        .arg("--quiet")
        .arg(branch_ref)
        .status()
        .with_context(|| format!("Failed to check branch for {}", worktree.branch))?
        .success();

    let mut args = vec!["worktree".to_string(), "add".to_string()];
    if branch_exists {
        args.push(worktree.path.display().to_string());
        args.push(worktree.branch.clone());
    } else {
        args.push("-b".to_string());
        args.push(worktree.branch.clone());
        args.push(worktree.path.display().to_string());
        args.push(worktree.from.clone());
    }

    if dry_run {
        return Ok(EnsureOutcome::DryRun(format!(
            "git -C {} {}",
            bundle.repo_root.display(),
            args.join(" ")
        )));
    }

    if let Some(parent) = worktree.path.parent() {
        std::fs::create_dir_all(parent).with_context(|| {
            format!(
                "Failed to create worktree parent directory {}",
                parent.display()
            )
        })?;
    }

    let refs: Vec<&str> = args.iter().map(String::as_str).collect();
    run_git(&bundle.repo_root, &refs)?;
    Ok(EnsureOutcome::Created)
}

pub fn run_git(repo_root: &Path, args: &[&str]) -> Result<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(args)
        .output()
        .with_context(|| {
            format!(
                "Failed to run git -C {} {}",
                repo_root.display(),
                args.join(" ")
            )
        })?;

    if !output.status.success() {
        bail!(
            "{}",
            String::from_utf8_lossy(&output.stderr).trim().to_string()
        );
    }

    String::from_utf8(output.stdout).map_err(|error| anyhow!(error))
}

pub fn remove_worktree(
    bundle: &ConfigBundle,
    worktree: &WorktreeConfig,
    delete_branch: bool,
    force: bool,
    dry_run: bool,
) -> Result<RemoveOutcome> {
    let git_map = list_git_worktrees(&bundle.repo_root)?;
    if !git_map.contains_key(&worktree.path) {
        return Ok(RemoveOutcome::Missing);
    }

    let mut commands = Vec::new();

    let mut remove_args = vec![
        "git".to_string(),
        "-C".to_string(),
        bundle.repo_root.display().to_string(),
        "worktree".to_string(),
        "remove".to_string(),
    ];
    if force {
        remove_args.push("--force".to_string());
    }
    remove_args.push(worktree.path.display().to_string());
    commands.push(remove_args.join(" "));

    if delete_branch {
        commands.push(format!(
            "git -C {} branch {} {}",
            bundle.repo_root.display(),
            if force { "-D" } else { "-d" },
            worktree.branch
        ));
    }

    if dry_run {
        return Ok(RemoveOutcome::DryRun(commands));
    }

    let mut worktree_remove = vec!["worktree", "remove"];
    if force {
        worktree_remove.push("--force");
    }
    let worktree_path = worktree.path.display().to_string();
    worktree_remove.push(worktree_path.as_str());
    run_git(&bundle.repo_root, &worktree_remove)?;

    if delete_branch {
        let delete_mode = if force { "-D" } else { "-d" };
        run_git(
            &bundle.repo_root,
            &["branch", delete_mode, &worktree.branch],
        )?;
    }

    Ok(RemoveOutcome::Removed)
}

pub fn move_worktree_path(repo_root: &Path, old_path: &Path, new_path: &Path) -> Result<()> {
    if let Some(parent) = new_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }

    let old_path_owned = old_path.display().to_string();
    let new_path_owned = new_path.display().to_string();
    run_git(
        &repo_root,
        &["worktree", "move", &old_path_owned, &new_path_owned],
    )?;
    Ok(())
}

pub fn rename_branch(repo_root: &Path, old_branch: &str, new_branch: &str) -> Result<()> {
    run_git(repo_root, &["branch", "-m", old_branch, new_branch])?;
    Ok(())
}

pub fn prune_worktrees(repo_root: &Path, dry_run: bool) -> Result<String> {
    let mut args = vec!["worktree", "prune"];
    if dry_run {
        args.push("--dry-run");
    }
    args.push("--verbose");

    let output = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .args(&args)
        .output()
        .with_context(|| {
            format!(
                "Failed to run git -C {} {}",
                repo_root.display(),
                args.join(" ")
            )
        })?;

    if !output.status.success() {
        bail!(
            "{}",
            String::from_utf8_lossy(&output.stderr).trim().to_string()
        );
    }

    let stdout = String::from_utf8(output.stdout).map_err(|error| anyhow!(error))?;
    let stderr = String::from_utf8(output.stderr).map_err(|error| anyhow!(error))?;
    let combined = format!("{stdout}{stderr}");

    if combined.trim().is_empty() {
        Ok("No stale worktree registrations found.".to_string())
    } else {
        Ok(combined.trim_end().to_string())
    }
}

pub fn branch_status(worktree_path: &Path) -> Result<Option<BranchStatus>> {
    let upstream_output = Command::new("git")
        .arg("-C")
        .arg(worktree_path)
        .arg("rev-parse")
        .arg("--abbrev-ref")
        .arg("--symbolic-full-name")
        .arg("@{upstream}")
        .output()
        .with_context(|| format!("Failed to inspect upstream for {}", worktree_path.display()))?;

    if !upstream_output.status.success() {
        return Ok(None);
    }

    let upstream = String::from_utf8(upstream_output.stdout)?
        .trim()
        .to_string();
    if upstream.is_empty() {
        return Ok(None);
    }

    let counts_output = Command::new("git")
        .arg("-C")
        .arg(worktree_path)
        .arg("rev-list")
        .arg("--left-right")
        .arg("--count")
        .arg("@{upstream}...HEAD")
        .output()
        .with_context(|| {
            format!(
                "Failed to compute ahead/behind for {}",
                worktree_path.display()
            )
        })?;

    if !counts_output.status.success() {
        return Ok(None);
    }

    let counts = String::from_utf8(counts_output.stdout)?;
    let parts = counts.split_whitespace().collect::<Vec<_>>();
    if parts.len() != 2 {
        return Ok(None);
    }

    let behind = parts[0].parse::<usize>().unwrap_or(0);
    let ahead = parts[1].parse::<usize>().unwrap_or(0);

    Ok(Some(BranchStatus { ahead, behind }))
}

pub fn is_branch_merged(repo_root: &Path, branch: &str, trunk: &str) -> Result<bool> {
    let status = Command::new("git")
        .arg("-C")
        .arg(repo_root)
        .arg("merge-base")
        .arg("--is-ancestor")
        .arg(branch)
        .arg(trunk)
        .status()
        .with_context(|| format!("Failed to check if branch {branch} is merged into {trunk}"))?;
    Ok(status.success())
}
