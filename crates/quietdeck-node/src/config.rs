//! node.yaml and the machine's paths.
//!
//! Every token is read from a file or an environment variable that node.yaml names, filled by the user's secrets
//! manager. Nothing is hard-coded, and no token is sent to the deck or logged.

use std::path::{Path, PathBuf};

use quietdeck_types::usage::UsageConfig;
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeConfig {
    pub node: NodeSection,
    /// The old summaries module's section, retired (sc-8259): Fleetlayer's summaries plugin writes summaries now. Still
    /// accepted so a node.yaml that has one starts; nothing reads it, and one that turns summaries on gets a warning.
    #[serde(default)]
    pub summaries: Option<serde_json::Value>,
    #[serde(default)]
    pub usage: UsageConfig,
    #[serde(default)]
    pub programs: Programs,
    #[serde(default)]
    pub sessions: SessionsConfig,
    /// The runner, on the triage agent's machine only.
    #[serde(default)]
    pub runner: Option<crate::runner::RunnerConfig>,
    /// The old Matrix reader's section, retired (sc-8211): rooms reach the deck through Fleetlayer's Matrix plugin.
    /// Still accepted so a node.yaml that has one starts, with a warning; nothing reads it.
    #[serde(default)]
    pub matrix: Option<serde::de::IgnoredAny>,
}

/// Sessions the deck starts or resumes on this machine (flow 3.15).
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SessionsConfig {
    /// Arguments every Claude Code session gets, such as `--dangerously-skip-permissions`. Permission flags come
    /// only from here, never from the deck or a card.
    pub claude_args: Vec<String>,
    /// Arguments every Codex session gets. `--no-daemon` keeps a Codex daemon started from another pane from
    /// reporting this session under that pane.
    pub codex_args: Vec<String>,
}

impl Default for SessionsConfig {
    fn default() -> Self {
        SessionsConfig { claude_args: vec![], codex_args: vec!["--no-daemon".into()] }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeSection {
    /// This machine's name on the deck.
    pub name: String,
    /// The deck's URL (QUIETDECK_PUBLIC_URL), e.g. `https://quietdeck.example.com`.
    pub deck: String,
    /// Where the node token is: a file only this user can read...
    #[serde(default)]
    pub token_file: Option<String>,
    /// ...or an environment variable (for a node started under `op run` and the like).
    #[serde(default)]
    pub token_env: Option<String>,
}

/// The programs the node runs. Defaults look them up on PATH.
#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Programs {
    pub herdr: String,
    pub claude: String,
    pub codex: String,
}

impl Default for Programs {
    fn default() -> Self {
        Programs { herdr: "herdr".into(), claude: "claude".into(), codex: "codex".into() }
    }
}

pub fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("/"))
}

pub fn expand(p: &str) -> PathBuf {
    if p == "~" {
        return home();
    }
    match p.strip_prefix("~/") {
        Some(rest) => home().join(rest),
        None => PathBuf::from(p),
    }
}

pub fn config_dir() -> PathBuf {
    std::env::var_os("QUIETDECK_CONFIG_DIR").map(PathBuf::from).unwrap_or_else(|| home().join(".config/quietdeck"))
}

pub fn config_path() -> PathBuf {
    config_dir().join("node.yaml")
}

pub fn default_token_file() -> PathBuf {
    config_dir().join("node-token")
}

pub fn state_dir() -> PathBuf {
    std::env::var_os("QUIETDECK_STATE_DIR").map(PathBuf::from).unwrap_or_else(|| home().join(".local/state/quietdeck"))
}

/// The local socket the CLI, the MCP headers helper and the menu bar app use.
pub fn socket_path() -> PathBuf {
    if let Some(p) = std::env::var_os("QUIETDECK_NODE_SOCKET") {
        return PathBuf::from(p);
    }
    if cfg!(target_os = "macos") {
        home().join("Library/Application Support/quietdeck/node.sock")
    } else if let Some(run) = std::env::var_os("XDG_RUNTIME_DIR") {
        PathBuf::from(run).join("quietdeck/node.sock")
    } else {
        state_dir().join("node.sock")
    }
}

impl NodeConfig {
    pub fn load(path: &Path) -> anyhow::Result<NodeConfig> {
        let text = std::fs::read_to_string(path).map_err(|e| {
            anyhow::anyhow!("reading {}: {e} (enrol this machine with `quietdeck node enroll`)", path.display())
        })?;
        let mut c: NodeConfig =
            yaml_serde::from_str(&text).map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
        if let Some(r) = &mut c.runner {
            r.apply_presets();
        }
        if c.node.token_file.is_some() && c.node.token_env.is_some() {
            anyhow::bail!("{}: set node.token_file or node.token_env, not both", path.display());
        }
        if let Some(r) = &c.runner
            && r.enabled
        {
            r.check().map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
        }
        if c.summaries.as_ref().is_some_and(|s| s.get("enabled").and_then(serde_json::Value::as_bool) != Some(false)) {
            tracing::warn!(
                "{}: the summaries: section is ignored: the node no longer writes summaries, Fleetlayer's summaries \
                 plugin does. Remove the section.",
                path.display()
            );
        }
        if c.matrix.is_some() {
            tracing::warn!(
                "{}: the matrix: section is ignored: Quietdeck's own Matrix reader is gone, and the deck reads rooms \
                 through Fleetlayer's Matrix plugin (QUIETDECK_FLEETLAYER_ROOM_CHANNELS). Remove the section.",
                path.display()
            );
        }
        Ok(c)
    }

