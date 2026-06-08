# WTK Hooks And Trust Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Add a repo-scoped lifecycle hook system with trust-gated committed executable config so `wtk` can safely automate `up`, `setup`, `run`, `task`, and proxied shell execution.

**Architecture:** Keep `wtk` proxy-first. Extend `.wtk/config.toml` and `.wtk/config.local.toml` with structured lifecycle hooks, treat committed hooks as untrusted by default, and run only local override hooks until the repo is explicitly trusted. Hook execution should share the same templating, shell, env, and worktree targeting model as existing command execution.

**Tech Stack:** Rust, clap, serde, toml, anyhow, existing shell execution helpers, integration tests in `tests/cli.rs`

---

### Task 1: Define Config, Trust, And CLI Surface

**Files:**
- Modify: `src/app.rs`
- Modify: `src/config.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn untrusted_repo_skips_committed_hooks_but_runs_local_hooks() {
    // init repo + wtk config
    // committed config defines post_up hook writing committed.txt
    // local config defines post_up hook writing local.txt
    // run `wtk alpha up --setup`
    // assert local.txt exists and committed.txt does not
}

#[test]
fn trust_command_allows_committed_hooks_to_run() {
    // same repo setup as above
    // run `wtk trust --yes`
    // run `wtk alpha up --setup`
    // assert committed.txt exists
}

#[test]
fn doctor_reports_hook_trust_state() {
    // repo with committed hooks
    // run `wtk doctor --repo <repo>`
    // assert output mentions untrusted committed hooks
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli untrusted_repo_skips_committed_hooks_but_runs_local_hooks trust_command_allows_committed_hooks_to_run doctor_reports_hook_trust_state`
Expected: FAIL because `trust` command and hook trust state do not exist yet

- [ ] **Step 3: Write minimal implementation**

```rust
enum ManagementCommand {
    Trust(TrustArgs),
    // ...
}

pub struct ConfigBundle {
    pub hook_policy: HookPolicy,
    pub trusted: bool,
    // ...
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli trust_command_allows_committed_hooks_to_run -- --exact`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/config.rs tests/cli.rs docs/superpowers/plans/2026-06-08-wtk-hooks-and-trust.md
git commit -m "feat: add trusted project hook model"
```

### Task 2: Execute Lifecycle Hooks Around Existing Proxy Actions

**Files:**
- Modify: `src/app.rs`
- Modify: `src/runner.rs`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn post_up_hook_runs_after_worktree_creation() {
    // committed trusted or local hook writes a marker in the worktree
    // run `wtk alpha up`
    // assert marker exists
}

#[test]
fn shell_proxy_runs_pre_and_post_exec_hooks() {
    // pre_exec writes before.txt, proxied shell writes command.txt, post_exec writes after.txt
    // run `wtk alpha echo hello`
    // assert all three markers exist
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli post_up_hook_runs_after_worktree_creation shell_proxy_runs_pre_and_post_exec_hooks`
Expected: FAIL because hook execution is not wired into action flow

- [ ] **Step 3: Write minimal implementation**

```rust
fn run_proxy(request: ProxyRequest) -> Result<()> {
    // ensure worktree(s)
    // run action-specific pre hooks
    // run primary action
    // run action-specific post hooks
}
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli post_up_hook_runs_after_worktree_creation shell_proxy_runs_pre_and_post_exec_hooks`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/runner.rs tests/cli.rs
git commit -m "feat: execute lifecycle hooks around proxy actions"
```

### Task 3: Validate Hook Output, Dry Runs, And Docs

**Files:**
- Modify: `src/app.rs`
- Modify: `src/config.rs`
- Modify: `README.md`
- Test: `tests/cli.rs`

- [ ] **Step 1: Write the failing tests**

```rust
#[test]
fn dry_run_prints_hooks_without_executing_them() {
    // hook writes marker file
    // run `wtk alpha run --dry-run`
    // assert output shows hook command and marker file does not exist
}

#[test]
fn invalid_hook_name_is_rejected() {
    // write config with unknown hook key
    // run `wtk doctor --repo <repo>`
    // expect parse/validation error
}
```

- [ ] **Step 2: Run test to verify it fails**

Run: `cargo test --test cli dry_run_prints_hooks_without_executing_them invalid_hook_name_is_rejected`
Expected: FAIL because hook dry-run output and validation do not exist yet

- [ ] **Step 3: Write minimal implementation**

```rust
println!("[{}] hook {} -> {}", worktree.name, hook_name, command_text);
```

- [ ] **Step 4: Run test to verify it passes**

Run: `cargo test --test cli dry_run_prints_hooks_without_executing_them invalid_hook_name_is_rejected`
Expected: PASS

- [ ] **Step 5: Commit**

```bash
git add src/app.rs src/config.rs README.md tests/cli.rs
git commit -m "docs: document hooks and dry-run behavior"
```

### Task 4: Full Verification

**Files:**
- Modify: `docs/superpowers/plans/2026-06-08-wtk-hooks-and-trust.md`

- [ ] **Step 1: Run focused tests**

Run: `cargo test --test cli`
Expected: PASS

- [ ] **Step 2: Run full suite**

Run: `cargo test`
Expected: PASS

- [ ] **Step 3: Review docs against behavior**

Run: `sed -n '1,260p' README.md`
Expected: README documents `wtk trust`, hook names, trust behavior, and dry-run semantics

- [ ] **Step 4: Mark completed steps in this plan**

```markdown
- [x] Step completed
```

- [ ] **Step 5: Commit**

```bash
git add README.md docs/superpowers/plans/2026-06-08-wtk-hooks-and-trust.md
git commit -m "test: verify hook lifecycle behavior"
```
