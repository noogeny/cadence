use std::collections::HashMap;
use std::path::PathBuf;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

/// Why a local CLI agent session is blocked waiting on the developer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum BlockedReason {
    PermissionRequest,
    QuestionAsked,
    NeedsInput,
}

impl BlockedReason {
    pub fn label(self) -> &'static str {
        match self {
            Self::PermissionRequest => "Approval Needed",
            Self::QuestionAsked => "Question Asked",
            Self::NeedsInput => "Needs Input",
        }
    }
}

/// Lifecycle state of a tracked local CLI agent session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum CockpitSessionStatus {
    Blocked {
        reason: BlockedReason,
        message: Option<String>,
    },
    Failed {
        message: Option<String>,
    },
    Working,
    Done,
    Cancelled,
    Idle,
}

impl CockpitSessionStatus {
    pub fn needs_attention(&self) -> bool {
        matches!(self, Self::Blocked { .. } | Self::Failed { .. })
    }

    pub fn is_working(&self) -> bool {
        matches!(self, Self::Working)
    }

    pub fn is_done(&self) -> bool {
        matches!(self, Self::Done | Self::Cancelled)
    }

    /// Lower number = higher priority in the cockpit list.
    pub fn sort_priority(&self) -> u8 {
        match self {
            Self::Blocked { .. } => 0,
            Self::Failed { .. } => 1,
            Self::Working => 2,
            Self::Done => 3,
            Self::Cancelled => 4,
            Self::Idle => 5,
        }
    }

    pub fn badge_label(&self) -> &'static str {
        match self {
            Self::Blocked { reason, .. } => reason.label(),
            Self::Failed { .. } => "Failed",
            Self::Working => "Running",
            Self::Done => "Done",
            Self::Cancelled => "Cancelled",
            Self::Idle => "Idle",
        }
    }
}

/// Filter tabs for the Local Multi-CLI Agent Cockpit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CockpitFilter {
    #[default]
    All,
    NeedsAttention,
    Working,
    Done,
}

/// A child/subagent spawned by a parent CLI agent session (e.g. `agy` subagents or Claude Code subagents).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SubagentInfo {
    pub id: String,
    /// Role or agent type (e.g. "research", "web-fetch", "Explore").
    pub name: String,
    /// Optional task title or description.
    pub title: Option<String>,
    pub status: CockpitSessionStatus,
    /// Nesting depth beneath the root session (1 = direct child).
    pub depth: u8,
    pub updated_at: Option<DateTime<Utc>>,
}

/// Live session record for one local CLI agent running in a terminal pane.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CockpitSession {
    /// Stable identifier (typically the terminal view EntityId serialized or UUID).
    pub id: String,
    pub agent_id: String,
    pub agent_name: String,
    pub status: CockpitSessionStatus,
    pub cwd: Option<PathBuf>,
    pub repo_root: Option<PathBuf>,
    pub repo_name: Option<String>,
    pub branch: Option<String>,
    pub is_worktree: bool,
    pub dirty_files: usize,
    pub tool_name: Option<String>,
    pub summary: Option<String>,
    #[serde(default)]
    pub subagents: Vec<SubagentInfo>,
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub unread_attention: bool,
}

impl CockpitSession {
    /// Canonical project/directory grouping key.
    /// Sessions inside the same Git repository (including its worktrees) share `repo_root`.
    pub fn project_group_key(&self) -> String {
        if let Some(root) = self.repo_root.as_deref() {
            return normalize_dir_key(root);
        }
        if let Some(cwd) = self.cwd.as_deref() {
            return normalize_dir_key(cwd);
        }
        if let Some(name) = self.repo_name.as_deref().filter(|n| !n.trim().is_empty()) {
            return format!("name:{}", name.trim());
        }
        "ungrouped".to_string()
    }

    /// Human-readable project label for group headers.
    pub fn project_display_name(&self) -> String {
        if let Some(root) = self.repo_root.as_deref()
            && let Some(name) = root.file_name().map(|n| n.to_string_lossy().to_string())
            && !name.is_empty()
        {
            return name;
        }
        if let Some(name) = self.repo_name.as_deref().filter(|n| !n.trim().is_empty()) {
            return name.trim().to_string();
        }
        if let Some(cwd) = self.cwd.as_deref()
            && let Some(name) = cwd.file_name().map(|n| n.to_string_lossy().to_string())
            && !name.is_empty()
        {
            return name;
        }
        "Other".to_string()
    }

