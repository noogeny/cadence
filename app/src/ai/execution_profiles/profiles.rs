use std::collections::{HashMap, HashSet};
use std::path::PathBuf;

use settings::Setting as _;
use uuid::Uuid;
use warp_core::user_preferences::GetUserPreferences;
use warp_errors::report_error;
use warpui::{AppContext, Entity, EntityId, ModelContext, SingletonEntity};

use super::{
    AIExecutionProfile, ActionPermission, ExecutionProfileId, ExecutionProfilesConfig,
    WriteToPtyPermission,
};
use crate::LaunchMode;
use crate::ai::llms::LLMId;
use crate::ai::mcp::TemplatableMCPServerManager;
use crate::ai::mcp::templatable_manager::TemplatableMCPServerManagerEvent;
use crate::settings::{AISettings, AISettingsChangedEvent, AgentModeCommandExecutionPredicate};

#[derive(Clone, Debug)]
pub struct AIExecutionProfileInfo {
    id: ExecutionProfileId,
    data: AIExecutionProfile,
}

impl AIExecutionProfileInfo {
    pub fn id(&self) -> &ExecutionProfileId {
        &self.id
    }

    pub fn data(&self) -> &AIExecutionProfile {
        &self.data
    }
}

/// Execution profiles, stored as a single collection in [`AISettings`].
pub struct AIExecutionProfilesModel {
    /// Read-only default used instead of the settings collection (CLI launches and eval builds).
    fixed_default: Option<(ExecutionProfileId, AIExecutionProfile)>,
    /// Previous settings snapshot used only to classify collection change events.
    last_settings_profiles: ExecutionProfilesConfig,
    /// Only contains entries for non-default profiles.
    active_profiles_per_session: HashMap<EntityId, ExecutionProfileId>,
    session_computer_use: HashMap<EntityId, SessionComputerUse>,
}

pub(crate) struct SessionComputerUse {
    pub enabled: bool,
}

impl AIExecutionProfilesModel {
    pub(crate) fn new(launch_mode: &LaunchMode, ctx: &mut ModelContext<Self>) -> Self {
        let fixed_default = Self::fixed_default(launch_mode);
        if fixed_default.is_none()
            && !AISettings::as_ref(ctx)
                .execution_profiles
                .is_value_explicitly_set()
        {
            Self::seed_settings_collection(launch_mode, ctx);
        }

        ctx.subscribe_to_model(&AISettings::handle(ctx), |me, _, event, ctx| {
            if matches!(event, AISettingsChangedEvent::ExecutionProfiles { .. }) {
                me.handle_settings_profiles_changed(ctx);
            }
        });
        ctx.subscribe_to_model(
            &TemplatableMCPServerManager::handle(ctx),
            |me, _, event, ctx| {
                me.handle_templatable_mcp_server_manager_event(event, ctx);
            },
        );

        Self {
            fixed_default,
            last_settings_profiles: AISettings::as_ref(ctx).execution_profiles.value().clone(),
            active_profiles_per_session: HashMap::new(),
            session_computer_use: HashMap::new(),
        }
    }

    #[cfg(feature = "agent_mode_evals")]
    fn fixed_default(_: &LaunchMode) -> Option<(ExecutionProfileId, AIExecutionProfile)> {
        Some((
            ExecutionProfileId::new(),
            AIExecutionProfile::create_agent_mode_eval_profile(),
        ))
    }

    #[cfg(not(feature = "agent_mode_evals"))]
    fn fixed_default(launch_mode: &LaunchMode) -> Option<(ExecutionProfileId, AIExecutionProfile)> {
        match launch_mode {
            // When running as a CLI, we ignore the GUI default and use a more permissive default.
            LaunchMode::CommandLine {
                is_sandboxed,
                computer_use_override,
                ..
            } => Some((
                ExecutionProfileId::new(),
                AIExecutionProfile::create_default_cli_profile(
                    *is_sandboxed,
                    *computer_use_override,
                ),
            )),
            LaunchMode::App { .. }
            | LaunchMode::Test { .. }
            | LaunchMode::Tui { .. }
            | LaunchMode::RemoteServerProxy
            | LaunchMode::RemoteServerDaemon { .. } => None,
        }
    }

