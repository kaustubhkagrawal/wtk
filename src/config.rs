use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, anyhow, bail};
use serde::{Deserialize, Serialize};

pub const CONFIG_DIR_NAME: &str = ".wtk";
const CONFIG_FILE_NAME: &str = "config.toml";
const LOCAL_CONFIG_FILE_NAME: &str = "config.local.toml";
const TRUST_FILE_NAME: &str = "trust.toml";

pub fn sample_config(repo_root: &Path) -> String {
    format!(
        r#"
worktrees_dir = "{worktrees_dir}"
trunk = "main"
branch_prefix = "wtk"
setup = ["pnpm install"]
run = ["pnpm dev -- --port {{{{ports.web}}}}"]

[ports]
base = 3000
stride = 20
primary = "web"
map = {{ web = 0, api = 1 }}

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
pre_copy = ["echo copying project files"]
post_copy = ["echo copied project files"]
pre_run = ["echo starting {{worktree.name}}"]
post_run = ["echo finished {{worktree.name}}"]
pre_rm = ["echo removing {{worktree.name}}"]
post_rm = ["echo removed {{worktree.name}}"]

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
"#,
        worktrees_dir = default_worktrees_dir_config_value(repo_root)
    )
}

#[derive(Debug, Clone)]
pub struct ConfigBundle {
    pub repo_root: PathBuf,
    pub config_path: PathBuf,
    pub local_config_path: PathBuf,
    pub trust_path: PathBuf,
    pub worktrees_dir: PathBuf,
    pub shell: String,
    pub copy: CopyConfig,
    pub port_labels: BTreeMap<String, String>,
    pub mcp_servers: BTreeMap<String, McpServerConfig>,
    pub hook_trust: HookTrust,
    pub worktrees: Vec<WorktreeConfig>,
    pub editor: Option<String>,
    pub ai: Option<String>,
    pub trunk: String,
}

#[derive(Debug, Clone, Default)]
pub struct CopyConfig {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub transport: String,
    pub url: String,
    pub headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone)]
pub struct WorktreeConfig {
    pub name: String,
    pub index: usize,
    pub path: PathBuf,
    pub branch: String,
    pub from: String,
    pub port: u16,
    pub ports: BTreeMap<String, u16>,
    pub env: BTreeMap<String, String>,
    pub setup_commands: Vec<String>,
    pub run_commands: Vec<String>,
    pub commands: BTreeMap<String, Vec<String>>,
    pub hooks: BTreeMap<HookEvent, Vec<String>>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HookEvent {
    PreUp,
    PostUp,
    PreCopy,
    PostCopy,
    PreSetup,
    PostSetup,
    PreRun,
    PostRun,
    PreTask,
    PostTask,
    PreExec,
    PostExec,
    PreRemove,
    PostRemove,
}

impl HookEvent {
    pub fn key(self) -> &'static str {
        match self {
            HookEvent::PreUp => "pre_up",
            HookEvent::PostUp => "post_up",
            HookEvent::PreCopy => "pre_copy",
            HookEvent::PostCopy => "post_copy",
            HookEvent::PreSetup => "pre_setup",
            HookEvent::PostSetup => "post_setup",
            HookEvent::PreRun => "pre_run",
            HookEvent::PostRun => "post_run",
            HookEvent::PreTask => "pre_task",
            HookEvent::PostTask => "post_task",
            HookEvent::PreExec => "pre_exec",
            HookEvent::PostExec => "post_exec",
            HookEvent::PreRemove => "pre_rm",
            HookEvent::PostRemove => "post_rm",
        }
    }