    /// Number of currently active (Working or Blocked) subagents under this session.
    pub fn active_subagent_count(&self) -> usize {
        self.subagents
            .iter()
            .filter(|sub| sub.status.is_working() || sub.status.needs_attention())
            .count()
    }
}

fn normalize_dir_key(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy();
    let trimmed = raw.trim_end_matches('/');
    if trimmed.is_empty() {
        "/".to_string()
    } else {
        trimmed.to_string()
    }
}

/// Sessions grouped by project/repository directory for the cockpit panel.
#[derive(Debug, Clone)]
pub struct CockpitProjectGroup<'a> {
    pub key: String,
    pub display_name: String,
    pub path: Option<PathBuf>,
    pub sessions: Vec<&'a CockpitSession>,
    pub needs_attention: usize,
    pub working: usize,
    pub done: usize,
    pub active_subagents: usize,
}

/// Aggregate counters for cockpit header pills and OS badge indicators.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CockpitSummary {
    pub total: usize,
    pub working: usize,
    pub needs_attention: usize,
    pub failed: usize,
    pub done: usize,
    pub worktree_sessions: usize,
    pub active_subagents: usize,
}

/// In-memory store managing all active local CLI agent sessions across windows/tabs.
#[derive(Debug, Default, Clone)]
pub struct CockpitStore {
    sessions: HashMap<String, CockpitSession>,
}

impl CockpitStore {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn upsert(&mut self, mut session: CockpitSession) {
        if let Some(prev) = self.sessions.get(&session.id) {
            session.started_at = prev.started_at;
            if session.status.needs_attention() && !prev.status.needs_attention() {
                session.unread_attention = true;
            }
        } else if session.status.needs_attention() {
            session.unread_attention = true;
        }
        self.sessions.insert(session.id.clone(), session);
    }

    pub fn remove(&mut self, id: &str) -> Option<CockpitSession> {
        self.sessions.remove(id)
    }

    pub fn mark_read(&mut self, id: &str) -> bool {
        if let Some(session) = self.sessions.get_mut(id)
            && session.unread_attention
        {
            session.unread_attention = false;
            return true;
        }
        false
    }

    pub fn get(&self, id: &str) -> Option<&CockpitSession> {
        self.sessions.get(id)
    }

    pub fn summary(&self) -> CockpitSummary {
        let mut s = CockpitSummary::default();
        for item in self.sessions.values() {
            s.total += 1;
            if item.is_worktree {
                s.worktree_sessions += 1;
            }
            s.active_subagents += item.active_subagent_count();
            match item.status {
                CockpitSessionStatus::Blocked { .. } => s.needs_attention += 1,
                CockpitSessionStatus::Failed { .. } => {
                    s.needs_attention += 1;
                    s.failed += 1;
                }
                CockpitSessionStatus::Working => s.working += 1,
                CockpitSessionStatus::Done | CockpitSessionStatus::Cancelled => s.done += 1,
                CockpitSessionStatus::Idle => {}
            }
        }
        s
    }

    /// Returns sessions filtered and sorted with `Needs Attention` pinned at top.
    pub fn filtered_sessions(
        &self,
        filter: CockpitFilter,
        agent_id_filter: Option<&str>,
        repo_filter: Option<&str>,
        search_query: &str,
    ) -> Vec<&CockpitSession> {
        let query = search_query.trim().to_ascii_lowercase();
        let mut list: Vec<&CockpitSession> = self
            .sessions
            .values()
            .filter(|s| match filter {
                CockpitFilter::All => true,
                CockpitFilter::NeedsAttention => s.status.needs_attention(),
                CockpitFilter::Working => {
                    s.status.is_working() || s.subagents.iter().any(|sub| sub.status.is_working())
                }
                CockpitFilter::Done => s.status.is_done(),
            })
            .filter(|s| {
                agent_id_filter
                    .is_none_or(|agent| s.agent_id.eq_ignore_ascii_case(agent))
            })
            .filter(|s| {
                repo_filter.is_none_or(|repo| {
                    s.repo_name
                        .as_deref()
                        .is_some_and(|r| r.eq_ignore_ascii_case(repo))
                })
            })
            .filter(|s| {
                if query.is_empty() {
                    return true;
                }
                s.agent_name.to_ascii_lowercase().contains(&query)
                    || s.repo_name
                        .as_deref()
                        .is_some_and(|r| r.to_ascii_lowercase().contains(&query))
                    || s.branch
                        .as_deref()
                        .is_some_and(|b| b.to_ascii_lowercase().contains(&query))
                    || s.summary
                        .as_deref()
                        .is_some_and(|m| m.to_ascii_lowercase().contains(&query))
                    || s.tool_name
                        .as_deref()
                        .is_some_and(|t| t.to_ascii_lowercase().contains(&query))
                    || s.subagents.iter().any(|sub| {
                        sub.name.to_ascii_lowercase().contains(&query)
                            || sub
                                .title
                                .as_deref()
                                .is_some_and(|t| t.to_ascii_lowercase().contains(&query))
                    })
            })
            .collect();

        list.sort_by(|a, b| {
            a.status
                .sort_priority()
                .cmp(&b.status.sort_priority())
                .then_with(|| b.updated_at.cmp(&a.updated_at))
                .then_with(|| a.id.cmp(&b.id))
        });
        list
    }

