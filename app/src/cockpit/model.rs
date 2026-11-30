use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use chrono::Utc;
use local_agent_cockpit::{
    BlockedReason, CliAgentRegistry, CliAgentSpec, CockpitFilter, CockpitProjectGroup,
    CockpitSession, CockpitSessionStatus, CockpitStore, CockpitSummary, DetectedOutputState,
    SubagentInfo, WorktreeInfo, classify_output_lines, discover_common_repo_root,
    discover_repo_root, list_worktrees,
};
use warpui::{Entity, EntityId, ModelContext, SingletonEntity};

use crate::terminal::CLIAgent;
use crate::terminal::cli_agent_sessions::{
    BlockedSource, CLIAgentSession, CLIAgentSessionStatus, CLIAgentSessionsModel,
    CLIAgentSessionsModelEvent, CLIAgentSubagent,
};

#[derive(Debug, Clone)]
pub enum LocalCockpitModelEvent {
    Changed,
}

/// Lightweight snapshot of an open Workspace tab (plain Terminal or CLI Agent)
/// synced into the unified left sidebar.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceTabSnapshot {
    pub terminal_view_id: EntityId,
    pub title: String,
    pub custom_title: Option<String>,
    pub cwd: Option<PathBuf>,
    pub git_branch: Option<String>,
    pub is_active: bool,
}

/// Sentinel `agent_id` used for plain Terminal tabs in the unified sidebar.
pub const TERMINAL_SESSION_AGENT_ID: &str = "terminal";

/// Singleton model backing the Local Multi-CLI Agent Cockpit & Unified Sessions Sidebar.
pub struct LocalCockpitModel {
    store: CockpitStore,
    registry: CliAgentRegistry,
    workspace_tabs: Vec<WorkspaceTabSnapshot>,
    active_terminal_view_id: Option<EntityId>,
    active_directory: Option<PathBuf>,
    active_repo_root: Option<PathBuf>,
    active_worktrees: Vec<WorktreeInfo>,
    is_refreshing_worktrees: bool,
    worktree_error: Option<String>,
    last_jumped_attention_id: Option<String>,
    terminal_ids: HashMap<String, EntityId>,
    /// Per-directory cache of canonical common Git repository roots so main repos and
    /// their worktrees group together even across multiple active repositories.
    repo_root_cache: HashMap<PathBuf, Option<PathBuf>>,
    pending_repo_lookups: HashSet<PathBuf>,
}

impl Entity for LocalCockpitModel {
    type Event = LocalCockpitModelEvent;
}

impl SingletonEntity for LocalCockpitModel {}

impl LocalCockpitModel {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let registry = CliAgentRegistry::load_default();
        let mut model = Self {
            store: CockpitStore::new(),
            registry,
            workspace_tabs: Vec::new(),
            active_terminal_view_id: None,
            active_directory: None,
            active_repo_root: None,
            active_worktrees: Vec::new(),
            is_refreshing_worktrees: false,
            worktree_error: None,
            last_jumped_attention_id: None,
            terminal_ids: HashMap::new(),
            repo_root_cache: HashMap::new(),
            pending_repo_lookups: HashSet::new(),
        };

        // Hydrate any sessions that already exist at startup.
        let initial_sessions: Vec<(EntityId, CLIAgentSession)> = CLIAgentSessionsModel::as_ref(ctx)
            .sessions()
            .map(|(id, session)| (id, session.clone()))
            .collect();
        for (terminal_view_id, session) in initial_sessions {
            model.sync_cli_session(terminal_view_id, &session, ctx);
        }

        ctx.subscribe_to_model(&CLIAgentSessionsModel::handle(ctx), |me, _, event, ctx| {
            me.handle_cli_agent_sessions_event(event, ctx);
        });

