use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

/// Definition of a local CLI coding agent managed by the Cockpit.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CliAgentSpec {
    pub id: String,
    pub display_name: String,
    pub command: String,
    #[serde(default)]
    pub default_args: Vec<String>,
    #[serde(default)]
    pub env: HashMap<String, String>,
    #[serde(default = "default_accent_hex")]
    pub accent_hex: String,
    #[serde(default)]
    pub is_builtin: bool,
    /// Optional regex patterns indicating the CLI agent is waiting for approval/input.
    #[serde(default)]
    pub blocked_patterns: Vec<String>,
    /// Optional regex patterns indicating the CLI agent is actively working.
    #[serde(default)]
    pub working_patterns: Vec<String>,
    /// Optional regex patterns indicating the CLI agent finished a turn.
    #[serde(default)]
    pub done_patterns: Vec<String>,
    #[serde(skip)]
    pub installed: bool,
    #[serde(skip)]
    pub resolved_path: Option<PathBuf>,
}

fn default_accent_hex() -> String {
    "#60A5FA".to_string()
}

impl CliAgentSpec {
    /// Builds the full shell launch command for starting this CLI agent in a terminal.
    pub fn build_launch_command(&self, extra_prompt: Option<&str>) -> String {
        let mut parts = Vec::new();
        let mut env_keys: Vec<&String> = self.env.keys().collect();
        env_keys.sort();
        for key in env_keys {
            if let Some(val) = self.env.get(key) {
                parts.push(format!("{}={}", key, shell_escape(val)));
            }
        }
        parts.push(shell_escape(&self.command));
        for arg in &self.default_args {
            parts.push(shell_escape(arg));
        }
        if let Some(prompt) = extra_prompt.map(str::trim).filter(|p| !p.is_empty()) {
            parts.push(shell_escape(prompt));
        }
        parts.join(" ")
    }
}

fn shell_escape(s: &str) -> String {
    if !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '='))
    {
        return s.to_string();
    }
    format!("'{}'", s.replace('\'', "'\\''"))
}

/// Default location for user-defined custom CLI agent configurations.
pub fn default_cli_agents_config_path() -> PathBuf {
    dirs::config_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join("cadence")
        .join("cli_agents.toml")
}

const SAMPLE_CLI_AGENTS_TOML: &str = r##"# Local Multi-CLI Agent Cockpit — Custom CLI Agent Registry
# Add your own custom or internal coding CLI agents here.
# Entries with the same `id` override built-in defaults.

# Example:
# [[agents]]
# id = "my-internal-agent"
# display_name = "Internal Agent"
# command = "my-agent-cli"
# default_args = ["--interactive"]
# accent_hex = "#34D399"
# blocked_patterns = ["(?i)approve\\s+command", "(?i)\\[y/n\\]"]
# working_patterns = ["(?i)thinking\\.\\.\\.", "(?i)running tool"]
# done_patterns = ["(?i)task completed"]
"##;

/// Creates the sample `cli_agents.toml` file if it does not already exist.
pub fn ensure_sample_config_file(path: &Path) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("failed to create config dir {}", parent.display()))?;
    }
    std::fs::write(path, SAMPLE_CLI_AGENTS_TOML)
        .with_context(|| format!("failed to write sample config {}", path.display()))?;
    Ok(())
}

#[derive(Debug, Default, Deserialize)]
struct CustomAgentsFile {
    #[serde(default)]
    agents: Vec<CliAgentSpec>,
}

/// Registry combining built-in CLI coding agents with user-configured custom agents.
#[derive(Debug, Clone)]
pub struct CliAgentRegistry {
    agents: Vec<CliAgentSpec>,
}

impl CliAgentRegistry {
    /// Built-in CLI coding agent catalog (local-first, zero cloud lock-in).
    pub fn builtin_specs() -> Vec<CliAgentSpec> {
        vec![
            builtin("claude", "Claude Code", "claude", "#D97757"),
            builtin("codex", "Codex CLI", "codex", "#10A37F"),
            builtin("agy", "Antigravity", "agy", "#38BDF8"),
            builtin("gemini", "Gemini CLI", "gemini", "#4285F4"),
            builtin("opencode", "OpenCode", "opencode", "#94A3B8"),
            builtin("aider", "Aider", "aider", "#22C55E"),
            builtin("cursor-agent", "Cursor Agent", "cursor-agent", "#E5E7EB"),
            builtin("copilot", "Copilot CLI", "copilot", "#8534F3"),
            builtin("goose", "Goose", "goose", "#F59E0B"),
            builtin("amp", "Amp", "amp", "#F34E3F"),
            builtin("droid", "Droid", "droid", "#E2E8F0"),
            builtin("pi", "Pi", "pi", "#CBD5E1"),
        ]
    }