    /// Returns filtered sessions grouped by canonical project/repository directory.
    ///
    /// Groups with blocked/failed sessions sort first, followed by groups with working sessions,
    /// then by most recently updated session.
    pub fn grouped_sessions(
        &self,
        filter: CockpitFilter,
        agent_id_filter: Option<&str>,
        repo_filter: Option<&str>,
        search_query: &str,
    ) -> Vec<CockpitProjectGroup<'_>> {
        let sessions = self.filtered_sessions(filter, agent_id_filter, repo_filter, search_query);
        let mut by_key: HashMap<String, CockpitProjectGroup<'_>> = HashMap::new();

        for session in sessions {
            let key = session.project_group_key();
            let entry = by_key.entry(key.clone()).or_insert_with(|| {
                let path = session.repo_root.clone().or_else(|| session.cwd.clone());
                CockpitProjectGroup {
                    key,
                    display_name: session.project_display_name(),
                    path,
                    sessions: Vec::new(),
                    needs_attention: 0,
                    working: 0,
                    done: 0,
                    active_subagents: 0,
                }
            });
            if session.status.needs_attention() {
                entry.needs_attention += 1;
            } else if session.status.is_working() {
                entry.working += 1;
            } else if session.status.is_done() {
                entry.done += 1;
            }
            entry.active_subagents += session.active_subagent_count();
            entry.sessions.push(session);
        }

