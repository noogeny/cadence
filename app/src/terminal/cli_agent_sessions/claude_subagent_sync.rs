use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use chrono::{DateTime, Utc};
use serde::Deserialize;

use super::CLIAgentSubagent;

/// If a Claude Code subagent has no explicit `finished: true` flag, consider it actively
/// running if its transcript file was modified within this window.
const RECENT_ACTIVITY_WINDOW: Duration = Duration::from_secs(90);

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ClaudeSubagentMeta {
    #[serde(default)]
    agent_type: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    spawn_depth: Option<u8>,
    #[serde(default)]
    finished: Option<bool>,
}

/// Converts a working directory path to Claude Code's project directory slug under
/// `~/.claude/projects/<slug>/` (replacing `/`, `\`, and `_` with `-`).
pub fn claude_project_slug(cwd: &str) -> String {
    let trimmed = cwd.trim().trim_end_matches(['/', '\\']);
    trimmed
        .chars()
        .map(|c| match c {
            '/' | '\\' | '_' => '-',
            other => other,
        })
        .collect()
}

/// Returns the subagents directory for a Claude Code session, if present on disk.
pub fn subagents_dir_for_session(cwd: &str, session_id: &str) -> Option<PathBuf> {
    let home = dirs::home_dir()?;
    let slug = claude_project_slug(cwd);
    if slug.is_empty() || session_id.trim().is_empty() {
        return None;
    }
    let dir = home
        .join(".claude")
        .join("projects")
        .join(slug)
        .join(session_id.trim())
        .join("subagents");
    dir.is_dir().then_some(dir)
}

/// Snapshot of a Claude Code session's local title/summary and child subagents (read-only).
#[derive(Debug, Clone, Default)]
pub struct ClaudeSessionSnapshot {
    pub title: Option<String>,
    pub subagents: Vec<CLIAgentSubagent>,
}

/// Scans a Claude Code session's local transcript title (`summary`/`custom-title`) and
/// `subagents/` directory (strictly read-only).
pub fn scan_session_snapshot(
    cwd: Option<&str>,
    session_id: Option<&str>,
    limit: usize,
) -> ClaudeSessionSnapshot {
    let (Some(cwd), Some(session_id)) = (cwd, session_id) else {
        return ClaudeSessionSnapshot::default();
    };
    let title = read_claude_session_title(cwd, session_id);
    let subagents = subagents_dir_for_session(cwd, session_id)
        .map(|dir| scan_subagents_in_dir(&dir, SystemTime::now(), limit))
        .unwrap_or_default();
    ClaudeSessionSnapshot { title, subagents }
}

fn read_claude_session_title(cwd: &str, session_id: &str) -> Option<String> {
    let home = dirs::home_dir()?;
    let slug = claude_project_slug(cwd);
    let sid = session_id.trim();
    if slug.is_empty() || sid.is_empty() {
        return None;
    }
    let jsonl_path = home
        .join(".claude")
        .join("projects")
        .join(slug)
        .join(format!("{sid}.jsonl"));
    let content = std::fs::read_to_string(jsonl_path).ok()?;

    // Prefer the latest explicit custom-title or summary line written by Claude Code.
    for line in content.lines().rev() {
        if !line.contains("\"summary\"") && !line.contains("\"custom-title\"") {
            continue;
        }
        let Ok(val) = serde_json::from_str::<serde_json::Value>(line) else {
            continue;
        };
        let kind = val.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let candidate = match kind {
            "custom-title" => val.get("customTitle").and_then(|v| v.as_str()),
            "summary" => val.get("summary").and_then(|v| v.as_str()),
            _ => None,
        };
        if let Some(title) = candidate.map(str::trim).filter(|s| !s.is_empty()) {
            return Some(title.to_owned());
        }
    }
    None
}

/// Pure directory scanner for unit testing and production use.
pub fn scan_subagents_in_dir(dir: &Path, now: SystemTime, limit: usize) -> Vec<CLIAgentSubagent> {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return Vec::new();
    };

    let mut subagents: Vec<(bool, Option<SystemTime>, CLIAgentSubagent)> = Vec::new();

    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let Some(agent_id) = file_name
            .strip_prefix("agent-")
            .and_then(|rest| rest.strip_suffix(".meta.json"))
        else {
            continue;
        };
        if agent_id.is_empty() {
            continue;
        }

        let Ok(raw) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(meta) = serde_json::from_str::<ClaudeSubagentMeta>(&raw) else {
            continue;
        };

        let jsonl_path = dir.join(format!("agent-{agent_id}.jsonl"));
        let mtime = std::fs::metadata(&jsonl_path)
            .or_else(|_| std::fs::metadata(&path))
            .ok()
            .and_then(|m| m.modified().ok());

        let is_running = match meta.finished {
            Some(true) => false,
            Some(false) => true,
            None => mtime
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|age| age <= RECENT_ACTIVITY_WINDOW),
        };

        let name = meta
            .agent_type
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("subagent")
            .to_owned();
        let title = meta
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let depth = meta.spawn_depth.unwrap_or(1).max(1);
        let updated_at = mtime.map(DateTime::<Utc>::from);

        subagents.push((
            is_running,
            mtime,
            CLIAgentSubagent {
                id: agent_id.to_owned(),
                name,
                title,
                is_running,
                depth,
                updated_at,
            },
        ));
    }

    subagents.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| a.2.id.cmp(&b.2.id))
    });

    subagents
        .into_iter()
        .take(limit)
        .map(|(_, _, item)| item)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn converts_cwd_to_claude_project_slug() {
        assert_eq!(
            claude_project_slug("/Users/dev/lark_workspace/code_repos/idgenerator_meta/"),
            "-Users-dev-lark-workspace-code-repos-idgenerator-meta"
        );
    }

    #[test]
    fn scans_meta_json_files_and_prioritizes_running_subagents() {
        let tmp = tempfile::tempdir().unwrap();
        std::fs::write(
            tmp.path().join("agent-done1.meta.json"),
            r#"{"agentType":"web-fetch","description":"Verify docs","spawnDepth":1,"finished":true}"#,
        )
        .unwrap();
        std::fs::write(
            tmp.path().join("agent-run1.meta.json"),
            r#"{"agentType":"Explore","description":"Scan auth routes","spawnDepth":1,"finished":false}"#,
        )
        .unwrap();

        let results = scan_subagents_in_dir(tmp.path(), SystemTime::now(), 10);
        assert_eq!(results.len(), 2);
        assert_eq!(results[0].id, "run1");
        assert!(results[0].is_running);
        assert_eq!(results[0].name, "Explore");
        assert_eq!(results[0].title.as_deref(), Some("Scan auth routes"));

        assert_eq!(results[1].id, "done1");
        assert!(!results[1].is_running);
        assert_eq!(results[1].name, "web-fetch");
    }
}
