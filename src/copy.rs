use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use globset::{Glob, GlobSet, GlobSetBuilder};
use walkdir::WalkDir;

use crate::config::{ConfigBundle, WorktreeConfig};

pub fn copy_project_files(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    explicit_patterns: &[String],
    dry_run: bool,
) -> Result<()> {
    let include_patterns = if explicit_patterns.is_empty() {
        bundle.copy.include.clone()
    } else {
        explicit_patterns.to_vec()
    };

    if include_patterns.is_empty() {
        bail!("No copy patterns were provided and [copy].include is empty.");
    }

    let include = compile_globset(&include_patterns, "copy include")?;
    let exclude = compile_globset(&bundle.copy.exclude, "copy exclude")?;
    let matches = collect_matches(&bundle.repo_root, &include, &exclude)?;

    if matches.is_empty() {
        println!("No project files matched the requested copy patterns.");
        return Ok(());
    }

    for worktree in worktrees {
        for relative in &matches {
            let source = bundle.repo_root.join(relative);
            let target = worktree.path.join(relative);

            if dry_run {
                println!(
                    "[{}] copy {} -> {}",
                    worktree.name,
                    relative.display(),
                    target.display()
                );
                continue;
            }

            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent)
                    .with_context(|| format!("Failed to create {}", parent.display()))?;
            }

            fs::copy(&source, &target).with_context(|| {
                format!(
                    "Failed to copy {} -> {}",
                    source.display(),
                    target.display()
                )
            })?;

            println!(
                "[{}] copied {} -> {}",
                worktree.name,
                relative.display(),
                target.display()
            );
        }
    }

    Ok(())
}

fn compile_globset(patterns: &[String], label: &str) -> Result<GlobSet> {
    let mut builder = GlobSetBuilder::new();

    for pattern in patterns {
        builder.add(
            Glob::new(pattern).with_context(|| format!("Invalid {label} pattern '{pattern}'."))?,
        );
    }

    builder
        .build()
        .with_context(|| format!("Failed to compile {label} globset."))
}

fn collect_matches(repo_root: &Path, include: &GlobSet, exclude: &GlobSet) -> Result<Vec<PathBuf>> {
    let mut matches = Vec::new();

    for entry in WalkDir::new(repo_root)
        .into_iter()
        .filter_entry(|entry| entry.file_name() != ".git")
    {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }

        let relative = entry
            .path()
            .strip_prefix(repo_root)
            .with_context(|| format!("Failed to relativize {}", entry.path().display()))?;
        let relative_string = normalize_relative_path(relative);

        if !include.is_match(&relative_string) || exclude.is_match(&relative_string) {
            continue;
        }

        matches.push(PathBuf::from(relative));
    }

    matches.sort();
    Ok(matches)
}

fn normalize_relative_path(path: &Path) -> String {
    path.components()
        .map(|component| component.as_os_str().to_string_lossy())
        .collect::<Vec<_>>()
        .join("/")
}
