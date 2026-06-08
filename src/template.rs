use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Result, anyhow};
use regex::Regex;

use crate::config::{ConfigBundle, WorktreeConfig};

pub fn render_commands(
    bundle: &ConfigBundle,
    worktree: &WorktreeConfig,
    commands: &[String],
) -> Result<Vec<String>> {
    let tokens = build_tokens(bundle, worktree);

    commands
        .iter()
        .map(|command| render_template(command, &tokens))
        .collect()
}

fn build_tokens(bundle: &ConfigBundle, worktree: &WorktreeConfig) -> BTreeMap<String, String> {
    let mut tokens = BTreeMap::new();

    tokens.insert("name".to_string(), worktree.name.clone());
    tokens.insert("branch".to_string(), worktree.branch.clone());
    tokens.insert("from".to_string(), worktree.from.clone());
    tokens.insert("index".to_string(), worktree.index.to_string());
    tokens.insert("path".to_string(), normalize_path(&worktree.path));
    tokens.insert("port".to_string(), worktree.port.to_string());
    tokens.insert("repo.root".to_string(), normalize_path(&bundle.repo_root));
    tokens.insert("worktree.name".to_string(), worktree.name.clone());
    tokens.insert("worktree.branch".to_string(), worktree.branch.clone());
    tokens.insert("worktree.path".to_string(), normalize_path(&worktree.path));
    tokens.insert("worktree.index".to_string(), worktree.index.to_string());

    for (name, value) in &worktree.ports {
        tokens.insert(format!("ports.{name}"), value.to_string());
    }

    tokens
}

fn render_template(template: &str, tokens: &BTreeMap<String, String>) -> Result<String> {
    let matcher = Regex::new(r"\{\{\s*([A-Za-z0-9_.-]+)\s*\}\}")?;
    let mut rendered = String::new();
    let mut last_end = 0;

    for capture in matcher.captures_iter(template) {
        let Some(full_match) = capture.get(0) else {
            continue;
        };
        let Some(token_match) = capture.get(1) else {
            continue;
        };
        rendered.push_str(&template[last_end..full_match.start()]);
        let token = token_match.as_str();
        let Some(value) = tokens.get(token) else {
            return Err(anyhow!("Unknown template token '{token}'."));
        };
        rendered.push_str(value);
        last_end = full_match.end();
    }

    rendered.push_str(&template[last_end..]);
    Ok(rendered)
}

fn normalize_path(path: &PathBuf) -> String {
    path.display().to_string()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::render_template;

    #[test]
    fn replaces_tokens() {
        let tokens = BTreeMap::from([
            ("worktree.name".to_string(), "alpha".to_string()),
            ("ports.web".to_string(), "3000".to_string()),
        ]);

        let rendered = render_template("dev {{worktree.name}} {{ports.web}}", &tokens).unwrap();
        assert_eq!(rendered, "dev alpha 3000");
    }
}
