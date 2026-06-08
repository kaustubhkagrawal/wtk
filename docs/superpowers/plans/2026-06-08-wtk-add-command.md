# WTK Add Command Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a `wtk add` management command so users can create configured worktree entries from the CLI without manually editing `.wtk/config.toml`.

**Architecture:** Reuse the existing raw config structures for editing by deriving serialization support, append new `[[worktrees]]` entries into committed repo config, and optionally clone worktree-local overrides from an existing entry while resetting name-derived fields like branch and path unless explicitly provided. Support `--up` for immediate worktree creation after writing config.

**Tech Stack:** Rust, clap, serde, toml, anyhow, existing git/worktree helpers, CLI integration tests in `tests/cli.rs`

---

### Task 1: Define `wtk add` CLI Surface And Tests

**Files:**
- Modify: `src/app.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn add_creates_new_configured_worktree_entry() {
    // init repo + wtk
    // run `wtk add gamma --repo <repo>`
    // run `wtk list --repo <repo>`
    // assert gamma appears in list output
}

#[test]
fn add_copy_from_clones_worktree_specific_overrides() {
    // config alpha with custom commands/env/hooks
    // run `wtk add beta --copy-from alpha --repo <repo>`
    // run `wtk beta task test`
    // assert copied command executes
}

#[test]
fn add_up_creates_worktree_immediately() {
    // run `wtk add gamma --repo <repo> --up`
    // assert worktree path exists after command
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- add_creates_new_configured_worktree_entry add_copy_from_clones_worktree_specific_overrides add_up_creates_worktree_immediately`
Expected: FAIL because `wtk add` does not exist yet

- [ ] **Step 3: Write minimal implementation**

```rust
enum ManagementCommand {
    Add(AddArgs),
    // ...
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- add_creates_new_configured_worktree_entry`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs tests/cli.rs docs/superpowers/plans/2026-06-08-wtk-add-command.md
git commit -m "feat: add worktree config command"
```

### Task 2: Implement Config Serialization And Editing

**Files:**
- Modify: `src/config.rs`
- Modify: `src/app.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn add_rejects_duplicate_worktree_names() {
    // run `wtk add alpha --repo <repo>`
    // assert command fails with duplicate-name error
}

#[test]
fn add_copy_from_resets_default_branch_and_path_to_new_name() {
    // alpha has default branch/path
    // add beta --copy-from alpha
    // run `wtk list --repo <repo> --porcelain`
    // assert branch/path are for beta, not alpha
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli -- add_rejects_duplicate_worktree_names add_copy_from_resets_default_branch_and_path_to_new_name`
Expected: FAIL because config editing and validation do not exist

- [ ] **Step 3: Write minimal implementation**

```rust
#[derive(Serialize, Deserialize)]
struct RawConfig { /* ... */ }

fn write_raw_config(path: &Path, raw: &RawConfig) -> Result<()>
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli -- add_rejects_duplicate_worktree_names add_copy_from_resets_default_branch_and_path_to_new_name`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/config.rs src/app.rs tests/cli.rs
git commit -m "feat: write worktree entries to repo config"
```

### Task 3: Full Verification

**Files:**
- Modify: `README.md`
- Modify: `docs/superpowers/plans/2026-06-08-wtk-add-command.md`

- [ ] **Step 1: Run focused integration tests**

Run: `cargo test --test cli`
Expected: PASS

- [ ] **Step 2: Run full suite**

Run: `cargo test`
Expected: PASS

- [ ] **Step 3: Review docs against behavior**

Run: `sed -n '1,220p' README.md`
Expected: README documents `wtk add`, `--copy-from`, and `--up`

- [ ] **Step 4: Mark completed steps in this plan**

```markdown
- [x] Step completed
```

- [ ] **Step 5: Commit**

```bash
git add README.md docs/superpowers/plans/2026-06-08-wtk-add-command.md
git commit -m "docs: describe worktree add flow"
```
