use std::path::Path;
use std::process::Command;

use anyhow::{Result, bail};

/// The detected forge platform and its CLI tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Forge {
    GitHub,
    GitLab,
}

impl Forge {
    #[allow(dead_code)]
    pub fn cli_name(&self) -> &'static str {
        match self {
            Forge::GitHub => "gh",
            Forge::GitLab => "glab",
        }
    }
}

/// PR/MR status as reported by the forge.
#[derive(Debug, Clone)]
pub struct PrStatus {
    pub number: u64,
    pub state: PrState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PrState {
    Merged,
    Closed,
    Open,
}

impl std::fmt::Display for PrState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PrState::Merged => write!(f, "merged"),
            PrState::Closed => write!(f, "closed"),
            PrState::Open => write!(f, "open"),
        }
    }
}

/// Detect which forge CLI is available and authenticated for this repo.
/// Prefers GitHub (`gh`) over GitLab (`glab`).
pub fn detect_forge(repo_root: &Path) -> Result<Forge> {
    // Check if gh is available and authenticated
    if cli_available("gh") && gh_has_repo_context(repo_root) {
        return Ok(Forge::GitHub);
    }

    // Check if glab is available
    if cli_available("glab") && glab_has_repo_context(repo_root) {
        return Ok(Forge::GitLab);
    }

    bail!(
        "No forge CLI detected. Install and authenticate either:\n  \
         - GitHub CLI: https://cli.github.com/ (then `gh auth login`)\n  \
         - GitLab CLI: https://gitlab.com/gitlab-org/cli (then `glab auth login`)"
    )
}

/// Query the forge for PRs/MRs associated with a branch.
/// Returns None if no PR/MR exists for that branch.
pub fn query_pr_status(repo_root: &Path, forge: Forge, branch: &str) -> Result<Option<PrStatus>> {
    match forge {
        Forge::GitHub => query_github_pr(repo_root, branch),
        Forge::GitLab => query_gitlab_mr(repo_root, branch),
    }
}