    /// Materializes a default profile from the legacy scalar settings when no explicit collection
    /// exists yet.
    fn seed_settings_collection(launch_mode: &LaunchMode, ctx: &mut ModelContext<Self>) {
        #[cfg(not(feature = "agent_mode_evals"))]
        {
            let mut profile = if matches!(launch_mode, LaunchMode::Tui { .. }) {
                super::create_default_for_tui_from_legacy_settings(ctx)
            } else {
                super::create_default_from_legacy_settings(ctx)
            };
            if let Some(base_llm_id) = ctx
                .private_user_preferences()
                .read_value("PreferredAgentModeLLMId")
                .ok()
                .flatten()
                .and_then(|value| serde_json::from_str::<Option<LLMId>>(&value).ok())
                .flatten()
            {
                profile.base_model = Some(base_llm_id);
            }
            let mut profiles = ExecutionProfilesConfig::default();
            profiles.insert(ExecutionProfileId::default_profile(), profile);
            if let Err(error) = AISettings::handle(ctx).update(ctx, |settings, ctx| {
                settings.execution_profiles.set_value(profiles, ctx)
            }) {
                report_error!(error.context("Failed to initialize execution profiles"));
            }
        }
        #[cfg(feature = "agent_mode_evals")]
        let _ = (launch_mode, ctx);
    }

    /// Classifies a collection update into profile events and removes stale selections.
    fn handle_settings_profiles_changed(&mut self, ctx: &mut ModelContext<Self>) {
        let current = AISettings::as_ref(ctx).execution_profiles.value().clone();
        let previous_ids = self
            .last_settings_profiles
            .profile_ids()
            .cloned()
            .collect::<HashSet<_>>();
        let current_ids = current.profile_ids().cloned().collect::<HashSet<_>>();

        if current_ids.iter().any(|id| !previous_ids.contains(id)) {
            ctx.emit(AIExecutionProfilesModelEvent::ProfileCreated);
        }
        if previous_ids.iter().any(|id| !current_ids.contains(id)) {
            ctx.emit(AIExecutionProfilesModelEvent::ProfileDeleted);
        }
        for id in current_ids.intersection(&previous_ids) {
            if current.profile(id) != self.last_settings_profiles.profile(id) {
                ctx.emit(AIExecutionProfilesModelEvent::ProfileUpdated((*id).clone()));
            }
        }
        self.active_profiles_per_session
            .retain(|_, id| current_ids.contains(id));
        self.last_settings_profiles = current;
    }

    fn write_settings_profiles(
        profiles: ExecutionProfilesConfig,
        ctx: &mut ModelContext<Self>,
    ) -> bool {
        match AISettings::handle(ctx).update(ctx, |settings, ctx| {
            settings.execution_profiles.set_value(profiles, ctx)
        }) {
            Ok(()) => true,
            Err(error) => {
                report_error!(error.context("Failed to persist execution profiles"));
                false
            }
        }
    }

    pub fn create_profile(&mut self, ctx: &mut ModelContext<Self>) -> Option<ExecutionProfileId> {
        if self.fixed_default.is_some() {
            return None;
        }
        let profile_id = ExecutionProfileId::new();
        let mut profiles = AISettings::as_ref(ctx).execution_profiles.value().clone();
        let mut new_profile = self.default_profile(ctx).data().clone();
        new_profile.name = String::new();
        new_profile.is_default_profile = false;
        new_profile.autosync_plans_to_warp_drive = true;
        profiles.insert(profile_id.clone(), new_profile);
        Self::write_settings_profiles(profiles, ctx).then_some(profile_id)
    }

    pub fn delete_profile(
        &mut self,
        profile_id: &ExecutionProfileId,
        ctx: &mut ModelContext<Self>,
    ) {
        if profile_id == &self.default_profile_id() {
            log::warn!("Attempted to delete default profile (id: {profile_id})");
            return;
        }
        let mut profiles = AISettings::as_ref(ctx).execution_profiles.value().clone();
        if profiles.remove(profile_id).is_none() {
            return;
        }
        if Self::write_settings_profiles(profiles, ctx) {
            self.active_profiles_per_session
                .retain(|_, active_profile_id| active_profile_id != profile_id);
        }
    }

