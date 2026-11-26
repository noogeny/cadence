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
    pub started_at: DateTime<Utc>,
    pub updated_at: DateTime<Utc>,
    pub unread_attention: bool,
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
                CockpitFilter::Working => s.status.is_working(),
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
            started_at: now,
            updated_at: now,
            unread_attention: false,
        }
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