        let mut groups: Vec<CockpitProjectGroup<'_>> = by_key.into_values().collect();
        groups.sort_by(|a, b| {
            let a_prio = if a.needs_attention > 0 {
                0u8
            } else if a.working > 0 || a.active_subagents > 0 {
                1u8
            } else {
                2u8
            };
            let b_prio = if b.needs_attention > 0 {
                0u8
            } else if b.working > 0 || b.active_subagents > 0 {
                1u8
            } else {
                2u8
            };
            let a_latest = a.sessions.iter().map(|s| s.updated_at).max();
            let b_latest = b.sessions.iter().map(|s| s.updated_at).max();
            a_prio
                .cmp(&b_prio)
                .then_with(|| b_latest.cmp(&a_latest))
                .then_with(|| a.display_name.cmp(&b.display_name))
        });
        groups
    }

    /// Picks the next session needing user attention (round-robin past `current_id`).
    pub fn next_attention_session(&self, current_id: Option<&str>) -> Option<&CockpitSession> {
        let attention = self.filtered_sessions(CockpitFilter::NeedsAttention, None, None, "");
        if attention.is_empty() {
            return None;
        }
        if let Some(cur) = current_id
            && let Some(idx) = attention.iter().position(|s| s.id == cur)
        {
            return Some(attention[(idx + 1) % attention.len()]);
        }
        attention.first().copied()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_session(id: &str, agent: &str, status: CockpitSessionStatus) -> CockpitSession {
        let now = Utc::now();
        CockpitSession {
            id: id.to_string(),
            agent_id: agent.to_string(),
            agent_name: agent.to_string(),
            status,
            cwd: Some(PathBuf::from("/tmp/repo")),
            repo_root: Some(PathBuf::from("/tmp/repo")),
            repo_name: Some("repo".to_string()),
            branch: Some(format!("feat/{id}")),
            is_worktree: true,
            dirty_files: 2,
            tool_name: None,
            summary: Some(format!("working on {id}")),
            subagents: Vec::new(),
            started_at: now,
            updated_at: now,
            unread_attention: false,
        }
    }

    #[test]
    fn groups_sessions_by_project_directory_and_tracks_subagents() {
        let mut store = CockpitStore::new();

        let mut alpha_main = mk_session("a1", "agy", CockpitSessionStatus::Working);
        alpha_main.cwd = Some(PathBuf::from("/work/alpha"));
        alpha_main.repo_root = Some(PathBuf::from("/work/alpha"));
        alpha_main.repo_name = Some("alpha".to_string());
        alpha_main.subagents = vec![
            SubagentInfo {
                id: "sub-1".to_string(),
                name: "research".to_string(),
                title: Some("Inspect auth flow".to_string()),
                status: CockpitSessionStatus::Working,
                depth: 1,
                updated_at: None,
            },
            SubagentInfo {
                id: "sub-2".to_string(),
                name: "web-fetch".to_string(),
                title: Some("Check docs".to_string()),
                status: CockpitSessionStatus::Done,
                depth: 1,
                updated_at: None,
            },
        ];

        // A worktree belonging to the same `alpha` repo shares `repo_root`.
        let mut alpha_wt = mk_session("a2", "claude", CockpitSessionStatus::Done);
        alpha_wt.cwd = Some(PathBuf::from("/work/.worktrees/alpha-fix"));
        alpha_wt.repo_root = Some(PathBuf::from("/work/alpha"));
        alpha_wt.repo_name = Some("alpha".to_string());

        let mut beta = mk_session(
            "b1",
            "codex",
            CockpitSessionStatus::Blocked {
                reason: BlockedReason::PermissionRequest,
                message: Some("Approve git push?".to_string()),
            },
        );
        beta.cwd = Some(PathBuf::from("/work/beta"));
        beta.repo_root = Some(PathBuf::from("/work/beta"));
        beta.repo_name = Some("beta".to_string());

        store.upsert(alpha_main);
        store.upsert(alpha_wt);
        store.upsert(beta);

        let summary = store.summary();
        assert_eq!(summary.active_subagents, 1);

        let groups = store.grouped_sessions(CockpitFilter::All, None, None, "");
        assert_eq!(groups.len(), 2);
        // Blocked project (`beta`) must sort ahead of working project (`alpha`).
        assert_eq!(groups[0].display_name, "beta");
        assert_eq!(groups[0].needs_attention, 1);
        assert_eq!(groups[1].display_name, "alpha");
        assert_eq!(groups[1].sessions.len(), 2);
        assert_eq!(groups[1].working, 1);
        assert_eq!(groups[1].done, 1);
        assert_eq!(groups[1].active_subagents, 1);

        // Search should also match subagent titles.
        let sub_match = store.filtered_sessions(CockpitFilter::All, None, None, "auth flow");
        assert_eq!(sub_match.len(), 1);
        assert_eq!(sub_match[0].id, "a1");
    }

    #[test]
    fn prioritizes_blocked_sessions_and_cycles_next_attention() {
        let mut store = CockpitStore::new();
        store.upsert(mk_session("s1", "claude", CockpitSessionStatus::Working));
        store.upsert(mk_session(
            "s2",
            "codex",
            CockpitSessionStatus::Blocked {
                reason: BlockedReason::PermissionRequest,
                message: Some("Run cargo test?".to_string()),
            },
        ));
        store.upsert(mk_session(
            "s3",
            "gemini",
            CockpitSessionStatus::Failed {
                message: Some("exit 1".to_string()),
            },
        ));
        store.upsert(mk_session("s4", "opencode", CockpitSessionStatus::Done));

        let ordered = store.filtered_sessions(CockpitFilter::All, None, None, "");
        assert_eq!(
            ordered.iter().map(|s| s.id.as_str()).collect::<Vec<_>>(),
            vec!["s2", "s3", "s1", "s4"]
        );

        let summary = store.summary();
        assert_eq!(summary.total, 4);
        assert_eq!(summary.needs_attention, 2);
        assert_eq!(summary.working, 1);
        assert_eq!(summary.done, 1);
        assert_eq!(summary.worktree_sessions, 4);

        let first = store.next_attention_session(None).unwrap();
        assert_eq!(first.id, "s2");
        let second = store.next_attention_session(Some("s2")).unwrap();
        assert_eq!(second.id, "s3");
        let wrap = store.next_attention_session(Some("s3")).unwrap();
        assert_eq!(wrap.id, "s2");
    }
}
