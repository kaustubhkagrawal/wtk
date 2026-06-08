# WTK Rename Command Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a `wtk rename` management command that renames configured worktree entries and carries default branch/path behavior forward without manual config edits.

**Architecture:** Edit the repo config in place by reusing serialized raw config structures, detect whether the source worktree used default-derived branch/path fields, and when the worktree currently exists, move the git worktree path and rename the branch only when those fields are default-derived. Keep the command repo-scoped and scriptable with integration tests.

**Tech Stack:** Rust, clap, serde, toml, anyhow, existing git helpers, CLI integration tests in `tests/cli.rs`

---

### Task 1: Define `wtk rename` CLI Surface And Tests

**Files:**
- Modify: `src/app.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn rename_updates_configured_worktree_name_in_list_output() {
    // add or use alpha
    // run `wtk rename alpha gamma --repo <repo>`
    // run `wtk list --repo <repo>`
    // assert gamma appears and alpha no longer appears
}

#[test]
fn rename_rejects_existing_target_name() {
    // run `wtk rename alpha beta --repo <repo>` on sample config
    // assert command fails with duplicate-target error
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- rename_updates_configured_worktree_name_in_list_output rename_rejects_existing_target_name`
Expected: FAIL because `wtk rename` does not exist

- [ ] **Step 3: Write minimal implementation**

```rust
enum ManagementCommand {
    Rename(RenameArgs),
    // ...
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- rename_updates_configured_worktree_name_in_list_output`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs tests/cli.rs docs/superpowers/plans/2026-06-08-wtk-rename-command.md
git commit -m "feat: add worktree rename command"
```

### Task 2: Implement Config And Git Rename Semantics

**Files:**
- Modify: `src/config.rs`
- Modify: `src/git.rs`
- Modify: `src/app.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn rename_moves_existing_worktree_path_and_default_branch() {
    // create alpha worktree
    // run `wtk rename alpha gamma --repo <repo>`
    // assert path moved to worktrees/.../gamma
    // assert `wtk list --porcelain` reports branch wtk/gamma
    // assert old branch ref no longer exists
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- rename_moves_existing_worktree_path_and_default_branch`
Expected: FAIL because config and git rename behavior do not exist

- [ ] **Step 3: Write minimal implementation**

```rust
pub fn rename_worktree_in_config(repo_root: &Path, old: &str, new: &str) -> Result<...>
pub fn move_worktree(repo_root: &Path, old_path: &Path, new_path: &Path) -> Result<...>
pub fn rename_branch(repo_root: &Path, old_branch: &str, new_branch: &str) -> Result<...>
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- rename_moves_existing_worktree_path_and_default_branch`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/config.rs src/git.rs src/app.rs tests/cli.rs
git commit -m "feat: rename worktrees and default branches"
```

### Task 3: Full Verification

**Files:**
- Modify: `README.md`
- Modify: `docs/superpowers/plans/2026-06-08-wtk-rename-command.md`

- [ ] **Step 1: Run focused integration tests**

Run: `cargo test --test cli`
Expected: PASS

- [ ] **Step 2: Run full suite**

Run: `cargo test`
Expected: PASS

- [ ] **Step 3: Review docs against behavior**

Run: `sed -n '1,220p' README.md`
Expected: README documents `wtk rename <old> <new> --repo <path>`

- [ ] **Step 4: Mark completed steps in this plan**

```markdown
- [x] Step completed
```

- [ ] **Step 5: Commit**

```bash
git add README.md docs/superpowers/plans/2026-06-08-wtk-rename-command.md
git commit -m "docs: describe worktree rename flow"
```