        model
    }

    pub fn reload_registry(&mut self, ctx: &mut ModelContext<Self>) {
        self.registry = CliAgentRegistry::load_default();
        ctx.emit(LocalCockpitModelEvent::Changed);
    }

    pub fn registry(&self) -> &CliAgentRegistry {
        &self.registry
    }

    pub fn ordered_agents(&self) -> Vec<&CliAgentSpec> {
        self.registry.ordered_for_launcher()
    }

    pub fn installed_agents(&self) -> Vec<&CliAgentSpec> {
        self.registry.installed()
    }

    pub fn all_agents(&self) -> &[CliAgentSpec] {
        self.registry.all()
    }

    pub fn summary(&self) -> CockpitSummary {
        self.store.summary()
    }

    pub fn sorted_sessions(&self, filter: CockpitFilter, search: &str) -> Vec<&CockpitSession> {
        self.store.filtered_sessions(filter, None, None, search)
    }

    pub fn grouped_sessions(
        &self,
        filter: CockpitFilter,
        search: &str,
    ) -> Vec<CockpitProjectGroup<'_>> {
        self.store.grouped_sessions(filter, None, None, search)
    }

    /// True while any parent session or child subagent is actively Working or Needs Attention,
    /// allowing the cockpit UI to run its lightweight status animation timer only when needed.
    pub fn has_active_animations(&self) -> bool {
        let summary = self.store.summary();
        summary.working > 0 || summary.needs_attention > 0 || summary.active_subagents > 0
    }

    pub fn active_terminal_view_id(&self) -> Option<EntityId> {
        self.active_terminal_view_id
    }

    /// Returns the live working directory string for a given terminal view from workspace tab state.
    pub fn cwd_for_terminal(&self, terminal_view_id: EntityId) -> Option<String> {
        self.workspace_tabs
            .iter()
            .find(|t| t.terminal_view_id == terminal_view_id)
            .and_then(|t| t.cwd.as_ref())
            .map(|p| p.to_string_lossy().into_owned())
    }

    pub fn active_directory(&self) -> Option<&Path> {
        self.active_directory.as_deref()
    }

    /// Synchronizes all open Workspace tabs (both CLI Agents and plain Terminals) plus the
    /// active tab selection into the unified sidebar store.
    pub fn sync_workspace_tabs(
        &mut self,
        tabs: Vec<WorkspaceTabSnapshot>,
        ctx: &mut ModelContext<Self>,
    ) {
        if self.workspace_tabs == tabs {
            return;
        }

        let next_active_id = tabs
            .iter()
            .find(|t| t.is_active)
            .map(|t| t.terminal_view_id);
        let next_active_dir = tabs
            .iter()
            .find(|t| t.is_active)
            .and_then(|t| t.cwd.clone());

        self.active_terminal_view_id = next_active_id;
        self.workspace_tabs = tabs.clone();

        if let Some(dir) = next_active_dir {
            self.set_active_directory(dir, ctx);
        }

        let live_tab_ids: HashSet<EntityId> = tabs.iter().map(|t| t.terminal_view_id).collect();

        // Remove plain terminal entries (or closed CLI sessions) whose tabs are gone.
        let stale_keys: Vec<String> = self
            .terminal_ids
            .iter()
            .filter_map(|(key, tid)| {
                if !live_tab_ids.contains(tid)
                    && CLIAgentSessionsModel::as_ref(ctx).session(*tid).is_none()
                {
                    Some(key.clone())
                } else {
                    None
                }
            })
            .collect();
        for key in stale_keys {
            self.store.remove(&key);
            self.terminal_ids.remove(&key);
        }

        for tab in &tabs {
            let cli_session = CLIAgentSessionsModel::as_ref(ctx)
                .session(tab.terminal_view_id)
                .cloned();
            if let Some(cli) = cli_session {
                self.sync_cli_session(tab.terminal_view_id, &cli, ctx);
            } else {
                self.sync_plain_terminal_tab(tab, ctx);
            }
        }

        ctx.emit(LocalCockpitModelEvent::Changed);
    }

    fn sync_plain_terminal_tab(
        &mut self,
        tab: &WorkspaceTabSnapshot,
        ctx: &mut ModelContext<Self>,
    ) {
        let session_key = session_key_for_terminal(tab.terminal_view_id);
        let now = Utc::now();
        let started_at = self
            .store
            .get(&session_key)
            .map(|existing| existing.started_at)
            .unwrap_or(now);

        let cwd = tab.cwd.clone();
        let cached_repo_root = cwd
            .as_ref()
            .and_then(|dir| self.repo_root_cache.get(dir).cloned())
            .flatten();

        if let Some(dir) = cwd.clone() {
            self.ensure_repo_root_for_cwd(dir, ctx);
        }

        let repo_name = cached_repo_root
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                cwd.as_deref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
            });

        let summary = Some(clean_terminal_tab_title(
            tab.custom_title.as_deref(),
            &tab.title,
            cwd.as_deref(),
        ));

        let mut cockpit_session = CockpitSession {
            id: session_key.clone(),
            agent_id: TERMINAL_SESSION_AGENT_ID.to_string(),
            agent_name: "Terminal".to_string(),
            status: CockpitSessionStatus::Idle,
            cwd,
            repo_root: cached_repo_root,
            repo_name,
            branch: tab.git_branch.clone(),
            is_worktree: false,
            dirty_files: 0,
            tool_name: None,
            summary,
            subagents: Vec::new(),
            started_at,
            updated_at: started_at,
            unread_attention: false,
        };

        self.apply_worktree_metadata(&mut cockpit_session);
        self.terminal_ids.insert(session_key, tab.terminal_view_id);
        self.store.upsert(cockpit_session);
    }

    pub fn active_repo_root(&self) -> Option<&Path> {
        self.active_repo_root.as_deref()
    }

    pub fn active_worktrees(&self) -> &[WorktreeInfo] {
        &self.active_worktrees
    }

    pub fn is_refreshing_worktrees(&self) -> bool {
        self.is_refreshing_worktrees
    }

    pub fn worktree_error(&self) -> Option<&str> {
        self.worktree_error.as_deref()
    }

    pub fn terminal_id_for_session(&self, session_id: &str) -> Option<EntityId> {
        self.terminal_ids.get(session_id).copied()
    }

    /// Returns the next blocked/failed session's terminal view ID in round-robin order.
    pub fn next_attention_terminal_id(&mut self) -> Option<EntityId> {
        let next_id = self
            .store
            .next_attention_session(self.last_jumped_attention_id.as_deref())
            .map(|s| s.id.clone())?;
        self.last_jumped_attention_id = Some(next_id.clone());
        self.store.mark_read(&next_id);
        self.terminal_ids.get(&next_id).copied()
    }

    /// Updates the active working directory (e.g. from the focused terminal tab) and refreshes
    /// Git worktrees asynchronously if the directory changed.
    pub fn set_active_directory(&mut self, dir: PathBuf, ctx: &mut ModelContext<Self>) {
        if self.active_directory.as_ref() == Some(&dir) {
            return;
        }
        self.active_directory = Some(dir);
        self.refresh_worktrees(ctx);
    }

    /// Refreshes local git worktrees for the active directory off the UI thread.
    pub fn refresh_worktrees(&mut self, ctx: &mut ModelContext<Self>) {
        let Some(dir) = self
            .active_directory
            .clone()
            .or_else(|| self.active_repo_root.clone())
        else {
            self.active_repo_root = None;
            self.active_worktrees.clear();
            self.worktree_error = None;
            self.is_refreshing_worktrees = false;
            ctx.emit(LocalCockpitModelEvent::Changed);
            return;
        };

        self.is_refreshing_worktrees = true;
        ctx.emit(LocalCockpitModelEvent::Changed);

        let _ = ctx.spawn(
            async move {
                blocking::unblock(
                    move || -> (Option<PathBuf>, Result<Vec<WorktreeInfo>, String>) {
                        let Ok(repo_root) = discover_repo_root(&dir) else {
                            return (None, Ok(Vec::new()));
                        };
                        match list_worktrees(&repo_root) {
                            Ok(worktrees) => (Some(repo_root), Ok(worktrees)),
                            Err(err) => (Some(repo_root), Err(err.to_string())),
                        }
                    },
                )
                .await
            },
            |me, (repo_root, result), ctx| {
                me.is_refreshing_worktrees = false;
                me.active_repo_root = repo_root;
                match result {
                    Ok(worktrees) => {
                        me.active_worktrees = worktrees;
                        me.worktree_error = None;
                        me.enrich_sessions_from_worktrees();
                    }
                    Err(err) => {
                        me.worktree_error = Some(err);
                    }
                }
                ctx.emit(LocalCockpitModelEvent::Changed);
            },
        );
    }

    /// Applies regex-based PTY heuristics for custom CLI agents that do not emit structured
    /// OSC 777 plugin notifications.
    #[allow(dead_code)]
    pub fn observe_custom_terminal_output(
        &mut self,
        terminal_view_id: EntityId,
        agent_id: &str,
        cwd: Option<PathBuf>,
        recent_lines: &[String],
        ctx: &mut ModelContext<Self>,
    ) {
        let session_key = session_key_for_terminal(terminal_view_id);
        let spec = self.registry.find_by_id(agent_id);
        let line_refs: Vec<&str> = recent_lines.iter().map(String::as_str).collect();
        let detected = classify_output_lines(&line_refs, spec);
        let now = Utc::now();

        let existing = self.store.get(&session_key).cloned();
        let mut session = existing.unwrap_or_else(|| CockpitSession {
            id: session_key.clone(),
            agent_id: agent_id.to_string(),
            agent_name: spec
                .map(|s| s.display_name.clone())
                .unwrap_or_else(|| agent_id.to_string()),
            status: CockpitSessionStatus::Idle,
            cwd: cwd.clone(),
            repo_root: None,
            repo_name: None,
            branch: None,
            is_worktree: false,
            dirty_files: 0,
            tool_name: None,
            summary: None,
            subagents: Vec::new(),
            started_at: now,
            updated_at: now,
            unread_attention: false,
        });

        if let Some(new_cwd) = cwd {
            session.cwd = Some(new_cwd);
        }
        match detected {
            DetectedOutputState::Blocked {
                reason,
                matched_line,
            } => {
                session.status = CockpitSessionStatus::Blocked {
                    reason,
                    message: Some(matched_line),
                };
            }
            DetectedOutputState::Working { matched_line } => {
                session.status = CockpitSessionStatus::Working;
                session.summary = Some(matched_line);
            }
            DetectedOutputState::Done { matched_line } => {
                session.status = CockpitSessionStatus::Done;
                session.summary = Some(matched_line);
            }
            DetectedOutputState::Unknown => {}
        }
        session.updated_at = now;
        self.apply_worktree_metadata(&mut session);
        self.terminal_ids
            .insert(session_key.clone(), terminal_view_id);
        self.store.upsert(session);
        ctx.emit(LocalCockpitModelEvent::Changed);
    }

    fn handle_cli_agent_sessions_event(
        &mut self,
        event: &CLIAgentSessionsModelEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        let terminal_view_id = event.terminal_view_id();
        match event {
            CLIAgentSessionsModelEvent::Ended { .. } => {
                if let Some(tab) = self
                    .workspace_tabs
                    .iter()
                    .find(|t| t.terminal_view_id == terminal_view_id)
                    .cloned()
                {
                    self.sync_plain_terminal_tab(&tab, ctx);
                } else {
                    let key = session_key_for_terminal(terminal_view_id);
                    self.store.remove(&key);
                    self.terminal_ids.remove(&key);
                }
                ctx.emit(LocalCockpitModelEvent::Changed);
            }
            CLIAgentSessionsModelEvent::Started { .. }
            | CLIAgentSessionsModelEvent::StatusChanged { .. }
            | CLIAgentSessionsModelEvent::SessionUpdated { .. }
            | CLIAgentSessionsModelEvent::InputSessionChanged { .. } => {
                if let Some(session) = CLIAgentSessionsModel::as_ref(ctx)
                    .session(terminal_view_id)
                    .cloned()
                {
                    self.sync_cli_session(terminal_view_id, &session, ctx);
                    ctx.emit(LocalCockpitModelEvent::Changed);
                }
            }
        }
    }

    fn sync_cli_session(
        &mut self,
        terminal_view_id: EntityId,
        cli_session: &CLIAgentSession,
        ctx: &mut ModelContext<Self>,
    ) {
        let session_key = session_key_for_terminal(terminal_view_id);
        let (agent_id, agent_name) = self.resolve_agent_identity(cli_session);
        let status = map_cli_status(&cli_session.status);
        let now = Utc::now();

        let started_at = self
            .store
            .get(&session_key)
            .map(|existing| existing.started_at)
            .unwrap_or(now);

        let matching_tab = self
            .workspace_tabs
            .iter()
            .find(|t| t.terminal_view_id == terminal_view_id)
            .cloned();

        let cwd = cli_session
            .session_context
            .cwd
            .as_deref()
            .filter(|s| !s.is_empty())
            .map(PathBuf::from)
            .or_else(|| matching_tab.as_ref().and_then(|t| t.cwd.clone()))
            .or_else(|| self.active_directory.clone());

        let cached_repo_root = cwd
            .as_ref()
            .and_then(|dir| self.repo_root_cache.get(dir).cloned())
            .flatten();

        if let Some(dir) = cwd.clone() {
            self.ensure_repo_root_for_cwd(dir, ctx);
        }

        let repo_name = cached_repo_root
            .as_deref()
            .and_then(|p| p.file_name())
            .map(|n| n.to_string_lossy().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                cli_session
                    .session_context
                    .project
                    .clone()
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                cwd.as_deref()
                    .and_then(|p| p.file_name())
                    .map(|n| n.to_string_lossy().to_string())
            });

        let summary = cli_session
            .session_context
            .title_like_text()
            .or_else(|| {
                cli_session
                    .session_context
                    .latest_user_prompt()
                    .and_then(|raw| {
                        #[cfg(not(target_family = "wasm"))]
                        {
                            crate::terminal::cli_agent_sessions::codex_subagent_sync::condense_prompt_to_title(&raw)
                        }
                        #[cfg(target_family = "wasm")]
                        {
                            Some(raw)
                        }
                    })
            })
            .or_else(|| {
                cli_session
                    .session_context
                    .tool_input_preview
                    .clone()
                    .filter(|s| !s.trim().is_empty())
            });

        let subagents: Vec<SubagentInfo> = cli_session
            .session_context
            .subagents
            .iter()
            .map(map_cli_subagent)
            .collect();

        let mut cockpit_session = CockpitSession {
            id: session_key.clone(),
            agent_id,
            agent_name,
            status,
            cwd,
            repo_root: cached_repo_root,
            repo_name,
            branch: matching_tab.as_ref().and_then(|t| t.git_branch.clone()),
            is_worktree: false,
            dirty_files: 0,
            tool_name: cli_session.session_context.tool_name.clone(),
            summary,
            subagents,
            started_at,
            updated_at: now,
            unread_attention: false,
        };

        self.apply_worktree_metadata(&mut cockpit_session);
        self.terminal_ids.insert(session_key, terminal_view_id);
        self.store.upsert(cockpit_session);
    }

    fn ensure_repo_root_for_cwd(&mut self, dir: PathBuf, ctx: &mut ModelContext<Self>) {
        if self.repo_root_cache.contains_key(&dir) || self.pending_repo_lookups.contains(&dir) {
            return;
        }
        self.pending_repo_lookups.insert(dir.clone());
        let lookup_dir = dir.clone();
        let _ =
            ctx.spawn(
                async move {
                    blocking::unblock(move || discover_common_repo_root(&lookup_dir).ok()).await
                },
                move |me, resolved_root, ctx| {
                    me.pending_repo_lookups.remove(&dir);
                    me.repo_root_cache
                        .insert(dir.clone(), resolved_root.clone());
                    let mut changed = false;
                    let keys: Vec<String> = me.terminal_ids.keys().cloned().collect();
                    for key in keys {
                        if let Some(mut session) = me.store.get(&key).cloned()
                            && session.cwd.as_ref() == Some(&dir)
                        {
                            session.repo_root = resolved_root.clone();
                            if let Some(name) = resolved_root
                                .as_deref()
                                .and_then(|p| p.file_name())
                                .map(|n| n.to_string_lossy().to_string())
                                .filter(|s| !s.is_empty())
                            {
                                session.repo_name = Some(name);
                            }
                            me.apply_worktree_metadata(&mut session);
                            me.store.upsert(session);
                            changed = true;
                        }
                    }
                    if changed {
                        ctx.emit(LocalCockpitModelEvent::Changed);
                    }
                },
            );
    }

    fn resolve_agent_identity(&self, cli_session: &CLIAgentSession) -> (String, String) {
        if let Some(prefix) = cli_session.custom_command_prefix.as_deref()
            && let Some(spec) = self.registry.match_command_line(prefix)
        {
            return (spec.id.clone(), spec.display_name.clone());
        }
        let id = cli_agent_to_registry_id(cli_session.agent);
        if let Some(spec) = self.registry.find_by_id(id) {
            return (spec.id.clone(), spec.display_name.clone());
        }
        (
            id.to_string(),
            cli_session.agent.telemetry_name().to_string(),
        )
    }

    fn enrich_sessions_from_worktrees(&mut self) {
        let keys: Vec<String> = self.terminal_ids.keys().cloned().collect();
        for key in keys {
            if let Some(mut session) = self.store.get(&key).cloned() {
                self.apply_worktree_metadata(&mut session);
                self.store.upsert(session);
            }
        }
    }

    fn apply_worktree_metadata(&self, session: &mut CockpitSession) {
        let Some(cwd) = session.cwd.as_deref() else {
            return;
        };
        if let Some(wt) = self
            .active_worktrees
            .iter()
            .filter(|wt| cwd.starts_with(&wt.path))
            .max_by_key(|wt| wt.path.as_os_str().len())
        {
            session.repo_root = self.active_repo_root.clone();
            session.branch = wt.branch.clone();
            session.is_worktree = !wt.is_main;
            session.dirty_files = wt.dirty_files();
            if session.repo_name.is_none()
                && let Some(name) = wt.path.file_name()
            {
                session.repo_name = Some(name.to_string_lossy().to_string());
            }
        }
    }
}

