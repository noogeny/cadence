use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use futures::future::BoxFuture;
use repo_metadata::{
    RepoMetadataEvent, RepoMetadataModel, RepositoryIdentifier, StandingQueryContent,
};
use warp_util::local_or_remote_path::LocalOrRemotePath;
use warp_util::remote_path::RemotePath;
use warpui_core::{AppContext, Entity, ModelContext, SingletonEntity};

use super::GlobalRules;

pub type ProjectRuleContents = Vec<(LocalOrRemotePath, String)>;

/// Injected transport for reading the exact rule paths discovered by repository metadata.
pub type ProjectRuleContentReader = fn(
    Vec<LocalOrRemotePath>,
    &AppContext,
) -> BoxFuture<'static, anyhow::Result<ProjectRuleContents>>;

fn standing_project_rule_paths<'a>(
    repo_id: &RepositoryIdentifier,
    contents: impl IntoIterator<Item = &'a StandingQueryContent>,
) -> Vec<LocalOrRemotePath> {
    contents
        .into_iter()
        .filter(|content| !content.is_directory)
        .filter_map(|content| match repo_id {
            RepositoryIdentifier::Local(_) => {
                content.path.to_local_path().map(LocalOrRemotePath::Local)
            }
            RepositoryIdentifier::Remote(remote_root) => Some(LocalOrRemotePath::Remote(
                RemotePath::new(remote_root.host_id.clone(), content.path.clone()),
            )),
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct ProjectRule {
    pub path: LocalOrRemotePath,
    pub content: String,
}

#[derive(Debug, Clone)]
struct RuleAtPath {
    parent_path: LocalOrRemotePath,
    warp_md: Option<ProjectRule>,
    agents_md: Option<ProjectRule>,
}

impl RuleAtPath {
    fn respected_rule(&self) -> Option<&ProjectRule> {
        self.warp_md.as_ref().or(self.agents_md.as_ref())
    }
}

#[derive(Debug, Clone)]
pub struct ProjectRulesResult {
    pub active_rules: Vec<ProjectRule>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectRulePath {
    pub path: PathBuf,
    pub project_root: PathBuf,
}

struct FindRulesResult {
    /// Rules that are active and should be eagerly applied.
    active_rules: Vec<ProjectRule>,
    has_available_rules: bool,
}

#[derive(Debug, Default, Clone)]
struct ProjectRules {
    rules: Vec<RuleAtPath>,
}

impl ProjectRules {
    fn retain_rule_paths(&mut self, retained_paths: &HashSet<LocalOrRemotePath>) {
        self.rules.retain_mut(|rule| {
            if rule
                .warp_md
                .as_ref()
                .is_some_and(|rule| !retained_paths.contains(&rule.path))
            {
                rule.warp_md = None;
            }
            if rule
                .agents_md
                .as_ref()
                .is_some_and(|rule| !retained_paths.contains(&rule.path))
            {
                rule.agents_md = None;
            }
            rule.warp_md.is_some() || rule.agents_md.is_some()
        });
    }
    /// Finds the set of rules that are active in the given path and the set that are available to be applied.
    fn find_active_or_applicable_rules(&self, path: &LocalOrRemotePath) -> FindRulesResult {
        let mut active_rules = Vec::new();
        let mut has_available_rules = false;

        // Collect all applicable rules (rules in directories that are ancestors of the target path)
        for rule in &self.rules {
            if let Some(respected_rule) = rule.respected_rule() {
                // Check if the rule's directory is an ancestor of or equal to the target path
                if path.starts_with(&rule.parent_path) {
                    active_rules.push(respected_rule.clone());
                } else {
                    has_available_rules = true;
                }
            }
        }

        FindRulesResult {
            active_rules,
            has_available_rules,
        }
    }

    /// Upsert a rule to the set of project rules. This will create a new RuleAtPath entry if none exists and update the existing one
    /// otherwise.
    fn upsert_rule(&mut self, path: &LocalOrRemotePath, content: String) {
        let Some(parent) = path.parent() else {
            return;
        };
        let Some(file_name) = path.file_name() else {
            return;
        };

        let existing_rule = self
            .rules
            .iter_mut()
            .find(|rule| rule.parent_path == parent);

        let rule_file = Some(ProjectRule {
            path: path.clone(),
            content,
        });

        match existing_rule {
            Some(rule) => {
                if file_name.to_lowercase() == "warp.md" {
                    rule.warp_md = rule_file;
                } else if file_name.to_lowercase() == "agents.md" {
                    rule.agents_md = rule_file;
                }
            }
            None => {
                let mut rule = RuleAtPath {
                    parent_path: parent,
                    warp_md: None,
                    agents_md: None,
                };
                if file_name.to_lowercase() == "warp.md" {
                    rule.warp_md = rule_file;
                } else if file_name.to_lowercase() == "agents.md" {
                    rule.agents_md = rule_file;
                }
                self.rules.push(rule);
            }
        };
    }
}

/// Tracks local and remote project rules and file-based global rules.
#[derive(Default)]
pub struct ProjectContextModel {
    /// Mapping from directory path to list of rule files found in that directory
    path_to_rules: HashMap<LocalOrRemotePath, ProjectRules>,
    /// Generation of the current (or most recently completed) refresh per repository. Guards
    /// against applying a result for a repository that was removed, or otherwise invalidated,
    /// while its refresh was in flight. The entry for a repository is cleared once its
    /// current-generation refresh completes.
    rule_refresh_generations: HashMap<RepositoryIdentifier, u64>,
    next_rule_refresh_generation: u64,
    /// Repositories with a rule-refresh read currently running in the background.
    ///
    /// The underlying file reads (`async_fs::read_to_string`, via a blocking thread pool) cannot
    /// be cancelled once started, so aborting the outer future doesn't stop them. Instead, this
    /// set is used to serialize refreshes per repository: while one is in flight, a superseding
    /// request is recorded in `rule_refresh_pending` rather than spawning an overlapping read.
    rule_refresh_in_flight: HashSet<RepositoryIdentifier>,
    /// Repositories that received a refresh request while a refresh was already in flight. The
    /// in-flight read's completion consults this to run exactly one coalesced follow-up refresh
    /// against the latest standing results, instead of one read per superseding event.
    rule_refresh_pending: HashSet<RepositoryIdentifier>,
    /// File-based global rules and their local watcher state. Kept separate
    /// from `path_to_rules`, which is project-scoped.
    pub(super) global_rules: GlobalRules,
}

/// Events emitted by the ProjectContextModel
pub enum ProjectContextModelEvent {
    /// Emitted when a path has been indexed
    PathIndexed,
    /// Emitted when the known set of rule files changed
    KnownRulesChanged(()),
    /// Emitted when the set of indexed global rule files changed
    GlobalRulesChanged(()),
}

impl ProjectContextModel {
    pub fn new_from_persisted(
        persisted_rules: Vec<ProjectRulePath>,
        project_rule_content_reader: ProjectRuleContentReader,
        ctx: &mut ModelContext<Self>,
    ) -> Self {
        let mut model = Self::default();
        ctx.subscribe_to_model(
            &RepoMetadataModel::handle(ctx),
            move |me, _, event, ctx| match event {
                RepoMetadataEvent::RepositoryUpdated { id } => {
                    me.refresh_project_rules_for_repo(id.clone(), project_rule_content_reader, ctx);
                }
                RepoMetadataEvent::StandingQueryResultsUpdated { id, delta } => {
                    if delta.project_rules_changed() {
                        me.refresh_project_rules_for_repo(
                            id.clone(),
                            project_rule_content_reader,
                            ctx,
                        );
                    }
                }
                RepoMetadataEvent::RepositoryRemoved { id } => {
                    me.remove_project_rules_for_repo(id, ctx);
                }
                RepoMetadataEvent::FileTreeUpdated { .. }
                | RepoMetadataEvent::FileTreeEntryUpdated { .. }
                | RepoMetadataEvent::UpdatingRepositoryFailed { .. }
                | RepoMetadataEvent::IncrementalUpdateReady { .. } => {}
            },
        );

        ctx.spawn(
            async move { Self::read_persisted_rules(persisted_rules).await },
            |me, mut res, ctx| {
                // Metadata refreshes may have completed before persistence loads; retain
                // the fresher metadata-backed state for overlapping roots.
                res.extend(me.path_to_rules.drain());
                me.path_to_rules = res;
                ctx.emit(ProjectContextModelEvent::PathIndexed);
            },
        );

        // Remote snapshots may have arrived before this model subscribed to metadata events,
        // so hydrate any remote repositories that are already tracked.
        let remote_repo_ids = RepoMetadataModel::as_ref(ctx)
            .remote_repository_ids(ctx)
            .cloned()
            .map(RepositoryIdentifier::Remote)
            .collect::<Vec<_>>();
        for repo_id in remote_repo_ids {
            model.refresh_project_rules_for_repo(repo_id, project_rule_content_reader, ctx);
        }

        model
    }
    /// Requests a rule refresh for `repo_id`, reading the currently standing rule paths.
    ///
    /// If a refresh is already reading files for this repo, the request is coalesced: it is
    /// recorded in `rule_refresh_pending` and a single follow-up refresh runs once the in-flight
    /// read completes, instead of spawning a second, overlapping read.
    fn refresh_project_rules_for_repo(
        &mut self,
        repo_id: RepositoryIdentifier,
        project_rule_content_reader: ProjectRuleContentReader,
        ctx: &mut ModelContext<Self>,
    ) {
        if repo_id.to_local_or_remote_path().is_none() {
            return;
        };
        if self.rule_refresh_in_flight.contains(&repo_id) {
            self.rule_refresh_pending.insert(repo_id);
            return;
        }
        self.start_rule_refresh(repo_id, project_rule_content_reader, ctx);
    }

    /// Spawns the background read for a rule refresh. Callers must first confirm via
    /// `rule_refresh_in_flight` that no refresh is already running for `repo_id`.
    fn start_rule_refresh(
        &mut self,
        repo_id: RepositoryIdentifier,
        project_rule_content_reader: ProjectRuleContentReader,
        ctx: &mut ModelContext<Self>,
    ) {
        self.rule_refresh_in_flight.insert(repo_id.clone());
        self.rule_refresh_pending.remove(&repo_id);

        let rule_paths = standing_project_rule_paths(
            &repo_id,
            RepoMetadataModel::as_ref(ctx)
                .standing_query_results(&repo_id, ctx)
                .into_iter()
                .flat_map(|results| results.project_rules()),
        );
        let read_rule_contents = project_rule_content_reader(rule_paths.clone(), ctx);

        self.next_rule_refresh_generation += 1;
        let refresh_generation = self.next_rule_refresh_generation;
        self.rule_refresh_generations
            .insert(repo_id.clone(), refresh_generation);
        let repo_id_for_result = repo_id.clone();
        ctx.spawn(read_rule_contents, move |me, result, ctx| {
            me.rule_refresh_in_flight.remove(&repo_id_for_result);
            // Guards against applying a result for a repository that was removed (or
            // otherwise invalidated) while this refresh was reading files.
            if me.rule_refresh_generations.get(&repo_id_for_result) == Some(&refresh_generation) {
                me.rule_refresh_generations.remove(&repo_id_for_result);
                match result {
                    Ok(contents) => {
                        if let Some(project_root) = repo_id_for_result.to_local_or_remote_path() {
                            let existing_rules = me
                                .path_to_rules
                                .get(&project_root)
                                .cloned()
                                .unwrap_or_default();
                            let rules =
                                Self::reconcile_project_rules(rule_paths, contents, existing_rules);
                            me.apply_project_rules(repo_id_for_result.clone(), rules, ctx);
                        }
                    }
                    Err(error) => log::warn!("Failed to read project rules: {error}"),
                }
            }
            // A refresh requested while this read was in flight couldn't be served by it (the
            // standing results may have changed since this read started), so run exactly one
            // coalesced follow-up against the latest standing results.
            if me.rule_refresh_pending.remove(&repo_id_for_result) {
                me.start_rule_refresh(repo_id_for_result, project_rule_content_reader, ctx);
            }
        });
    }
    fn reconcile_project_rules(
        rule_paths: Vec<LocalOrRemotePath>,
        rule_contents: ProjectRuleContents,
        mut existing_rules: ProjectRules,
    ) -> ProjectRules {
        let retained_paths = rule_paths.iter().cloned().collect::<HashSet<_>>();
        existing_rules.retain_rule_paths(&retained_paths);
        for (path, content) in rule_contents {
            existing_rules.upsert_rule(&path, content);
        }
        existing_rules
    }
    fn remove_project_rules_for_repo(
        &mut self,
        repo_id: &RepositoryIdentifier,
        ctx: &mut ModelContext<Self>,
    ) {
        self.rule_refresh_generations.remove(repo_id);
        self.rule_refresh_pending.remove(repo_id);
        let Some(project_root) = repo_id.to_local_or_remote_path() else {
            return;
        };
        if self.path_to_rules.remove(&project_root).is_some() {
            if matches!(repo_id, RepositoryIdentifier::Local(_)) {
                ctx.emit(ProjectContextModelEvent::KnownRulesChanged(()));
            }
            ctx.emit(ProjectContextModelEvent::PathIndexed);
        }
    }

    fn apply_project_rules(
        &mut self,
        repo_id: RepositoryIdentifier,
        rules: ProjectRules,
        ctx: &mut ModelContext<Self>,
    ) {
        let Some(project_root) = repo_id.to_local_or_remote_path() else {
            return;
        };
        self.path_to_rules.insert(project_root, rules);
        if matches!(repo_id, RepositoryIdentifier::Local(_)) {
            ctx.emit(ProjectContextModelEvent::KnownRulesChanged(()));
        }
        ctx.emit(ProjectContextModelEvent::PathIndexed);
    }

    /// Index all configured global rule sources.
    ///
    /// `ProjectContextModel` remains the public rule-context facade; the
    /// global source registry, cache, and watcher plumbing live in
    /// `global_rules`.
    pub fn index_global_rules(&mut self, ctx: &mut ModelContext<Self>) {
        self.global_rules.index(ctx);
    }

    /// Finds active project rules under the nearest indexed root above `path`, excluding globals.
    pub fn find_applicable_project_rules(
        &self,
        path: &LocalOrRemotePath,
    ) -> Option<ProjectRulesResult> {
        let mut current_path = path.clone();

        // Walk upwards from `path` toward the filesystem root, stopping at the
        // first directory we have indexed project rules for. `path_to_rules`
        // is keyed by indexed project root, so popping the path produces
        // every ancestor directory until we hit a known root or `pop()`
        // returns false (we've reached the top of the path).
        loop {
            if let Some(rules) = self.path_to_rules.get(&current_path) {
                let result = rules.find_active_or_applicable_rules(path);
                if result.active_rules.is_empty() && !result.has_available_rules {
                    return None;
                }
                return Some(ProjectRulesResult {
                    active_rules: result.active_rules,
                });
            }

            current_path = current_path.parent()?;
        }
    }
    async fn read_persisted_rules(
        rule_paths: Vec<ProjectRulePath>,
    ) -> HashMap<LocalOrRemotePath, ProjectRules> {
        let mut rules: HashMap<LocalOrRemotePath, ProjectRules> = HashMap::new();

        for rule in rule_paths {
            match async_fs::read_to_string(&rule.path).await {
                Ok(content) => {
                    let existing_rules = rules
                        .entry(LocalOrRemotePath::Local(rule.project_root))
                        .or_default();
                    existing_rules.upsert_rule(&LocalOrRemotePath::Local(rule.path), content);
                }
                Err(e) => {
                    log::debug!(
                        "Failed to read rule file from persistence {}: {e}",
                        rule.path.display()
                    );
                    // Continue processing other files even if one fails
                }
            }
        }

        rules
    }
    /// Returns every indexed global rule with its cached content, sorted by path.
    pub fn global_rules(&self) -> impl Iterator<Item = ProjectRule> + '_ {
        self.global_rules.active_rules()
    }
}

impl Entity for ProjectContextModel {
    type Event = ProjectContextModelEvent;
}

impl SingletonEntity for ProjectContextModel {}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