    /// Loads built-in agents + optional custom TOML overrides, and resolves `$PATH` installation.
    pub fn load_with_config(config_path: Option<&Path>) -> Self {
        let mut specs = Self::builtin_specs();

        if let Some(path) = config_path
            && let Ok(content) = std::fs::read_to_string(path)
            && let Ok(parsed) = parse_custom_agents_toml(&content)
        {
            for mut custom in parsed {
                custom.is_builtin = false;
                if let Some(existing) = specs.iter_mut().find(|s| s.id == custom.id) {
                    *existing = custom;
                } else {
                    specs.push(custom);
                }
            }
        }

        for spec in &mut specs {
            spec.resolved_path = detect_executable_on_path(&spec.command);
            spec.installed = spec.resolved_path.is_some();
        }

        Self { agents: specs }
    }

    /// Loads from the default `~/.config/cadence/cli_agents.toml` path.
    pub fn load_default() -> Self {
        let path = default_cli_agents_config_path();
        Self::load_with_config(Some(&path))
    }

    pub fn all(&self) -> &[CliAgentSpec] {
        &self.agents
    }

    /// Returns installed agents first (preserving priority order), followed by uninstalled ones.
    pub fn ordered_for_launcher(&self) -> Vec<&CliAgentSpec> {
        let mut installed: Vec<&CliAgentSpec> =
            self.agents.iter().filter(|a| a.installed).collect();
        let uninstalled: Vec<&CliAgentSpec> = self.agents.iter().filter(|a| !a.installed).collect();
        installed.extend(uninstalled);
        installed
    }

    pub fn installed(&self) -> Vec<&CliAgentSpec> {
        self.agents.iter().filter(|a| a.installed).collect()
    }

    pub fn find_by_id(&self, id: &str) -> Option<&CliAgentSpec> {
        self.agents.iter().find(|a| a.id.eq_ignore_ascii_case(id))
    }

    /// Matches a shell command line (e.g. `claude --resume`) to a registered CLI agent.
    pub fn match_command_line(&self, command_line: &str) -> Option<&CliAgentSpec> {
        let first_token = command_line.split_whitespace().next()?;
        let base = Path::new(first_token)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(first_token);
        self.agents
            .iter()
            .find(|a| a.command.eq_ignore_ascii_case(base) || a.id.eq_ignore_ascii_case(base))
    }
}

fn builtin(id: &str, display_name: &str, command: &str, accent_hex: &str) -> CliAgentSpec {
    CliAgentSpec {
        id: id.to_string(),
        display_name: display_name.to_string(),
        command: command.to_string(),
        default_args: Vec::new(),
        env: HashMap::new(),
        accent_hex: accent_hex.to_string(),
        is_builtin: true,
        blocked_patterns: Vec::new(),
        working_patterns: Vec::new(),
        done_patterns: Vec::new(),
        installed: false,
        resolved_path: None,
    }
}

/// Parses `[[agents]]` entries from a TOML string using `toml_edit`.
pub fn parse_custom_agents_toml(toml_src: &str) -> Result<Vec<CliAgentSpec>> {
    let doc: toml_edit::DocumentMut = toml_src.parse().context("invalid cli_agents.toml syntax")?;
    let json_val = toml_doc_to_json(&doc);
    let parsed: CustomAgentsFile =
        serde_json::from_value(json_val).context("invalid cli_agents.toml schema")?;
    Ok(parsed.agents)
}

fn toml_doc_to_json(doc: &toml_edit::DocumentMut) -> serde_json::Value {
    toml_table_to_json(doc.as_table())
}

fn toml_table_to_json(table: &toml_edit::Table) -> serde_json::Value {
    let mut map = serde_json::Map::new();
    for (k, item) in table.iter() {
        map.insert(k.to_string(), toml_item_to_json(item));
    }
    serde_json::Value::Object(map)
}

fn toml_item_to_json(item: &toml_edit::Item) -> serde_json::Value {
    match item {
        toml_edit::Item::Value(v) => toml_value_to_json(v),
        toml_edit::Item::Table(t) => toml_table_to_json(t),
        toml_edit::Item::ArrayOfTables(arr) => {
            serde_json::Value::Array(arr.iter().map(toml_table_to_json).collect())
        }
        toml_edit::Item::None => serde_json::Value::Null,
    }
}

