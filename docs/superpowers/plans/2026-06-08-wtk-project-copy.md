# WTK Project Copy Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add repo-configured project file copy support so `wtk` can propagate selected files from the main repo into worktrees through explicit commands and setup flows.

**Architecture:** Extend `.wtk/config.toml` with a structured `[copy]` section, implement a file-copy engine rooted at `repo_root`, and expose it through a proxy verb that targets one or more named worktrees. Copy behavior should use explicit include/exclude rules, keep paths relative to the repo root, and support dry-run output for verification.

**Tech Stack:** Rust, clap-compatible custom parsing, serde, toml, globset, walkdir, anyhow, CLI integration tests in `tests/cli.rs`

---

### Task 1: Define Copy Config And Proxy Command Surface

**Files:**
- Modify: `src/config.rs`
- Modify: `src/app.rs`
- Modify: `README.md`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn configured_copy_patterns_sync_repo_files_into_worktree() {
    // config with [copy] include = ["**/.env", "config/*.json"]
    // create matching files in repo root
    // run `wtk alpha copy`
    // assert files exist in worktree with same relative paths
}

#[test]
fn explicit_copy_patterns_override_config_defaults() {
    // config include copies .env only
    // command passes `-- settings/*.yaml`
    // assert yaml copied and config default file not copied
}

#[test]
fn copy_dry_run_prints_target_paths_without_writing_files() {
    // run `wtk alpha copy --dry-run`
    // assert output lists relative source -> worktree target
    // assert target files do not exist
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- configured_copy_patterns_sync_repo_files_into_worktree explicit_copy_patterns_override_config_defaults copy_dry_run_prints_target_paths_without_writing_files`
Expected: FAIL because `copy` config and proxy command do not exist yet

- [ ] **Step 3: Write minimal implementation**

```rust
#[derive(Debug, Clone)]
pub struct CopyConfig {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

enum ProxyAction {
    Copy { patterns: Vec<String>, dry_run: bool },
    // ...
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- configured_copy_patterns_sync_repo_files_into_worktree`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/config.rs src/app.rs README.md tests/cli.rs docs/superpowers/plans/2026-06-08-wtk-project-copy.md
git commit -m "feat: add project copy config"
```

### Task 2: Implement Copy Engine And Relative Path Preservation

**Files:**
- Create: `src/copy.rs`
- Modify: `src/main.rs`
- Modify: `src/app.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn copy_preserves_nested_relative_paths() {
    // repo has config/dev/app.json
    // run `wtk alpha copy -- config/dev/*.json`
    // assert worktree has config/dev/app.json
}

#[test]
fn copy_skips_files_excluded_by_config() {
    // include **/.env*, exclude **/.env.local
    // run `wtk alpha copy`
    // assert .env copied and .env.local not copied
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- copy_preserves_nested_relative_paths copy_skips_files_excluded_by_config`
Expected: FAIL because the copy engine does not exist

- [ ] **Step 3: Write minimal implementation**

```rust
pub fn copy_project_files(
    bundle: &ConfigBundle,
    worktrees: &[WorktreeConfig],
    explicit_patterns: &[String],
    dry_run: bool,
) -> Result<()>
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- copy_preserves_nested_relative_paths copy_skips_files_excluded_by_config`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/copy.rs src/main.rs src/app.rs tests/cli.rs
git commit -m "feat: add worktree file copy engine"
```

### Task 3: Integrate Copy With Setup Workflow And Docs

**Files:**
- Modify: `src/app.rs`
- Modify: `README.md`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn up_with_copy_runs_copy_before_setup_commands() {
    // config defines copy include and setup reads copied file
    // run `wtk alpha up --copy --setup`
    // assert copied file exists before setup output marker
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- up_with_copy_runs_copy_before_setup_commands`
Expected: FAIL because `up --copy` does not exist yet

- [ ] **Step 3: Write minimal implementation**

```rust
ProxyAction::Up { setup: bool, copy: bool, dry_run: bool }
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- up_with_copy_runs_copy_before_setup_commands`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs README.md tests/cli.rs
git commit -m "feat: support copy during worktree setup"
```

### Task 4: Full Verification

**Files:**
- Modify: `docs/superpowers/plans/2026-06-08-wtk-project-copy.md`

- [ ] **Step 1: Run focused integration tests**

Run: `cargo test --test cli`
Expected: PASS

- [ ] **Step 2: Run full suite**

Run: `cargo test`
Expected: PASS

- [ ] **Step 3: Review docs against behavior**

Run: `sed -n '1,260p' README.md`
Expected: README documents `[copy]`, `wtk <selector> copy`, explicit patterns, and `up --copy`

- [ ] **Step 4: Mark completed steps in this plan**

```markdown
- [x] Step completed
```

- [ ] **Step 5: Commit**

```bash
git add README.md docs/superpowers/plans/2026-06-08-wtk-project-copy.md
git commit -m "test: verify worktree project copy flow"
```