fn cli_available(name: &str) -> bool {
    Command::new("which")
        .arg(name)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn gh_has_repo_context(repo_root: &Path) -> bool {
    Command::new("gh")
        .args(["repo", "view", "--json", "name"])
        .current_dir(repo_root)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn glab_has_repo_context(repo_root: &Path) -> bool {
    Command::new("glab")
        .args(["repo", "view"])
        .current_dir(repo_root)
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn query_github_pr(repo_root: &Path, branch: &str) -> Result<Option<PrStatus>> {
    // gh pr list --head <branch> --state all --json number,state --limit 1
    let output = Command::new("gh")
        .args([
            "pr", "list",
            "--head", branch,
            "--state", "all",
            "--json", "number,state",
            "--limit", "1",
        ])
        .current_dir(repo_root)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("gh pr list failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout = stdout.trim();

    // gh returns "[]" when no PRs match
    if stdout == "[]" || stdout.is_empty() {
        return Ok(None);
    }

    // Parse minimal JSON: [{"number":123,"state":"MERGED"}]
    // We do lightweight parsing to avoid adding serde_json as a dependency.
    parse_gh_pr_json(stdout)
}

fn query_gitlab_mr(repo_root: &Path, branch: &str) -> Result<Option<PrStatus>> {
    // glab mr list --source-branch <branch> --all --output json
    let output = Command::new("glab")
        .args([
            "mr", "list",
            "--source-branch", branch,
            "--all",
            "-F", "json",
        ])
        .current_dir(repo_root)
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        bail!("glab mr list failed: {stderr}");
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stdout = stdout.trim();

    if stdout == "[]" || stdout.is_empty() {
        return Ok(None);
    }

    // Parse minimal JSON: [{"iid":42,"state":"merged"}]
    parse_glab_mr_json(stdout)
}

/// Lightweight JSON parsing for gh output.
/// Expected format: [{"number":123,"state":"MERGED"}]
fn parse_gh_pr_json(json: &str) -> Result<Option<PrStatus>> {
    // Extract the first object's number and state
    let number = extract_json_u64(json, "number");
    let state_str = extract_json_string(json, "state");

    match (number, state_str) {
        (Some(number), Some(state_str)) => {
            let state = match state_str.to_uppercase().as_str() {
                "MERGED" => PrState::Merged,
                "CLOSED" => PrState::Closed,
                "OPEN" => PrState::Open,
                _ => PrState::Open,
            };
            Ok(Some(PrStatus { number, state }))
        }
        _ => Ok(None),
    }
}

/// Lightweight JSON parsing for glab output.
/// Expected format: [{"iid":42,"state":"merged"}]
fn parse_glab_mr_json(json: &str) -> Result<Option<PrStatus>> {
    let number = extract_json_u64(json, "iid");
    let state_str = extract_json_string(json, "state");

    match (number, state_str) {
        (Some(number), Some(state_str)) => {
            let state = match state_str.to_lowercase().as_str() {
                "merged" => PrState::Merged,
                "closed" => PrState::Closed,
                "opened" => PrState::Open,
                _ => PrState::Open,
            };
            Ok(Some(PrStatus { number, state }))
        }
        _ => Ok(None),
    }
}

/// Extract a u64 value for a given key from a JSON string.
/// Handles: "key":123 or "key": 123
fn extract_json_u64(json: &str, key: &str) -> Option<u64> {
    let pattern = format!("\"{}\"", key);
    let idx = json.find(&pattern)?;
    let after_key = &json[idx + pattern.len()..];
    // Skip optional whitespace and colon
    let after_colon = after_key.strip_prefix(':')?;
    let trimmed = after_colon.trim_start();
    // Parse the number
    let end = trimmed.find(|c: char| !c.is_ascii_digit()).unwrap_or(trimmed.len());
    trimmed[..end].parse().ok()
}

/// Extract a string value for a given key from a JSON string.
/// Handles: "key":"value" or "key": "value"
fn extract_json_string(json: &str, key: &str) -> Option<String> {
    let pattern = format!("\"{}\"", key);
    let idx = json.find(&pattern)?;
    let after_key = &json[idx + pattern.len()..];
    let after_colon = after_key.strip_prefix(':')?;
    let trimmed = after_colon.trim_start();
    let trimmed = trimmed.strip_prefix('"')?;
    let end = trimmed.find('"')?;
    Some(trimmed[..end].to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_gh_pr_json_merged() {
        let json = r#"[{"number":42,"state":"MERGED"}]"#;
        let result = parse_gh_pr_json(json).unwrap().unwrap();
        assert_eq!(result.number, 42);
        assert_eq!(result.state, PrState::Merged);
    }

    #[test]
    fn test_parse_gh_pr_json_closed() {
        let json = r#"[{"number":7,"state":"CLOSED"}]"#;
        let result = parse_gh_pr_json(json).unwrap().unwrap();
        assert_eq!(result.number, 7);
        assert_eq!(result.state, PrState::Closed);
    }

    #[test]
    fn test_parse_gh_pr_json_open() {
        let json = r#"[{"number":99,"state":"OPEN"}]"#;
        let result = parse_gh_pr_json(json).unwrap().unwrap();
        assert_eq!(result.number, 99);
        assert_eq!(result.state, PrState::Open);
    }

    #[test]
    fn test_parse_gh_pr_json_empty() {
        let json = "[]";
        let result = parse_gh_pr_json(json).unwrap();
        assert!(result.is_none());
    }

    #[test]
    fn test_parse_glab_mr_json_merged() {
        let json = r#"[{"iid":10,"state":"merged"}]"#;
        let result = parse_glab_mr_json(json).unwrap().unwrap();
        assert_eq!(result.number, 10);
        assert_eq!(result.state, PrState::Merged);
    }

    #[test]
    fn test_parse_glab_mr_json_closed() {
        let json = r#"[{"iid":5,"state":"closed"}]"#;
        let result = parse_glab_mr_json(json).unwrap().unwrap();
        assert_eq!(result.number, 5);
        assert_eq!(result.state, PrState::Closed);
    }

    #[test]
    fn test_extract_json_u64() {
        assert_eq!(extract_json_u64(r#"{"number":123,"x":1}"#, "number"), Some(123));
        assert_eq!(extract_json_u64(r#"{"number": 456}"#, "number"), Some(456));
        assert_eq!(extract_json_u64(r#"{"other":1}"#, "number"), None);
    }

    #[test]
    fn test_extract_json_string() {
        assert_eq!(
            extract_json_string(r#"{"state":"MERGED"}"#, "state"),
            Some("MERGED".to_string())
        );
        assert_eq!(
            extract_json_string(r#"{"state": "CLOSED"}"#, "state"),
            Some("CLOSED".to_string())
        );
    }
}