fn session_key_for_terminal(terminal_view_id: EntityId) -> String {
    format!("term-{terminal_view_id:?}")
}

fn cli_agent_to_registry_id(agent: CLIAgent) -> &'static str {
    match agent {
        CLIAgent::Claude => "claude",
        CLIAgent::Codex => "codex",
        CLIAgent::Gemini => "gemini",
        CLIAgent::OpenCode => "opencode",
        CLIAgent::Amp => "amp",
        CLIAgent::Droid => "droid",
        CLIAgent::Copilot => "copilot",
        CLIAgent::Pi => "pi",
        CLIAgent::OhMyPi => "omp",
        CLIAgent::Auggie => "auggie",
        CLIAgent::CursorCli => "cursor-agent",
        CLIAgent::Goose => "goose",
        CLIAgent::Hermes => "hermes",
        CLIAgent::Vibe => "vibe",
        CLIAgent::Antigravity => "agy",
        CLIAgent::Grok => "grok",
        CLIAgent::Kiro => "kiro",
        CLIAgent::Muse => "muse",
        CLIAgent::WarpTui => "cadence-tui",
        CLIAgent::Unknown => "custom",
    }
}

fn map_cli_subagent(sub: &CLIAgentSubagent) -> SubagentInfo {
    SubagentInfo {
        id: sub.id.clone(),
        name: sub.name.clone(),
        title: sub.title.clone(),
        status: if sub.is_running {
            CockpitSessionStatus::Working
        } else {
            CockpitSessionStatus::Done
        },
        depth: sub.depth,
        updated_at: sub.updated_at,
    }
}