    pub fn runs_in_repo_root(self) -> bool {
        matches!(self, HookEvent::PreUp | HookEvent::PostRemove)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookTrustState {
    None,
    Trusted,
    Untrusted,
}

#[derive(Debug, Clone)]
pub struct HookTrust {
    pub state: HookTrustState,
    pub fingerprint: Option<String>,
}

#[derive(Debug, Clone)]
pub struct AddWorktreeOptions {
    pub name: String,
    pub copy_from: Option<String>,
    pub branch: Option<String>,
    pub from: Option<String>,
    pub path: Option<String>,
    pub local: bool,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawConfig {
    worktrees_dir: Option<String>,
    trunk: Option<String>,
    branch_prefix: Option<String>,
    shell: Option<String>,
    ports: Option<RawPorts>,
    env: BTreeMap<String, String>,
    port_labels: BTreeMap<String, String>,
    copy: RawCopy,
    mcp_servers: BTreeMap<String, RawMcpServer>,
    hooks: RawHooks,
    setup: Option<Vec<String>>,
    run: Option<Vec<String>>,
    commands: BTreeMap<String, Vec<String>>,
    worktrees: Vec<RawWorktree>,
    editor: Option<String>,
    ai: Option<String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawPorts {
    base: Option<u16>,
    stride: Option<u16>,
    primary: Option<String>,
    map: BTreeMap<String, u16>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawWorktree {
    name: String,
    branch: Option<String>,
    from: Option<String>,
    path: Option<String>,
    env: BTreeMap<String, String>,
    hooks: RawHooks,
    setup: Option<Vec<String>>,
    run: Option<Vec<String>>,
    commands: BTreeMap<String, Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawMcpServer {
    transport: Option<String>,
    url: String,
    headers: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawCopy {
    include: Option<Vec<String>>,
    exclude: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Serialize, Default)]
#[serde(default)]
struct RawHooks {
    pre_up: Option<Vec<String>>,
    post_up: Option<Vec<String>>,
    pre_copy: Option<Vec<String>>,
    post_copy: Option<Vec<String>>,
    pre_setup: Option<Vec<String>>,
    post_setup: Option<Vec<String>>,
    pre_run: Option<Vec<String>>,
    post_run: Option<Vec<String>>,
    pre_task: Option<Vec<String>>,
    post_task: Option<Vec<String>>,
    pre_exec: Option<Vec<String>>,
    post_exec: Option<Vec<String>>,
    pre_rm: Option<Vec<String>>,
    post_rm: Option<Vec<String>>,
}

#[derive(Debug, Clone, Deserialize, Default)]
#[serde(default)]
struct RawTrustFile {
    hooks_fingerprint: Option<String>,
}

#[derive(Debug, Clone)]
struct EffectivePorts {
    base: u16,
    stride: u16,
    primary: String,
    map: BTreeMap<String, u16>,
}

impl RawConfig {
    fn merge(self, overlay: RawConfig) -> RawConfig {
        let mut merged_env = self.env;
        merged_env.extend(overlay.env);

        let mut merged_commands = self.commands;
        for (name, value) in overlay.commands {
            merged_commands.insert(name, value);
        }

        let mut merged_port_labels = self.port_labels;
        merged_port_labels.extend(overlay.port_labels);

        let mut merged_mcp_servers = self.mcp_servers;
        for (name, value) in overlay.mcp_servers {
            merged_mcp_servers.insert(name, value);
        }

        let merged_ports = match (self.ports, overlay.ports) {
            (Some(base), Some(overlay_ports)) => Some(base.merge(overlay_ports)),
            (Some(base), None) => Some(base),
            (None, Some(overlay_ports)) => Some(overlay_ports),
            (None, None) => None,
        };

        let merged_worktrees = merge_worktrees(self.worktrees, overlay.worktrees);

        RawConfig {
            worktrees_dir: overlay.worktrees_dir.or(self.worktrees_dir),
            trunk: overlay.trunk.or(self.trunk),
            branch_prefix: overlay.branch_prefix.or(self.branch_prefix),
            shell: overlay.shell.or(self.shell),
            ports: merged_ports,
            env: merged_env,
            port_labels: merged_port_labels,
            copy: self.copy.merge(overlay.copy),
            mcp_servers: merged_mcp_servers,
            hooks: self.hooks.merge(overlay.hooks),
            setup: overlay.setup.or(self.setup),
            run: overlay.run.or(self.run),
            commands: merged_commands,
            worktrees: merged_worktrees,
            editor: overlay.editor.or(self.editor),
            ai: overlay.ai.or(self.ai),
        }
    }
}

impl RawCopy {
    fn merge(self, overlay: RawCopy) -> RawCopy {
        RawCopy {
            include: overlay.include.or(self.include),
            exclude: overlay.exclude.or(self.exclude),
        }
    }
}

impl RawPorts {
    fn merge(self, overlay: RawPorts) -> RawPorts {
        let mut merged_map = self.map;
        merged_map.extend(overlay.map);

        RawPorts {
            base: overlay.base.or(self.base),
            stride: overlay.stride.or(self.stride),
            primary: overlay.primary.or(self.primary),
            map: merged_map,
        }
    }
}

impl RawWorktree {
    fn merge(self, overlay: RawWorktree) -> RawWorktree {
        let mut merged_env = self.env;
        merged_env.extend(overlay.env);

        let mut merged_commands = self.commands;
        for (name, value) in overlay.commands {
            merged_commands.insert(name, value);
        }

        RawWorktree {
            name: if overlay.name.is_empty() {
                self.name
            } else {
                overlay.name
            },
            branch: overlay.branch.or(self.branch),
            from: overlay.from.or(self.from),
            path: overlay.path.or(self.path),
            env: merged_env,
            hooks: self.hooks.merge(overlay.hooks),
            setup: overlay.setup.or(self.setup),
            run: overlay.run.or(self.run),
            commands: merged_commands,
        }
    }
}

impl RawHooks {
    fn merge(self, overlay: RawHooks) -> RawHooks {
        RawHooks {
            pre_up: overlay.pre_up.or(self.pre_up),
            post_up: overlay.post_up.or(self.post_up),
            pre_copy: overlay.pre_copy.or(self.pre_copy),
            post_copy: overlay.post_copy.or(self.post_copy),
            pre_setup: overlay.pre_setup.or(self.pre_setup),
            post_setup: overlay.post_setup.or(self.post_setup),
            pre_run: overlay.pre_run.or(self.pre_run),
            post_run: overlay.post_run.or(self.post_run),
            pre_task: overlay.pre_task.or(self.pre_task),
            post_task: overlay.post_task.or(self.post_task),
            pre_exec: overlay.pre_exec.or(self.pre_exec),
            post_exec: overlay.post_exec.or(self.post_exec),
            pre_rm: overlay.pre_rm.or(self.pre_rm),
            post_rm: overlay.post_rm.or(self.post_rm),
        }
    }

    fn append_to(&self, target: &mut BTreeMap<HookEvent, Vec<String>>) {
        self.append_event(target, HookEvent::PreUp, self.pre_up.as_ref());
        self.append_event(target, HookEvent::PostUp, self.post_up.as_ref());
        self.append_event(target, HookEvent::PreCopy, self.pre_copy.as_ref());
        self.append_event(target, HookEvent::PostCopy, self.post_copy.as_ref());
        self.append_event(target, HookEvent::PreSetup, self.pre_setup.as_ref());
        self.append_event(target, HookEvent::PostSetup, self.post_setup.as_ref());
        self.append_event(target, HookEvent::PreRun, self.pre_run.as_ref());
        self.append_event(target, HookEvent::PostRun, self.post_run.as_ref());
        self.append_event(target, HookEvent::PreTask, self.pre_task.as_ref());
        self.append_event(target, HookEvent::PostTask, self.post_task.as_ref());
        self.append_event(target, HookEvent::PreExec, self.pre_exec.as_ref());
        self.append_event(target, HookEvent::PostExec, self.post_exec.as_ref());
        self.append_event(target, HookEvent::PreRemove, self.pre_rm.as_ref());
        self.append_event(target, HookEvent::PostRemove, self.post_rm.as_ref());
    }

    fn append_event(
        &self,
        target: &mut BTreeMap<HookEvent, Vec<String>>,
        event: HookEvent,
        commands: Option<&Vec<String>>,
    ) {
        if let Some(commands) = commands {
            target
                .entry(event)
                .or_default()
                .extend(commands.iter().cloned());
        }
    }

    fn fingerprint_lines(&self, prefix: &str, lines: &mut Vec<String>) {
        self.push_fingerprint_line(prefix, "pre_up", self.pre_up.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_up", self.post_up.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_copy", self.pre_copy.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_copy", self.post_copy.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_setup", self.pre_setup.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_setup", self.post_setup.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_run", self.pre_run.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_run", self.post_run.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_task", self.pre_task.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_task", self.post_task.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_exec", self.pre_exec.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_exec", self.post_exec.as_ref(), lines);
        self.push_fingerprint_line(prefix, "pre_rm", self.pre_rm.as_ref(), lines);
        self.push_fingerprint_line(prefix, "post_rm", self.post_rm.as_ref(), lines);
    }

    fn push_fingerprint_line(
        &self,
        prefix: &str,
        name: &str,
        commands: Option<&Vec<String>>,
        lines: &mut Vec<String>,
    ) {
        if let Some(commands) = commands {
            lines.push(format!("{prefix}{name}={}", commands.join("\u{1f}")));
        }
    }
}

fn merge_worktrees(base: Vec<RawWorktree>, overlay: Vec<RawWorktree>) -> Vec<RawWorktree> {
    let mut order = Vec::new();
    let mut map = BTreeMap::new();

    for worktree in base {
        order.push(worktree.name.clone());
        map.insert(worktree.name.clone(), worktree);
    }

    for worktree in overlay {
        if !map.contains_key(&worktree.name) {
            order.push(worktree.name.clone());
            map.insert(worktree.name.clone(), worktree);
            continue;
        }

        let existing = map.remove(&worktree.name).unwrap_or_default();
        map.insert(worktree.name.clone(), existing.merge(worktree));
    }

    let mut seen = BTreeSet::new();
    order
        .into_iter()
        .filter(|name| seen.insert(name.clone()))
        .filter_map(|name| map.remove(&name))
        .collect()
}

pub fn load_config_bundle(repo_root: &Path) -> Result<ConfigBundle> {
    let config_path = repo_root.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME);
    let local_config_path = repo_root.join(CONFIG_DIR_NAME).join(LOCAL_CONFIG_FILE_NAME);
    let trust_path = repo_root.join(CONFIG_DIR_NAME).join(TRUST_FILE_NAME);

    let base = load_raw_config(&config_path)?;
    let local = if local_config_path.exists() {
        load_raw_config(&local_config_path)?
    } else {
        RawConfig::default()
    };
    let raw = base.clone().merge(local.clone());

    build_bundle(
        repo_root,
        config_path,
        local_config_path,
        trust_path,
        raw,
        &base,
        &local,
    )
}

fn load_raw_config(path: &Path) -> Result<RawConfig> {
    let text = fs::read_to_string(path)
        .with_context(|| format!("Failed to read config file at {}", path.display()))?;
    toml::from_str(&text)
        .with_context(|| format!("Failed to parse TOML config at {}", path.display()))
}

fn write_raw_config(path: &Path, raw: &RawConfig) -> Result<()> {
    let text = toml::to_string_pretty(raw)
        .with_context(|| format!("Failed to serialize config for {}", path.display()))?;
    fs::write(path, text).with_context(|| format!("Failed to write {}", path.display()))
}

pub fn add_worktree_to_config(repo_root: &Path, options: AddWorktreeOptions) -> Result<PathBuf> {
    let config_path = repo_root.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME);
    let local_config_path = repo_root.join(CONFIG_DIR_NAME).join(LOCAL_CONFIG_FILE_NAME);

    let mut base = load_raw_config(&config_path)?;
    let local = if local_config_path.exists() {
        load_raw_config(&local_config_path)?
    } else {
        RawConfig::default()
    };
    let merged = base.clone().merge(local);

    if merged
        .worktrees
        .iter()
        .any(|worktree| worktree.name == options.name)
    {
        bail!(
            "Worktree '{}' already exists in configuration.",
            options.name
        );
    }

    let new_worktree = if let Some(copy_from) = options.copy_from.as_deref() {
        let source = base
            .worktrees
            .iter()
            .find(|worktree| worktree.name == copy_from)
            .or_else(|| {
                merged
                    .worktrees
                    .iter()
                    .find(|worktree| worktree.name == copy_from)
            })
            .cloned()
            .ok_or_else(|| anyhow!("Worktree '{}' was not found for --copy-from.", copy_from))?;

        RawWorktree {
            name: options.name,
            branch: options.branch,
            from: options.from.or(source.from),
            path: options.path,
            env: source.env,
            hooks: source.hooks,
            setup: source.setup,
            run: source.run,
            commands: source.commands,
        }
    } else {
        RawWorktree {
            name: options.name,
            branch: options.branch,
            from: options.from,
            path: options.path,
            ..RawWorktree::default()
        }
    };

    if options.local {
        let mut local = if local_config_path.exists() {
            load_raw_config(&local_config_path)?
        } else {
            RawConfig::default()
        };
        local.worktrees.push(new_worktree);
        write_raw_config(&local_config_path, &local)?;
        Ok(local_config_path)
    } else {
        base.worktrees.push(new_worktree);
        write_raw_config(&config_path, &base)?;
        Ok(config_path)
    }
}

pub fn rename_worktree_in_config(
    repo_root: &Path,
    old_name: &str,
    new_name: &str,
) -> Result<PathBuf> {
    let config_path = repo_root.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME);
    let local_config_path = repo_root.join(CONFIG_DIR_NAME).join(LOCAL_CONFIG_FILE_NAME);

    let mut base = load_raw_config(&config_path)?;
    let mut local = if local_config_path.exists() {
        load_raw_config(&local_config_path)?
    } else {
        RawConfig::default()
    };
    let merged = base.clone().merge(local.clone());

    if merged
        .worktrees
        .iter()
        .any(|worktree| worktree.name == new_name)
    {
        bail!("Worktree '{}' already exists in configuration.", new_name);
    }

    let branch_prefix = merged.branch_prefix.unwrap_or_else(|| "wtk".to_string());

    if rename_worktree_entry(&mut base, old_name, new_name, &branch_prefix) {
        write_raw_config(&config_path, &base)?;
        return Ok(config_path);
    }

    if rename_worktree_entry(&mut local, old_name, new_name, &branch_prefix) {
        write_raw_config(&local_config_path, &local)?;
        return Ok(local_config_path);
    }

    bail!("Worktree '{}' was not found in configuration.", old_name);
}

pub fn remove_worktree_from_config(repo_root: &Path, name: &str) -> Result<PathBuf> {
    let config_path = repo_root.join(CONFIG_DIR_NAME).join(CONFIG_FILE_NAME);
    let local_config_path = repo_root.join(CONFIG_DIR_NAME).join(LOCAL_CONFIG_FILE_NAME);

    let mut base = load_raw_config(&config_path)?;
    if remove_worktree_entry(&mut base, name) {
        write_raw_config(&config_path, &base)?;
        return Ok(config_path);
    }

    if local_config_path.exists() {
        let mut local = load_raw_config(&local_config_path)?;
        if remove_worktree_entry(&mut local, name) {
            write_raw_config(&local_config_path, &local)?;
            return Ok(local_config_path);
        }
    }

    bail!("Worktree '{}' was not found in configuration.", name);
}

fn rename_worktree_entry(
    raw: &mut RawConfig,
    old_name: &str,
    new_name: &str,
    branch_prefix: &str,
) -> bool {
    let Some(worktree) = raw
        .worktrees
        .iter_mut()
        .find(|worktree| worktree.name == old_name)
    else {
        return false;
    };

    if worktree.branch.is_none()
        || worktree.branch.as_deref() == Some(&format!("{branch_prefix}/{old_name}"))
    {
        worktree.branch = None;
    }

    if worktree.path.is_none() || worktree.path.as_deref() == Some(old_name) {
        worktree.path = None;
    }

    worktree.name = new_name.to_string();
    true
}

fn remove_worktree_entry(raw: &mut RawConfig, name: &str) -> bool {
    let original_len = raw.worktrees.len();
    raw.worktrees.retain(|worktree| worktree.name != name);
    raw.worktrees.len() != original_len
}

fn build_bundle(
    repo_root: &Path,
    config_path: PathBuf,
    local_config_path: PathBuf,
    trust_path: PathBuf,
    raw: RawConfig,
    committed_raw: &RawConfig,
    local_raw: &RawConfig,
) -> Result<ConfigBundle> {
    let worktrees_dir = raw
        .worktrees_dir
        .map(|path| normalize_path_lexically(&repo_root.join(path)))
        .unwrap_or_else(|| default_worktrees_dir(repo_root));
    let trunk = raw.trunk.unwrap_or_else(|| "main".to_string());
    let branch_prefix = raw.branch_prefix.unwrap_or_else(|| "wtk".to_string());
    let shell = raw
        .shell
        .or_else(|| env::var("SHELL").ok())
        .unwrap_or_else(|| "/bin/sh".to_string());
    let copy = CopyConfig {
        include: raw.copy.include.unwrap_or_default(),
        exclude: raw.copy.exclude.unwrap_or_default(),
    };
    let ports = resolve_ports(raw.ports)?;
    let mcp_servers = raw
        .mcp_servers
        .into_iter()
        .map(|(name, server)| {
            if server.url.trim().is_empty() {
                Err(anyhow!(
                    "mcp_servers.{name}.url must be a non-empty string."
                ))
            } else {
                Ok((
                    name,
                    McpServerConfig {
                        transport: server.transport.unwrap_or_else(|| "http".to_string()),
                        url: server.url,
                        headers: server.headers,
                    },
                ))
            }
        })
        .collect::<Result<BTreeMap<_, _>>>()?;
    let committed_hook_fingerprint = hook_fingerprint(committed_raw);
    let hook_trust_state = if committed_hook_fingerprint.is_none() {
        HookTrustState::None
    } else if load_trust_file(&trust_path)?.hooks_fingerprint.as_ref()
        == committed_hook_fingerprint.as_ref()
    {
        HookTrustState::Trusted
    } else {
        HookTrustState::Untrusted
    };
    let committed_worktree_map = committed_raw
        .worktrees
        .iter()
        .map(|worktree| (worktree.name.clone(), worktree))
        .collect::<BTreeMap<_, _>>();
    let local_worktree_map = local_raw
        .worktrees
        .iter()
        .map(|worktree| (worktree.name.clone(), worktree))
        .collect::<BTreeMap<_, _>>();

    let mut worktrees = Vec::new();

    for (index, raw_worktree) in raw.worktrees.into_iter().enumerate() {
        if raw_worktree.name.trim().is_empty() {
            bail!("Each [[worktrees]] entry must define a non-empty name.");
        }

        let base_port = ports.base + (index as u16 * ports.stride);
        let computed_ports = ports
            .map
            .iter()
            .map(|(name, offset)| (name.clone(), base_port + offset))
            .collect::<BTreeMap<_, _>>();
        let primary_port = computed_ports.get(&ports.primary).copied().ok_or_else(|| {
            anyhow!(
                "Primary port '{}' does not exist in ports.map.",
                ports.primary
            )
        })?;

        let mut env_map = raw.env.clone();
        env_map.extend(raw_worktree.env.clone());

        let path = normalize_path_lexically(
            &worktrees_dir.join(
                raw_worktree
                    .path
                    .clone()
                    .unwrap_or_else(|| raw_worktree.name.clone()),
            ),
        );
        let branch = raw_worktree
            .branch
            .unwrap_or_else(|| format!("{branch_prefix}/{}", raw_worktree.name));
        let from = raw_worktree.from.unwrap_or_else(|| trunk.clone());

        inject_generated_env(
            &mut env_map,
            &raw_worktree.name,
            index,
            &path,
            &branch,
            primary_port,
            &computed_ports,
        );

        let mut commands = raw.commands.clone();
        for (name, value) in raw_worktree.commands {
            commands.insert(name, value);
        }
        let mut hooks = BTreeMap::new();
        if hook_trust_state == HookTrustState::Trusted {
            committed_raw.hooks.append_to(&mut hooks);
            if let Some(committed_worktree) = committed_worktree_map.get(&raw_worktree.name) {
                committed_worktree.hooks.append_to(&mut hooks);
            }
        }
        local_raw.hooks.append_to(&mut hooks);
        if let Some(local_worktree) = local_worktree_map.get(&raw_worktree.name) {
            local_worktree.hooks.append_to(&mut hooks);
        }

        let worktree = WorktreeConfig {
            name: raw_worktree.name,
            index,
            path,
            branch,
            from,
            port: primary_port,
            ports: computed_ports,
            env: env_map,
            setup_commands: raw_worktree
                .setup
                .or_else(|| raw.setup.clone())
                .unwrap_or_default(),
            run_commands: raw_worktree
                .run
                .or_else(|| raw.run.clone())
                .unwrap_or_default(),
            commands,
            hooks,
        };

        worktrees.push(worktree);
    }

    Ok(ConfigBundle {
        repo_root: repo_root.to_path_buf(),
        config_path,
        local_config_path,
        trust_path,
        worktrees_dir,
        shell,
        copy,
        port_labels: raw.port_labels,
        mcp_servers,
        hook_trust: HookTrust {
            state: hook_trust_state,
            fingerprint: committed_hook_fingerprint,
        },
        worktrees,
        editor: raw.editor,
        ai: raw.ai,
        trunk,
    })
}

fn load_trust_file(path: &Path) -> Result<RawTrustFile> {
    if !path.exists() {
        return Ok(RawTrustFile::default());
    }

    let text = fs::read_to_string(path)
        .with_context(|| format!("Failed to read trust file at {}", path.display()))?;
    toml::from_str(&text).with_context(|| format!("Failed to parse TOML at {}", path.display()))
}

fn hook_fingerprint(raw: &RawConfig) -> Option<String> {
    let mut lines = Vec::new();
    raw.hooks.fingerprint_lines("global.", &mut lines);

    for worktree in &raw.worktrees {
        worktree
            .hooks
            .fingerprint_lines(&format!("worktree:{}.", worktree.name), &mut lines);
    }

    if lines.is_empty() {
        return None;
    }

    let mut hasher = DefaultHasher::new();
    lines.sort();
    lines.hash(&mut hasher);
    Some(format!("{:016x}", hasher.finish()))
}

pub fn save_trusted_hook_fingerprint(repo_root: &Path, fingerprint: &str) -> Result<PathBuf> {
    let trust_path = repo_root.join(CONFIG_DIR_NAME).join(TRUST_FILE_NAME);
    if let Some(parent) = trust_path.parent() {
        fs::create_dir_all(parent)
            .with_context(|| format!("Failed to create {}", parent.display()))?;
    }

    fs::write(
        &trust_path,
        format!("hooks_fingerprint = \"{}\"\n", fingerprint),
    )
    .with_context(|| format!("Failed to write {}", trust_path.display()))?;

    Ok(trust_path)
}

pub fn remove_trusted_hook_fingerprint(repo_root: &Path) -> Result<PathBuf> {
    let trust_path = repo_root.join(CONFIG_DIR_NAME).join(TRUST_FILE_NAME);
    if trust_path.exists() {
        fs::remove_file(&trust_path)
            .with_context(|| format!("Failed to remove {}", trust_path.display()))?;
    }

    Ok(trust_path)
}

fn default_worktrees_dir(repo_root: &Path) -> PathBuf {
    let repo_name = repo_root
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("repo");

    repo_root
        .parent()
        .unwrap_or(repo_root)
        .join("worktrees")
        .join(repo_name)
}

fn normalize_path_lexically(path: &Path) -> PathBuf {
    let mut normalized = if path.is_absolute() {
        PathBuf::from(std::path::MAIN_SEPARATOR.to_string())
    } else {
        PathBuf::new()
    };
    let mut parts = Vec::new();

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

fn default_worktrees_dir_config_value(repo_root: &Path) -> String {
    let repo_name = repo_root
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("repo");

    format!("../worktrees/{repo_name}")
}

fn resolve_ports(raw_ports: Option<RawPorts>) -> Result<EffectivePorts> {
    let raw_ports = raw_ports.unwrap_or_default();
    let map = if raw_ports.map.is_empty() {
        BTreeMap::from([("app".to_string(), 0)])
    } else {
        raw_ports.map
    };
    let primary = raw_ports.primary.unwrap_or_else(|| {
        map.keys()
            .next()
            .cloned()
            .unwrap_or_else(|| "app".to_string())
    });

    if !map.contains_key(&primary) {
        bail!("ports.primary must match one of the keys in ports.map.");
    }

    Ok(EffectivePorts {
        base: raw_ports.base.unwrap_or(3000),
        stride: raw_ports.stride.unwrap_or(100),
        primary,
        map,
    })
}

fn inject_generated_env(
    env_map: &mut BTreeMap<String, String>,
    worktree_name: &str,
    index: usize,
    path: &Path,
    branch: &str,
    primary_port: u16,
    ports: &BTreeMap<String, u16>,
) {
    env_map.insert("PORT".to_string(), primary_port.to_string());
    env_map.insert("WTK_BRANCH".to_string(), branch.to_string());
    env_map.insert("WTK_INSTANCE_INDEX".to_string(), index.to_string());
    env_map.insert("WTK_INSTANCE_NAME".to_string(), worktree_name.to_string());
    env_map.insert("WTK_PORT".to_string(), primary_port.to_string());
    env_map.insert("WTK_WORKTREE_PATH".to_string(), path.display().to_string());

    for (name, value) in ports {
        let key = format!(
            "WTK_PORT_{}",
            name.replace(|ch: char| !ch.is_ascii_alphanumeric(), "_")
                .to_uppercase()
        );
        env_map.insert(key, value.to_string());
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::load_config_bundle;

    #[test]
    fn loads_ports_and_generated_env() {
        let temp = tempdir().unwrap();
        let repo_root = temp.path();
        fs::create_dir_all(repo_root.join(".wtk")).unwrap();
        fs::write(
            repo_root.join(".wtk/config.toml"),
            r#"
worktrees_dir = "../worktrees"
setup = ["pnpm install"]
run = ["pnpm dev -- --port {{ports.web}}"]

[ports]
base = 4000
stride = 10
primary = "web"
map = { web = 0, api = 1 }

[port_labels]
web = "Frontend"
api = "API"

[copy]
include = [".env", "config/*.json"]
exclude = [".env.local"]

[mcp_servers.superset]
transport = "http"
url = "https://api.superset.sh/api/v2/agent/mcp"

[[worktrees]]
name = "alpha"

[[worktrees]]
name = "beta"
"#,
        )
        .unwrap();

        let bundle = load_config_bundle(repo_root).unwrap();

        assert_eq!(bundle.worktrees[0].port, 4000);
        assert_eq!(bundle.worktrees[1].ports["api"], 4011);
        assert_eq!(bundle.worktrees[1].env["WTK_PORT_WEB"], "4010");
        assert_eq!(bundle.port_labels["web"], "Frontend");
        assert_eq!(bundle.copy.include, vec![".env", "config/*.json"]);
        assert_eq!(bundle.copy.exclude, vec![".env.local"]);
        assert_eq!(
            bundle.mcp_servers["superset"].url,
            "https://api.superset.sh/api/v2/agent/mcp"
        );
    }
}