fn toml_value_to_json(value: &toml_edit::Value) -> serde_json::Value {
    match value {
        toml_edit::Value::String(s) => serde_json::Value::String(s.value().clone()),
        toml_edit::Value::Integer(i) => serde_json::Value::Number((*i.value()).into()),
        toml_edit::Value::Float(f) => serde_json::Number::from_f64(*f.value())
            .map(serde_json::Value::Number)
            .unwrap_or(serde_json::Value::Null),
        toml_edit::Value::Boolean(b) => serde_json::Value::Bool(*b.value()),
        toml_edit::Value::Array(arr) => {
            serde_json::Value::Array(arr.iter().map(toml_value_to_json).collect())
        }
        toml_edit::Value::InlineTable(t) => {
            let mut map = serde_json::Map::new();
            for (k, v) in t.iter() {
                map.insert(k.to_string(), toml_value_to_json(v));
            }
            serde_json::Value::Object(map)
        }
        toml_edit::Value::Datetime(dt) => serde_json::Value::String(dt.value().to_string()),
    }
}

fn detect_executable_on_path(command: &str) -> Option<PathBuf> {
    let cmd_path = Path::new(command);
    if cmd_path.is_absolute() && cmd_path.is_file() {
        return Some(cmd_path.to_path_buf());
    }

    if let Some(path_var) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path_var) {
            let candidate = dir.join(command);
            if candidate.is_file() {
                return Some(candidate);
            }
        }
    }

    // macOS GUI apps launched from Finder/Spotlight inherit a minimal PATH
    // (`/usr/bin:/bin:/usr/sbin:/sbin`), missing Homebrew, ~/.local/bin, nvm, etc.
    for dir in fallback_user_bin_dirs() {
        let candidate = dir.join(command);
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    None
}

fn fallback_user_bin_dirs() -> Vec<PathBuf> {
    let mut dirs_to_check = Vec::new();
    if let Some(home) = dirs::home_dir() {
        dirs_to_check.push(home.join(".local").join("bin"));
        dirs_to_check.push(home.join(".opencode").join("bin"));
        dirs_to_check.push(home.join(".cargo").join("bin"));
        dirs_to_check.push(home.join(".bun").join("bin"));
        dirs_to_check.push(home.join(".volta").join("bin"));
        dirs_to_check.push(home.join(".npm-global").join("bin"));

        // Probe nvm-managed Node versions (newest version first).
        let nvm_versions = home.join(".nvm").join("versions").join("node");
        if let Ok(entries) = std::fs::read_dir(&nvm_versions) {
            let mut version_bins: Vec<PathBuf> = entries
                .flatten()
                .map(|e| e.path().join("bin"))
                .filter(|p| p.is_dir())
                .collect();
            version_bins.sort();
            version_bins.reverse();
            dirs_to_check.extend(version_bins);
        }
    }
    dirs_to_check.push(PathBuf::from("/opt/homebrew/bin"));
    dirs_to_check.push(PathBuf::from("/usr/local/bin"));
    dirs_to_check
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn loads_custom_agents_and_overrides_builtin() {
        let tmp = tempfile::tempdir().unwrap();
        let cfg = tmp.path().join("cli_agents.toml");
        std::fs::write(
            &cfg,
            r##"
[[agents]]
id = "internal-coder"
display_name = "Internal Coder"
command = "internal-coder"
default_args = ["--fast", "--worktree"]
accent_hex = "#34D399"
blocked_patterns = ["(?i)confirm tool"]

[[agents]]
id = "claude"
display_name = "Claude Code (Custom)"
command = "claude"
default_args = ["--model", "opus"]
"##,
        )
        .unwrap();

        let reg = CliAgentRegistry::load_with_config(Some(&cfg));
        let custom = reg.find_by_id("internal-coder").expect("custom agent");
        assert_eq!(custom.display_name, "Internal Coder");
        assert_eq!(
            custom.build_launch_command(Some("fix bug #42")),
            "internal-coder --fast --worktree 'fix bug #42'"
        );

        let overridden = reg.find_by_id("claude").expect("claude");
        assert_eq!(overridden.display_name, "Claude Code (Custom)");
        assert_eq!(overridden.default_args, vec!["--model", "opus"]);

        assert!(
            reg.match_command_line("/usr/local/bin/internal-coder --help")
                .is_some()
        );
    }
}