fn map_cli_status(status: &CLIAgentSessionStatus) -> CockpitSessionStatus {
    match status {
        CLIAgentSessionStatus::InProgress => CockpitSessionStatus::Working,
        CLIAgentSessionStatus::Success => CockpitSessionStatus::Done,
        CLIAgentSessionStatus::Cancelled => CockpitSessionStatus::Cancelled,
        CLIAgentSessionStatus::Failed { message, .. } => CockpitSessionStatus::Failed {
            message: message.clone(),
        },
        CLIAgentSessionStatus::Blocked { message, source } => {
            let reason = match source {
                BlockedSource::PermissionRequest => BlockedReason::PermissionRequest,
                BlockedSource::QuestionAsked => BlockedReason::QuestionAsked,
                BlockedSource::NeedsInput => BlockedReason::NeedsInput,
            };
            CockpitSessionStatus::Blocked {
                reason,
                message: message.clone(),
            }
        }
    }
}

/// Produces a clean, concise display title for a plain Terminal tab in the unified sidebar.
/// Strips noisy `user@hostname:` prefixes (e.g. `bytedance@huzhigen:~` -> `~`).
fn clean_terminal_tab_title(
    custom_title: Option<&str>,
    shell_title: &str,
    cwd: Option<&Path>,
) -> String {
    if let Some(custom) = custom_title.map(str::trim).filter(|s| !s.is_empty()) {
        return custom.to_owned();
    }

    let trimmed = shell_title.trim();
    if !trimmed.is_empty() {
        // Detect typical shell titles like `user@host:~` or `user@host:/path/to/dir`
        if let Some((left, right)) = trimmed.split_once(':')
            && left.contains('@')
            && !left.contains(' ')
        {
            let path_part = right.trim();
            if path_part == "~" || path_part == "/" {
                return path_part.to_owned();
            }
            if let Some(last) = path_part.trim_end_matches('/').rsplit('/').next()
                && !last.is_empty()
            {
                return last.to_owned();
            }
        }
        return trimmed.to_owned();
    }

    if let Some(dir) = cwd {
        if let Some(home) = dirs::home_dir()
            && dir == home
        {
            return "~".to_owned();
        }
        if let Some(name) = dir.file_name().and_then(|n| n.to_str())
            && !name.is_empty()
        {
            return name.to_owned();
        }
        return dir.display().to_string();
    }

    "Terminal".to_owned()
}
