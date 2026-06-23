# Worktree Kit (wtk)

`wtk` (Worktree Kit) is a lightweight, local-first, open-source alternative to [Superset](https://superset.sh). It is a repo-scoped git worktree proxy and manager that enables parallel environment isolation for developers and AI coding agents. From inside a configured git repo, you target a worktree by name and run commands inside that matching worktree.

## Typical Workflow

Here is the standard lifecycle of using `wtk` in a repository:

### 1. Initialize
Initialize `wtk` in your repository to create a default configuration:
```bash
wtk init
```

### 2. Add Worktrees
Add the worktrees you want to manage. They can track specific branches or copy structures from existing worktrees:
```bash
# Add a worktree named 'alpha' tracking its default branch
wtk add alpha

# Add a worktree 'delta' copying untracked files/configs from 'alpha' and bringing it up
wtk add delta --copy-from alpha --up
```

### 3. Build & Setup (Bring Up)
Prepare a worktree's environment (e.g. running install scripts, copying configuration/environment files):
```bash
# Set up a worktree (e.g., run setup scripts like pnpm install)
wtk alpha up --setup

# Copy files defined in the config (like .env files) and run setup
wtk alpha up --copy --setup
```

### 4. Run Proxied Commands & Launch Tools
Run any command or launch configured developer tools inside the context of a target worktree. `wtk` handles routing the commands and setting up the environment:
```bash
# Run a quick check
wtk alpha git status

# Start a development server or long-running task
wtk alpha pnpm dev

# Open the worktree directory in your configured editor (e.g. cursor, code, zed)
wtk alpha editor

# Launch your configured AI agent tool (e.g. claude, aider) inside the worktree
wtk alpha ai

# Run complex shell expressions with pipes and redirection
wtk alpha shell "pnpm test | tee test.log"
```

### 5. Inspect, Reconcile & Clean Up
Check the status of your worktrees, sync drift, or automatically clean up merged branches:
```bash
# List all managed worktrees and their state
wtk list

# Check for unmanaged local worktrees or missing references
wtk reconcile

# Clean up local worktrees whose branches are already merged into trunk (main/master)
wtk clean --merged

# Run the interactive Terminal UI (TUI) to visualize and manage worktrees
wtk ui
```

---
## Installation

You can install `wtk` directly from GitHub using Cargo:

```bash
cargo install --git https://github.com/kaustubhkagrawal/wtk.git
```

## Shell Completions

Generate tab-completion scripts for your shell:

```bash
# Bash (add to ~/.bashrc)
eval "$(wtk completion bash)"

# Zsh (add to ~/.zshrc)
eval "$(wtk completion zsh)"

# Fish (add to ~/.config/fish/config.fish)
wtk completion fish | source
```

A `wtk-cd` helper function is also available for quick directory switching into worktrees:

```bash
# Bash/Zsh
eval "$(wtk shell-init bash)"   # or zsh

# Fish
wtk shell-init fish | source
```

Then use `wtk-cd alpha` to cd into a worktree directory, or just `wtk-cd` with no argument to launch an interactive picker (uses [fzf](https://github.com/junegunn/fzf) when available, otherwise a numbered menu).

**fzf keybindings:**
- `ctrl-e` — open the selected worktree in your editor
- `ctrl-a` — launch your AI tool in the selected worktree
- `ctrl-y` — copy the worktree path to clipboard

The non-interactive fallback `cd "$(wtk path alpha)"` still works everywhere.


## Config

`wtk` stores config in the repo:

- `.wtk/config.toml`
- optional local override: `.wtk/config.local.toml`

Generate a starter config:

```bash
wtk init
wtk add gamma
wtk add local-dev --local
wtk add epsilon --branch feature/epsilon --from develop --path custom/epsilon
wtk rename alpha gamma
wtk drop gamma --rm --delete-branch
```

Example:

```toml
worktrees_dir = "../worktrees/<repo-name>"
trunk = "main"
branch_prefix = "wtk"
editor = "cursor"
ai = "claude"
setup = ["pnpm install"]
run = ["pnpm dev -- --port {{ports.web}}"]

[ports]
base = 3000
stride = 20
primary = "web"
map = { web = 0, api = 1 }

[env]
NODE_ENV = "development"

[port_labels]
web = "Frontend Dev Server"
api = "API Server"

[copy]
include = [".env", "config/*.json"]
exclude = [".env.local"]

[hooks]
post_up = ["pnpm install"]
pre_run = ["echo starting {{worktree.name}}"]
post_run = ["echo finished {{worktree.name}}"]

[mcp_servers.superset]
transport = "http"
url = "https://api.superset.sh/api/v2/agent/mcp"

[commands]
test = ["pnpm test"]
lint = ["pnpm lint"]

[[worktrees]]
name = "alpha"

[[worktrees]]
name = "beta"
```

## Repo-Scoped Proxy

Proxy execution only works when run from inside a git repo that has `.wtk/config.toml`.

Default generated config uses repo-namespaced sibling worktrees paths to avoid collisions between nearby repos:

```toml
worktrees_dir = "../worktrees/<repo-name>"
```

Examples:

```bash
cd /path/to/repo
wtk add gamma
wtk add delta --copy-from alpha --up
wtk add local-dev --local
wtk add epsilon --branch feature/epsilon --from develop --path custom/epsilon
wtk rename alpha gamma
wtk drop gamma --rm --delete-branch
wtk alpha codex
wtk alpha,beta pnpm test
wtk alpha shell "pnpm test | tee test.log"
wtk all run
wtk list --porcelain
```

Execution modes:

- `wtk <selector> <command...>` proxies argv-style commands and preserves argument boundaries.
- `wtk <selector> shell "<command>"` proxies one shell command string, so redirection, pipes, `&&`, and other shell operators work as expected.
- Outside the repo, use `wtk exec <selector> --repo /path/to/repo -- <command...>` or `wtk exec <selector> --repo /path/to/repo --shell "<command>"`.
- `wtk path <selector> --repo /path/to/repo` prints configured worktree paths for shell functions like `cd "$(wtk path alpha --repo /path/to/repo)"`.

Selectors:

- `alpha`
- `alpha,beta`
- `all`
- `*`

## Management

These commands can run with `--repo <path>` if you are outside the repo:

```bash
wtk add gamma --repo /path/to/repo
wtk add delta --repo /path/to/repo --copy-from alpha --up
wtk add local-dev --repo /path/to/repo --local
wtk add epsilon --repo /path/to/repo --branch feature/epsilon --from develop --path custom/epsilon
wtk exec alpha --repo /path/to/repo -- git status
wtk exec alpha --repo /path/to/repo --shell "pnpm dev > dev.log 2>&1"
wtk path alpha --repo /path/to/repo
wtk prune --repo /path/to/repo
wtk reconcile --repo /path/to/repo
wtk rename alpha gamma --repo /path/to/repo
wtk drop gamma --repo /path/to/repo --rm --delete-branch
wtk list --repo /path/to/repo
wtk list --repo /path/to/repo --porcelain
wtk ui --repo /path/to/repo
wtk doctor --repo /path/to/repo
wtk trust --repo /path/to/repo --yes
wtk untrust --repo /path/to/repo
wtk init --repo /path/to/repo
wtk mcp print codex --repo /path/to/repo
```

## Superset Concepts

The most relevant Superset ideas for `wtk` are:

- Workspace isolation:
  one branch, one worktree, one execution context. `wtk` keeps that and now surfaces ahead/behind branch status in `wtk list` and `wtk ui`.
- Port labeling:
  Superset discovers live ports and lets teams attach labels. `wtk` still prefers deterministic per-worktree ports for local development, but now supports shared labels through `[port_labels]`.
- MCP as an agent surface:
  Superset's biggest architectural idea is that workspace/project operations should be available programmatically to AI clients. `wtk` does not expose a full MCP server yet, but it now stores project MCP definitions in `[mcp_servers.*]` and renders client-specific config snippets with `wtk mcp print ...`.

## MCP

Define MCP servers once in `.wtk/config.toml`:

```toml
[mcp_servers.superset]
transport = "http"
url = "https://api.superset.sh/api/v2/agent/mcp"
```

Render client-specific config:

```bash
wtk mcp print codex
wtk mcp print claude
wtk mcp print cursor
```

This keeps MCP integrations project-local even when the client config format differs.

## Hooks

`wtk` supports lifecycle hooks in committed project config and local overrides.

Global hooks:

```toml
[hooks]
pre_up = ["echo preparing {{worktree.name}} in {{repo.root}}"]
post_up = ["./scripts/bootstrap-worktree.sh {{worktree.path}}"]
pre_copy = ["echo copy start"]
post_copy = ["echo copy done"]
pre_setup = ["echo setup start"]
post_setup = ["echo setup done"]
pre_run = ["echo run start"]
post_run = ["echo run done"]
pre_task = ["echo task start"]
post_task = ["echo task done"]
pre_exec = ["echo exec start"]
post_exec = ["echo exec done"]
pre_rm = ["echo remove start"]
post_rm = ["echo remove done"]
```

Per-worktree hooks:

```toml
[[worktrees]]
name = "alpha"

[worktrees.hooks]
pre_exec = ["echo alpha-only hook"]
```

Execution model:

- `pre_up` runs from the repo root before `wtk` ensures the worktree exists.
- `post_up` runs from the worktree after `wtk` creates or reuses it.
- `pre_copy` / `post_copy` run around project file sync.
- `pre_rm` runs before worktree removal and `post_rm` runs from the repo root after removal completes.
- Other hooks run from the worktree directory around `setup`, `run`, `task`, and proxied shell execution.
- Hook commands use the same template tokens as `setup` and `run`, including `{{repo.root}}`, `{{worktree.path}}`, and `{{ports.<name>}}`.
- `--dry-run` prints hook commands and skips execution.

## Trust

Committed hooks in `.wtk/config.toml` are visible to `wtk`, but they do not execute until the repo is explicitly trusted:

```bash
wtk trust --yes
wtk trust --repo /path/to/repo --yes
```

Trust is stored in `.wtk/trust.toml` and is tied to the current committed hook definitions. If committed hooks change, `wtk doctor` reports `hook_trust = untrusted` and hooks stay disabled until you trust them again.

Local hooks in `.wtk/config.local.toml` are always trusted and execute immediately. That keeps personal automation fast without automatically running newly-pulled project hook commands.

To revoke trust later:

```bash
wtk untrust
wtk untrust --repo /path/to/repo
```

## Exec

`wtk exec` runs proxied commands from outside the repo root:

```bash
wtk exec alpha --repo /path/to/repo -- git status
wtk exec alpha,beta --repo /path/to/repo -- pnpm test
wtk exec alpha --repo /path/to/repo --shell "pnpm dev > dev.log 2>&1"
```

Behavior:

- `wtk exec <selector> --repo <path> -- <command...>` uses the same argv-style proxying as `wtk <selector> <command...>`.
- `wtk exec <selector> --repo <path> --shell "<command>"` runs one real shell command string in the selected worktree.
- `pre_exec` and `post_exec` hooks run around both forms, and `--dry-run` prints the rendered command without executing it.

## Path

`wtk path` prints configured worktree paths without requiring you to parse `list` output:

```bash
wtk path alpha --repo /path/to/repo
wtk path alpha,beta --repo /path/to/repo
cd "$(wtk path alpha --repo /path/to/repo)"
```

Behavior:

- `wtk path <selector> --repo <path>` prints one configured path per selected worktree in selector order.
- This is intended as the shell-navigation primitive that pairs with the proxy model, without pretending the CLI can mutate the parent shell's current directory.
- If a repo has zero configured worktrees, selector-based commands like `path`, `exec`, and proxied worktree actions fail with `No worktrees are configured.`.

## Prune

`wtk prune` cleans stale git worktree registrations after manual deletions or interrupted cleanup:

```bash
wtk prune --repo /path/to/repo
wtk prune --repo /path/to/repo --dry-run
```

Behavior:

- `wtk prune --repo <path>` runs `git worktree prune --verbose` and prints what was removed.
- `wtk prune --repo <path> --dry-run` previews stale registrations without changing git state.
- `wtk <selector> up` also self-heals this case now by pruning stale registrations before recreating a missing worktree path.

## Reconcile

`wtk reconcile` compares configured worktrees against git's registered worktrees and reports drift:

```bash
wtk reconcile --repo /path/to/repo
wtk reconcile --repo /path/to/repo --porcelain
wtk reconcile --repo /path/to/repo --drop-missing
wtk reconcile --repo /path/to/repo --adopt-unmanaged
wtk reconcile --repo /path/to/repo --adopt-unmanaged --local
wtk reconcile --repo /path/to/repo --drop-missing --dry-run
```

Behavior:

- `wtk reconcile --repo <path>` reports configured worktrees that are missing from git and git worktrees that are not configured in `wtk`.
- `wtk reconcile --repo <path> --porcelain` emits a stable machine-readable block format.
- `wtk reconcile --repo <path> --drop-missing` removes missing configured entries from config.
- `wtk reconcile --repo <path> --adopt-unmanaged` imports unmanaged git worktrees into config by inferring a name from the path and preserving the live branch.
- `wtk reconcile --repo <path> --adopt-unmanaged --local` writes adopted entries to `.wtk/config.local.toml` instead of the committed project config.
- `wtk reconcile --repo <path> --drop-missing --dry-run` previews those removals without editing config.
- `wtk reconcile --repo <path> --adopt-unmanaged --dry-run` previews adoption without editing config.
- `wtk doctor` now surfaces the same drift counts through `configured_missing` and `git_unmanaged`.

## Project Copy

`wtk` can copy selected project files from the main repo into one or more worktrees.

Project defaults:

```toml
[copy]
include = [".env", "config/*.json", "settings/*.yaml"]
exclude = [".env.local"]
```

Usage:

```bash
wtk alpha copy
wtk alpha,beta copy
wtk alpha copy --dry-run
wtk alpha copy -- .env config/*.json
wtk alpha up --copy --setup
```

Behavior:

- `wtk <selector> copy` uses `[copy].include` from `.wtk/config.toml`.
- `wtk <selector> copy -- <pattern...>` uses the explicit patterns instead of configured defaults.
- `[copy].exclude` is still applied when explicit patterns are used.
- Relative paths are preserved inside the target worktree.
- `--dry-run` prints `source -> target` without writing files.
- `up --copy --setup` copies project files after the worktree exists and before setup commands run.

## Removal

`wtk` can remove configured worktrees through the same selector-first proxy model:

```bash
wtk alpha rm
wtk alpha,beta rm --dry-run
wtk alpha rm --delete-branch
wtk all rm --force
```

Behavior:

- `wtk <selector> rm` removes the selected git worktree paths.
- `--dry-run` prints the underlying git commands and leaves worktrees intact.
- `--delete-branch` also deletes the local branch configured for each worktree after removal.
- `--force` passes through to `git worktree remove --force` and uses `git branch -D` when branch deletion is requested.

## Add

`wtk add` appends new `[[worktrees]]` entries to the repo config or local override:

```bash
wtk add gamma
wtk add delta --copy-from alpha
wtk add local-dev --local
wtk add epsilon --copy-from alpha --up
wtk add zeta --branch feature/zeta --from develop --path custom/zeta
wtk add eta --repo /path/to/repo
```

Behavior:

- `wtk add <name>` creates a new configured worktree entry using default branch and path derivation.
- `--copy-from <name>` clones worktree-local env/setup/run/commands/hooks from an existing entry.
- `--local` writes the new worktree entry to `.wtk/config.local.toml` instead of the committed project config.
- `--branch`, `--from`, and `--path` set explicit config fields instead of relying on defaults.
- Name-derived fields are reset for the new entry, so copied entries still default to the new branch and path.
- `--up` writes config first, then immediately creates the new worktree using the normal `up` flow.
- `--dry-run` previews the config update without writing either config file.

## Rename

`wtk rename` updates an existing configured worktree name in repo config:

```bash
wtk rename alpha gamma --repo /path/to/repo
```

Behavior:

- `wtk rename <old> <new> --repo <path>` renames the configured worktree entry.
- If the old entry used default-derived branch and path values, rename also carries those defaults forward to the new name.
- If the worktree currently exists on disk, `wtk rename` moves the live git worktree path and renames the default branch to match the new effective config.

## Drop

`wtk drop` removes configured worktree entries from repo config:

```bash
wtk drop gamma --repo /path/to/repo
wtk drop gamma --repo /path/to/repo --rm --delete-branch
```

Behavior:

- `wtk drop <name> --repo <path>` removes the config entry only when the worktree is already absent.
- If the worktree still exists, `wtk drop` refuses and tells you to re-run with `--rm`.
- `--rm` removes the live worktree first using the normal remove flow, then deletes the config entry.
- `--delete-branch` and `--force` are forwarded to that live removal step when `--rm` is used.

## TUI

`wtk ui` currently provides a first screen:

- worktree list
- present/missing status
- ahead/behind branch preview
- labeled port preview
- keyboard navigation
- create selected worktree from UI
- copy configured project files into selected worktree from UI
- remove selected worktree from UI
- run selected worktree setup from UI
- run selected worktree commands from UI
- prune stale git worktree registrations from UI
- inspect config-vs-git drift from UI
- adopt unmanaged git worktrees from UI
- drop missing configured worktrees from UI

Keys:

- `q` quit
- `j` / `k` move
- `r` refresh
- `u` create selected worktree
- `c` copy project files into selected worktree
- `d` remove selected worktree
- `s` create if needed and run selected setup commands
- `x` create if needed and run selected run commands
- `p` prune stale git worktree registrations
- `g` print reconcile/drift report
- `a` adopt unmanaged git worktrees into config
- `m` drop missing configured worktrees from config

## Porcelain

`wtk list --porcelain` emits a stable line-oriented format for scripts:

```text
worktree alpha
status present
branch wtk/alpha
path /abs/path/to/worktree
from main
port 3000
port.web 3000
port.api 3001
ahead 0
behind 0
```

Each worktree block is separated by a blank line.

If a repo has zero configured worktrees, `wtk list` prints `No configured worktrees.` and `wtk list --porcelain` prints `status empty`.

## Build

```bash
cargo build
cargo test
```