    /// The deck URL without a trailing slash.
    pub fn deck_url(&self) -> String {
        self.node.deck.trim_end_matches('/').to_string()
    }

    /// The node token, from wherever node.yaml says.
    pub fn node_token(&self) -> anyhow::Result<String> {
        self.node_token_from(|var| std::env::var(var).ok())
    }

    fn node_token_from(&self, env: impl Fn(&str) -> Option<String>) -> anyhow::Result<String> {
        if let Some(var) = &self.node.token_env {
            let token = env(var).map(|t| t.trim().to_string()).unwrap_or_default();
            if token.is_empty() {
                anyhow::bail!("node.token_env names {var}, which isn't set");
            }
            return Ok(token);
        }
        let path = self.node.token_file.as_deref().map(expand).unwrap_or_else(default_token_file);
        read_secret_file(&path)
    }
}

/// Read a token file, refusing one that other users can read.
pub fn read_secret_file(path: &Path) -> anyhow::Result<String> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = std::fs::metadata(path).map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
        let mode = meta.permissions().mode();
        if mode & 0o077 != 0 {
            anyhow::bail!(
                "{} can be read by other users (mode {:o}): run `chmod 600 {}`",
                path.display(),
                mode & 0o777,
                path.display()
            );
        }
    }
    let t = std::fs::read_to_string(path).map_err(|e| anyhow::anyhow!("reading {}: {e}", path.display()))?;
    let t = t.trim().to_string();
    if t.is_empty() {
        anyhow::bail!("{} is empty", path.display());
    }
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_parses() {
        let c: NodeConfig = yaml_serde::from_str(include_str!("../../../deploy/node.example.yaml")).unwrap();
        assert_eq!(c.node.name, "laptop");
        let runner = c.runner.expect("the example has a runner section");
        assert!(!runner.enabled, "off unless the user turns it on");
        runner.check().unwrap();
    }

    #[test]
    fn an_old_usage_section_with_the_claude_keys_still_loads() {
        let yaml = "node: { name: m, deck: \"https://d.example\" }\nusage: { enabled: true, poll_minutes: 5, claude: false, codex: true, serve_coordinator_api: true }\n";
        let c: NodeConfig = yaml_serde::from_str(yaml).unwrap();
        assert!(c.usage.enabled && c.usage.codex);
    }

    #[test]
    fn an_old_summaries_section_still_loads_and_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("node.yaml");
        for section in
            ["summaries: { enabled: false }", "summaries: { enabled: true, idle_seconds: 60, model: sonnet }"]
        {
            std::fs::write(&p, format!("node: {{ name: m, deck: \"https://d.example\" }}\n{section}\n")).unwrap();
            assert!(NodeConfig::load(&p).unwrap().summaries.is_some(), "{section}");
        }
    }

    #[test]
    fn an_old_matrix_section_still_loads_and_is_ignored() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("node.yaml");
        let yaml = "node: { name: m, deck: \"https://d.example\" }\nmatrix:\n  homeserver: https://matrix.example.com\n  user: '@quietdeck:example.com'\n  password_file: /nowhere\n  rooms: ['!a:example.com']\n  heartbeats: [{ room: '!b:example.com', ping_url_file: /nowhere }]\n";
        std::fs::write(&p, yaml).unwrap();
        let c = NodeConfig::load(&p).unwrap();
        assert!(c.matrix.is_some());
    }

    #[test]
    fn a_token_can_come_from_the_environment() {
        let yaml = "node: { name: m, deck: \"https://d.example\", token_env: QD_TEST_TOKEN_A1 }\n";
        let c: NodeConfig = yaml_serde::from_str(yaml).unwrap();
        assert!(c.node_token_from(|_| None).unwrap_err().to_string().contains("QD_TEST_TOKEN_A1"));
        let env = |v: &str| (v == "QD_TEST_TOKEN_A1").then(|| " qdn_x\n".to_string());
        assert_eq!(c.node_token_from(env).unwrap(), "qdn_x");
        assert!(c.node_token_from(|_| Some(String::new())).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn token_files_must_be_private() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("t");
        std::fs::write(&p, "qdn_x\n").unwrap();
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o600)).unwrap();
        assert_eq!(read_secret_file(&p).unwrap(), "qdn_x");
        std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(read_secret_file(&p).unwrap_err().to_string().contains("chmod 600"));
    }
}