    /// Returns the active permissions profile for a specific terminal view.
    /// If no terminal_view is provided, returns the default profile.
    ///
    /// If you need to account for enterprise overrides, call `BlocklistAIPermissions::active_permissions_profile` instead.
    pub fn active_profile(
        &self,
        terminal_view_id: Option<EntityId>,
        ctx: &AppContext,
    ) -> AIExecutionProfileInfo {
        terminal_view_id
            .and_then(|id| self.active_profiles_per_session.get(&id))
            .and_then(|profile_id| self.get_profile_by_id(profile_id, ctx))
            .unwrap_or_else(|| self.default_profile(ctx))
    }

    pub fn default_profile_id(&self) -> ExecutionProfileId {
        match &self.fixed_default {
            Some((id, _)) => id.clone(),
            None => ExecutionProfileId::default_profile(),
        }
    }

    pub fn default_profile(&self, ctx: &AppContext) -> AIExecutionProfileInfo {
        let id = self.default_profile_id();
        self.get_profile_by_id(&id, ctx).unwrap_or_else(|| {
            report_error!("Execution profile settings are missing the default profile");
            AIExecutionProfileInfo {
                id,
                data: AIExecutionProfile {
                    name: "Default".to_string(),
                    is_default_profile: true,
                    ..Default::default()
                },
            }
        })
    }

    /// Sets the active profile for a specific terminal view.
    pub fn set_active_profile(
        &mut self,
        terminal_view_id: EntityId,
        profile_id: ExecutionProfileId,
        ctx: &mut ModelContext<Self>,
    ) {
        self.active_profiles_per_session
            .insert(terminal_view_id, profile_id);
        ctx.emit(AIExecutionProfilesModelEvent::UpdatedActiveProfile { terminal_view_id });
    }

    pub(crate) fn session_computer_use(
        &self,
        terminal_view_id: EntityId,
    ) -> Option<&SessionComputerUse> {
        self.session_computer_use.get(&terminal_view_id)
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn set_session_computer_use(
        &mut self,
        terminal_view_id: EntityId,
        enabled: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.session_computer_use
            .insert(terminal_view_id, SessionComputerUse { enabled });
        ctx.emit(AIExecutionProfilesModelEvent::UpdatedActiveProfile { terminal_view_id });
    }

    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn clear_session_computer_use(
        &mut self,
        terminal_view_id: EntityId,
        ctx: &mut ModelContext<Self>,
    ) {
        if self
            .session_computer_use
            .remove(&terminal_view_id)
            .is_some()
        {
            ctx.emit(AIExecutionProfilesModelEvent::UpdatedActiveProfile { terminal_view_id });
        }
    }

    /// Returns a profile by its ID, or `None` if the profile is not found.
    pub fn get_profile_by_id(
        &self,
        profile_id: &ExecutionProfileId,
        ctx: &AppContext,
    ) -> Option<AIExecutionProfileInfo> {
        if let Some((id, profile)) = &self.fixed_default {
            return (id == profile_id).then(|| AIExecutionProfileInfo {
                id: id.clone(),
                data: profile.clone(),
            });
        }
        AISettings::as_ref(ctx)
            .execution_profiles
            .value()
            .profile(profile_id)
            .cloned()
            .map(|data| AIExecutionProfileInfo {
                id: profile_id.clone(),
                data,
            })
    }

    pub fn get_all_profile_ids(&self) -> Vec<ExecutionProfileId> {
        match &self.fixed_default {
            Some((id, _)) => vec![id.clone()],
            None => self.last_settings_profiles.profile_ids().cloned().collect(),
        }
    }

    pub fn has_multiple_profiles(&self) -> bool {
        self.fixed_default.is_none() && self.last_settings_profiles.profile_ids().nth(1).is_some()
    }

    pub fn set_base_model(
        &mut self,
        profile_id: &ExecutionProfileId,
        llm_id: Option<LLMId>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.base_model != llm_id {
                    profile.base_model = llm_id.clone();
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_coding_model(
        &mut self,
        profile_id: &ExecutionProfileId,
        model_id: Option<LLMId>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.coding_model != model_id {
                    profile.coding_model = model_id.clone();
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_cli_agent_model(
        &mut self,
        profile_id: &ExecutionProfileId,
        model_id: Option<LLMId>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.cli_agent_model != model_id {
                    profile.cli_agent_model = model_id.clone();
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_computer_use_model(
        &mut self,
        profile_id: &ExecutionProfileId,
        model_id: Option<LLMId>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.computer_use_model != model_id {
                    profile.computer_use_model = model_id.clone();
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_context_window_limit(
        &mut self,
        profile_id: &ExecutionProfileId,
        limit: Option<u32>,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.context_window_limit != limit {
                    profile.context_window_limit = limit;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_apply_code_diffs(
        &mut self,
        profile_id: &ExecutionProfileId,
        apply_code_diffs: &ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.apply_code_diffs != *apply_code_diffs {
                    profile.apply_code_diffs = *apply_code_diffs;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_read_files(
        &mut self,
        profile_id: &ExecutionProfileId,
        read_files: &ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.read_files != *read_files {
                    profile.read_files = *read_files;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_execute_commands(
        &mut self,
        profile_id: &ExecutionProfileId,
        execute_commands: &ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.execute_commands != *execute_commands {
                    profile.execute_commands = *execute_commands;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_write_to_pty(
        &mut self,
        profile_id: &ExecutionProfileId,
        write_to_pty: &WriteToPtyPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.write_to_pty != *write_to_pty {
                    profile.write_to_pty = *write_to_pty;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_mcp_permissions(
        &mut self,
        profile_id: &ExecutionProfileId,
        mcp_permissions: &ActionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.mcp_permissions == *mcp_permissions {
                    return false;
                }

                if mcp_permissions == &ActionPermission::AlwaysAllow {
                    profile.mcp_allowlist.clear();
                } else if mcp_permissions == &ActionPermission::AlwaysAsk {
                    profile.mcp_denylist.clear();
                }
                profile.mcp_permissions = *mcp_permissions;
                true
            },
            ctx,
        );
    }

    pub fn set_computer_use(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: &super::ComputerUsePermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.computer_use != *permission {
                    profile.computer_use = *permission;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_ask_user_question(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: super::AskUserQuestionPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.ask_user_question != permission {
                    profile.ask_user_question = permission;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_run_agents(
        &mut self,
        profile_id: &ExecutionProfileId,
        permission: super::RunAgentsPermission,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.run_agents != permission {
                    profile.run_agents = permission;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_web_search_enabled(
        &mut self,
        profile_id: &ExecutionProfileId,
        enabled: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.web_search_enabled != enabled {
                    profile.web_search_enabled = enabled;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_autosync_plans_to_warp_drive(
        &mut self,
        profile_id: &ExecutionProfileId,
        enabled: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.autosync_plans_to_warp_drive != enabled {
                    profile.autosync_plans_to_warp_drive = enabled;
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn set_profile_name(
        &mut self,
        profile_id: &ExecutionProfileId,
        name: &str,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if profile.name != name {
                    profile.name = name.to_string();
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn add_to_command_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        predicate: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if !profile.command_allowlist.contains(predicate) {
                    profile.command_allowlist.push(predicate.clone());
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn remove_from_command_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        predicate: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                let original_len = profile.command_allowlist.len();
                profile.command_allowlist.retain(|p| p != predicate);
                profile.command_allowlist.len() != original_len
            },
            ctx,
        );
    }

    pub fn add_to_directory_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        path: &PathBuf,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if !profile.directory_allowlist.contains(path) {
                    profile.directory_allowlist.push(path.clone());
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn remove_from_directory_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        path: &PathBuf,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                let original_len = profile.directory_allowlist.len();
                profile.directory_allowlist.retain(|p| p != path);
                profile.directory_allowlist.len() != original_len
            },
            ctx,
        );
    }

    pub fn add_to_command_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        predicate: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if !profile.command_denylist.contains(predicate) {
                    profile.command_denylist.push(predicate.clone());
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn remove_from_command_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        predicate: &AgentModeCommandExecutionPredicate,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                let original_len = profile.command_denylist.len();
                profile.command_denylist.retain(|p| p != predicate);
                profile.command_denylist.len() != original_len
            },
            ctx,
        );
    }

    pub fn add_to_mcp_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        id: &Uuid,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if !profile.mcp_allowlist.contains(id) {
                    profile.mcp_allowlist.push(*id);
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn remove_from_mcp_allowlist(
        &mut self,
        profile_id: &ExecutionProfileId,
        id: &Uuid,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                let original_len = profile.mcp_allowlist.len();
                profile.mcp_allowlist.retain(|p| p != id);
                profile.mcp_allowlist.len() != original_len
            },
            ctx,
        );
    }

    pub fn add_to_mcp_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        id: &Uuid,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                if !profile.mcp_denylist.contains(id) {
                    profile.mcp_denylist.push(*id);
                    return true;
                }
                false
            },
            ctx,
        );
    }

    pub fn remove_from_mcp_denylist(
        &mut self,
        profile_id: &ExecutionProfileId,
        id: &Uuid,
        ctx: &mut ModelContext<Self>,
    ) {
        self.edit_profile_internal(
            profile_id,
            |profile| {
                let original_len = profile.mcp_denylist.len();
                profile.mcp_denylist.retain(|p| p != id);
                profile.mcp_denylist.len() != original_len
            },
            ctx,
        );
    }

    /// Applies `edit_fn` to a profile and persists the result.
    ///
    /// `edit_fn` returns whether it changed the profile; unchanged profiles are not written.
    /// Returns whether the profile was changed and persisted.
    fn edit_profile_internal(
        &mut self,
        profile_id: &ExecutionProfileId,
        edit_fn: impl FnOnce(&mut AIExecutionProfile) -> bool,
        ctx: &mut ModelContext<Self>,
    ) -> bool {
        if self.fixed_default.is_some() {
            log::warn!("Attempted to edit a read-only execution profile.");
            return false;
        }
        let mut profiles = AISettings::as_ref(ctx).execution_profiles.value().clone();
        let Some(profile) = profiles.profile_mut(profile_id) else {
            return false;
        };
        if !edit_fn(profile) {
            return false;
        }
        Self::write_settings_profiles(profiles, ctx)
    }

    fn handle_templatable_mcp_server_manager_event(
        &mut self,
        event: &TemplatableMCPServerManagerEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        match event {
            TemplatableMCPServerManagerEvent::TemplatableMCPServersUpdated => {
                self.remove_deleted_mcp_servers(ctx);
            }
            TemplatableMCPServerManagerEvent::LegacyServerConverted
            | TemplatableMCPServerManagerEvent::StateChanged { uuid: _, state: _ }
            | TemplatableMCPServerManagerEvent::AuthenticationRequired { uuid: _ }
            | TemplatableMCPServerManagerEvent::CredentialsChanged { uuid: _ }
            | TemplatableMCPServerManagerEvent::ServerInstallationAdded(_)
            | TemplatableMCPServerManagerEvent::ServerInstallationDeleted(_) => {}
        }
    }

    /// Handle deleted MCP servers by deleting its uuid from all profiles.
    fn remove_deleted_mcp_servers(&mut self, ctx: &mut ModelContext<Self>) {
        let all_valid_uuids =
            TemplatableMCPServerManager::get_all_templatable_mcp_server_names(ctx);
        for profile_id in self.get_all_profile_ids() {
            self.edit_profile_internal(
                &profile_id,
                |profile| {
                    let original_allowlist_len = profile.mcp_allowlist.len();
                    let original_denylist_len = profile.mcp_denylist.len();
                    profile
                        .mcp_allowlist
                        .retain(|uuid| all_valid_uuids.contains_key(uuid));
                    profile
                        .mcp_denylist
                        .retain(|uuid| all_valid_uuids.contains_key(uuid));
                    profile.mcp_allowlist.len() != original_allowlist_len
                        || profile.mcp_denylist.len() != original_denylist_len
                },
                ctx,
            );
        }
    }

    /// Replaces the given profile's data with CLI defaults for the given sandboxed state.
    /// Use in tests to simulate the profile configuration used by the sandboxed CLI agent.
    #[cfg(test)]
    pub fn apply_cli_profile_defaults_for_test(
        &mut self,
        profile_id: &ExecutionProfileId,
        is_sandboxed: bool,
        ctx: &mut ModelContext<Self>,
    ) {
        let cli_profile = AIExecutionProfile::create_default_cli_profile(is_sandboxed, None);
        self.edit_profile_internal(
            profile_id,
            move |profile| {
                *profile = cli_profile;
                true
            },
            ctx,
        );
    }
}

#[allow(clippy::enum_variant_names)]
pub enum AIExecutionProfilesModelEvent {
    ProfileUpdated(ExecutionProfileId),
    ProfileCreated,
    ProfileDeleted,
    UpdatedActiveProfile { terminal_view_id: EntityId },
}

impl Entity for AIExecutionProfilesModel {
    type Event = AIExecutionProfilesModelEvent;
}

impl SingletonEntity for AIExecutionProfilesModel {}
