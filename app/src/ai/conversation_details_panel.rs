//! A reusable side panel component for displaying conversation metadata.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::Arc;

use chrono::{DateTime, Duration, Local};
use instant::Instant;
use parking_lot::RwLock;
use pathfinder_color::ColorU;
use pathfinder_geometry::vector::vec2f;
use warp_cli::agent::Harness;
use warp_cli::skill::SkillSpec;
use warp_core::channel::ChannelState;
use warp_core::ui::color::coloru_with_opacity;
use warp_graphql::queries::get_runners::Runner;
use warpui::clipboard::ClipboardContent;
use warpui::elements::new_scrollable::{NewScrollable, SingleAxisConfig};
use warpui::elements::{
    Border, ChildAnchor, ChildView, ClippedScrollStateHandle, ConstrainedBox, Container,
    CornerRadius, CrossAxisAlignment, DragBarSide, Empty, Expanded, Flex, Hoverable,
    MainAxisAlignment, MainAxisSize, MouseStateHandle, OffsetPositioning, ParentAnchor,
    ParentElement, ParentOffsetBounds, Radius, Resizable, ResizableStateHandle, SelectableArea,
    SelectionHandle, Shrinkable, Stack, Text, Wrap, resizable_state_handle,
};
use warpui::fonts::{Properties, Weight};
use warpui::keymap::FixedBinding;
use warpui::platform::Cursor;
use warpui::ui_components::components::UiComponent;
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};

use crate::ai::agent::api::ServerConversationToken;
#[cfg(not(target_family = "wasm"))]
use crate::ai::agent::conversation::AIAgentHarness;
use crate::ai::agent::conversation::{
    AIConversation, AIConversationId, ConversationStatus, StatusColorStyle,
};
use crate::ai::agent_conversations_model::entry::PrincipalType;
use crate::ai::agent_conversations_model::{
    AgentConversationEntry, AgentRunDisplayStatus, TaskFetchError,
};
use crate::ai::agent_management::telemetry::{AgentManagementTelemetryEvent, OpenedFrom};
use crate::ai::ambient_agents::task::TaskPrincipalInfo;
use crate::ai::ambient_agents::{AmbientAgentTaskId, cancel_task_with_toast};
use crate::ai::artifacts::{Artifact, ArtifactButtonsRow, ArtifactButtonsRowEvent};
use crate::ai::blocklist::BlocklistAIHistoryModel;
use crate::ai::blocklist::view_util::{
    UsageLabelKind, effective_usage_unit, format_usage, usage_label,
};
use crate::ai::cloud_environments::{AmbientAgentEnvironment, CloudAmbientAgentEnvironment};
use crate::ai::harness_availability::HarnessAvailabilityModel;
use crate::ai::harness_display;
use crate::ai::runner_display::{self, RunnerPlatform};
use crate::appearance::Appearance;
use crate::auth::UserUid;
use crate::cloud_object::CloudObjectLookup as _;
use crate::notebooks::NotebookId;
use crate::send_telemetry_from_ctx;
use crate::server::ids::{ServerId, SyncId};
use crate::server::server_api::ServerApiProvider;
use crate::server::server_api::ai::AmbientAgentTask;
use crate::server::team_scope::RequestTeamScope;
use crate::settings::ai::{AISettings, AISettingsChangedEvent};
use crate::ui_components::avatar::{Avatar, AvatarContent};
use crate::ui_components::blended_colors;
use crate::ui_components::buttons::icon_button;
use crate::ui_components::icons::Icon;
use crate::util::bindings::CustomAction;
use crate::util::time_format::{format_approx_duration_from_now, human_readable_precise_duration};
use crate::view_components::DismissibleToast;
#[cfg(not(target_family = "wasm"))]
use crate::view_components::action_button::PrimaryTheme;
use crate::view_components::action_button::{ActionButton, ButtonSize, SecondaryTheme};
use crate::view_components::copyable_text_field::{
    COPY_FEEDBACK_DURATION, CopyableTextFieldConfig, render_copyable_text_field,
};
use crate::workspace::{ForkedConversationDestination, ToastStack, WorkspaceAction};
use crate::workspaces::user_profiles::{UserProfileWithUID, UserProfiles};
use crate::workspaces::user_workspaces::UserWorkspaces;

const FIELD_SPACING: f32 = 16.0;
const HEADER_SPACING: f32 = 12.0;
const STATUS_ICON_SIZE: f32 = 12.0;
const HARNESS_CIRCLE_SIZE: f32 = 16.0;
const HARNESS_ICON_IN_CIRCLE: f32 = 9.0;
const PLATFORM_ICON_SIZE: f32 = 14.0;
const LABEL_VALUE_GAP: f32 = 4.0;
const SECTION_HEADER_GAP: f32 = 8.0;
const RUN_METADATA_ACCESS_DENIED_TITLE: &str = "Run metadata is not available";
const RUN_METADATA_ACCESS_DENIED_DESCRIPTION: &str = "You can view this shared session, but run metadata is only visible to users with access to this run.";

/// Panel rendering mode.
#[derive(Debug, Clone, PartialEq)]
enum PanelMode {
    Conversation {
        /// Working directory where the conversation took place.
        directory: Option<String>,
        /// Unique identifier for the conversation (server token).
        server_conversation_id: Option<String>,
        /// Internal conversation ID (for action buttons).
        ai_conversation_id: Option<AIConversationId>,
        /// Status of the conversation.
        status: Option<ConversationStatus>,
    },
    Task {
        /// Unique identifier for the task.
        task_id: Option<AmbientAgentTaskId>,
        /// Working directory from the linked conversation, if available.
        directory: Option<String>,
        /// User-visible status derived from task and conversation state.
        display_status: Option<AgentRunDisplayStatus>,
        /// Error message, if we have one.
        error_message: Option<String>,
        /// Environment ID.
        environment_id: Option<String>,
        /// Runner the run named, if any. Absent runs fall back to the
        /// environment's default runner.
        runner_id: Option<String>,
        /// Server conversation ID (for copy link).
        conversation_id: Option<String>,
    },
}

impl Default for PanelMode {
    fn default() -> Self {
        PanelMode::Conversation {
            directory: None,
            server_conversation_id: None,
            ai_conversation_id: None,
            status: None,
        }
    }
}

/// Groups mouse state handles for the panel.
#[derive(Default)]
struct PanelMouseStates {
    close_button: MouseStateHandle,
    copy_directory: MouseStateHandle,
    copy_conversation_id: MouseStateHandle,
    copy_run_id: MouseStateHandle,
    copy_environment_id: MouseStateHandle,
    copy_docker_image: MouseStateHandle,
    copy_fetch_error: MouseStateHandle,
    copy_error: MouseStateHandle,
    copy_setup_commands: MouseStateHandle,
    copy_initial_query: MouseStateHandle,
    skill_link: MouseStateHandle,
    skill_source_link: MouseStateHandle,
    executor_agent_link: MouseStateHandle,
    status_chip: MouseStateHandle,
}

/// Tracks which copy button action was last triggered (for checkmark feedback).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum CopyButtonKind {
    Directory,
    ConversationId,
    RunId,
    EnvironmentId,
    DockerImage,
    FetchError,
    Error,
    SetupCommands,
    InitialQuery,
}

/// Information about a principal involved in a conversation.
#[derive(Debug, Clone)]
struct PrincipalInfo {
    /// Display name of the principal (or fallback identifier).
    pub display_name: String,
    /// Optional photo URL for the avatar.
    pub photo_url: Option<String>,
    /// UID of the principal, when known (used for building Oz links).
    pub uid: Option<String>,
    /// Whether this principal is a service account.
    pub is_service_account: bool,
}

impl PrincipalInfo {
    /// Create a new PrincipalInfo with a display name and optional photo URL.
    fn new(display_name: String, photo_url: Option<String>) -> Self {
        Self {
            display_name,
            photo_url,
            uid: None,
            is_service_account: false,
        }
    }

    /// Create a PrincipalInfo with just the first character as a fallback.
    fn from_uid_fallback(uid: &str) -> Self {
        let first_char = uid.chars().next().unwrap_or('?').to_uppercase().to_string();
        Self::new(first_char, None)
    }

    fn from_user_profile(profile: &UserProfileWithUID) -> Self {
        let display_name = profile
            .display_name
            .as_ref()
            .filter(|name| !name.is_empty())
            .or_else(|| (!profile.email.is_empty()).then_some(&profile.email))
            .cloned()
            .unwrap_or_else(|| profile.firebase_uid.to_string());
        let photo_url = Some(profile.photo_url.clone()).filter(|url| !url.is_empty());

        Self {
            display_name,
            photo_url,
            uid: Some(profile.firebase_uid.to_string()),
            is_service_account: false,
        }
    }
}

impl From<&TaskPrincipalInfo> for PrincipalInfo {
    fn from(p: &TaskPrincipalInfo) -> Self {
        Self {
            display_name: p.display_name.clone().unwrap_or_else(|| p.uid.clone()),
            photo_url: None,
            uid: Some(p.uid.clone()),
            is_service_account: PrincipalType::parse(&p.creator_type)
                .is_some_and(|pt| pt.is_service_account()),
        }
    }
}

/// Data model for the conversation details panel.
/// Any field that is left as None will not be rendered.
#[derive(Debug, Clone, Default)]
pub struct ConversationDetailsData {
    mode: PanelMode,
    title: String,
    /// Information about the creator.
    creator: Option<PrincipalInfo>,
    /// Principal the cloud run executed as.
    executor: Option<PrincipalInfo>,
    /// When the conversation was created.
    created_at: Option<DateTime<Local>>,
    /// Total credits spent on the conversation/task.
    credits: Option<f32>,
    /// Total cost billed to the customer in US cents, when the source provides it.
    cost_in_cents: Option<f32>,
    /// Total duration of the conversation.
    run_time: Option<Duration>,
    /// Artifacts created during the conversation (plans, PRs, branches).
    artifacts: Vec<Artifact>,
    /// Action to dispatch when "Open" button is clicked.
    open_action: Option<WorkspaceAction>,
    /// Source prompt that initiated this conversation/task.
    source_prompt: Option<String>,
    /// Copy link URL (session link if sandbox running, otherwise conversation link).
    copy_link_url: Option<String>,
    /// Parsed skill spec referenced by the task configuration.
    skill_spec: Option<SkillSpec>,
    /// Execution harness for this conversation/task.
    harness: Option<Harness>,
    /// Error details displayed when the API call to fetch run data failed.
    fetch_error: Option<TaskFetchError>,
}

impl ConversationDetailsData {
    fn directory_for_task(task: &AmbientAgentTask, app: &AppContext) -> Option<String> {
        let history_model = BlocklistAIHistoryModel::as_ref(app);
        let conversation_id = history_model
            .conversation_id_for_agent_id(&task.run_id().to_string())
            .or_else(|| {
                task.conversation_id().and_then(|conversation_id| {
                    history_model.find_conversation_id_by_server_token(
                        &ServerConversationToken::new(conversation_id.to_string()),
                    )
                })
            })?;

        history_model
            .conversation(&conversation_id)
            .and_then(|conversation| conversation.initial_working_directory())
            .or_else(|| {
                history_model
                    .get_conversation_metadata(&conversation_id)
                    .and_then(|metadata| metadata.initial_working_directory.clone())
            })
    }

    /// Build details data from an in-memory `AIConversation`. Used both by the WASM
    /// transcript/shared-session details panel and by the native pane-level details panel
    /// when the active conversation is a local (non-cloud) Warp Agent run.
    pub fn from_conversation(conversation: &AIConversation, app: &AppContext) -> Self {
        let mut directory = None;
        let mut conversation_id = None;

        // Server metadata (creator, timestamps)
        let mut creator = None;
        if let Some(server_metadata) = conversation.server_metadata() {
            if let Some(creator_profile) = &server_metadata.creator {
                creator = Some(PrincipalInfo::from_user_profile(creator_profile));
            } else if let Some(creator_uid_str) = &server_metadata.metadata.creator_uid {
                let creator_uid = UserUid::new(creator_uid_str);
                let user_profiles = UserProfiles::handle(app).as_ref(app);

                if let Some(profile) = user_profiles.profile_for_uid(creator_uid) {
                    let display_name = profile.displayable_identifier();
                    let photo_url = Some(profile.photo_url.clone()).filter(|url| !url.is_empty());
                    creator = Some(PrincipalInfo::new(display_name, photo_url));
                } else {
                    // Fallback to first character of UID
                    creator = Some(PrincipalInfo::from_uid_fallback(creator_uid_str));
                }
            }

            // Conversation ID (from server token)
            conversation_id = Some(
                server_metadata
                    .server_conversation_token
                    .as_str()
                    .to_string(),
            );
        }

        // Calculate run time from exchanges
        let first_exchange = conversation.first_exchange();
        let last_exchange = conversation.latest_exchange();
        let mut run_time = None;
        let mut created_at = None;
        if let (Some(first), Some(last)) = (first_exchange, last_exchange) {
            if let Some(finish_time) = last.finish_time {
                let duration = finish_time.signed_duration_since(first.start_time);
                if duration.num_seconds() >= 0 {
                    run_time = Some(duration);
                }
            }
            // Created at from first exchange
            created_at = Some(first.start_time);
        }

        // Working directory from first exchange
        if let Some(first_exchange) = first_exchange {
            directory = first_exchange.working_directory.clone();
        }

        let copy_link_url = conversation_id
            .as_ref()
            .map(|id| ServerConversationToken::new(id.clone()).conversation_link());

        let harness = conversation
            .server_metadata()
            .map(|m| Harness::from(m.harness))
            .or(Some(Harness::Oz));

        ConversationDetailsData {
            mode: PanelMode::Conversation {
                directory,
                server_conversation_id: conversation_id,
                ai_conversation_id: None,
                status: Some(conversation.status().clone()),
            },
            title: conversation
                .title()
                .unwrap_or_else(|| "Conversation".to_string()),
            creator,
            executor: None,
            created_at,
            credits: Some(conversation.credits_spent()),
            cost_in_cents: conversation.usage_totals().total_cost_in_cents(),
            run_time,
            artifacts: conversation.artifacts().to_vec(),
            open_action: None,
            source_prompt: conversation.initial_query(),
            copy_link_url,
            skill_spec: None,
            harness,
            fetch_error: None,
        }
    }

    pub fn from_task(
        task: &AmbientAgentTask,
        open_action: Option<WorkspaceAction>,
        copy_link_url: Option<String>,
        app: &AppContext,
    ) -> Self {
        let error_message = if task.state.is_failure_like() {
            task.status_message.as_ref().map(|m| m.message.clone())
        } else {
            None
        };

        let environment_id = task
            .agent_config_snapshot
            .as_ref()
            .and_then(|config| config.environment_id.clone());

        let runner_id = task
            .agent_config_snapshot
            .as_ref()
            .and_then(|config| config.runner_id.clone());

        let credits = task.credits_used();

        let skill_spec = task
            .agent_config_snapshot
            .as_ref()
            .and_then(|config| config.skill_spec.as_ref())
            .and_then(|spec_str| SkillSpec::from_str(spec_str).ok());

        let harness = task.agent_config_snapshot.as_ref().and_then(|config| {
            config
                .harness
                .as_ref()
                .map(|h| h.harness_type)
                .or(Some(Harness::Oz))
        });

        ConversationDetailsData {
            mode: PanelMode::Task {
                task_id: Some(task.run_id()),
                directory: Self::directory_for_task(task, app),
                display_status: Some(AgentRunDisplayStatus::from_task(task, app)),
                error_message,
                environment_id,
                runner_id,
                conversation_id: task.conversation_id().map(str::to_string),
            },
            // Intentionally uses task.title; revisit when product decides
            // whether to also show the short orchestrator label here.
            title: task.title.clone(),
            created_at: Some(task.created_at.with_timezone(&Local)),
            artifacts: task.artifacts.clone(),
            credits,
            cost_in_cents: task.cost_in_cents(),
            run_time: task.run_time(),
            open_action,
            creator: task
                .creator
                .as_ref()
                .filter(|c| c.display_name.is_some())
                .map(PrincipalInfo::from),
            executor: task.executor.as_ref().map(PrincipalInfo::from),
            source_prompt: Some(task.prompt.clone()),
            copy_link_url,
            skill_spec,
            harness,
            fetch_error: None,
        }
    }

    pub fn from_agent_conversation_entry(
        entry: &AgentConversationEntry,
        task: Option<&AmbientAgentTask>,
        open_action: Option<WorkspaceAction>,
        copy_link_url: Option<String>,
    ) -> Self {
        let creator = entry
            .display
            .creator
            .name
            .clone()
            .map(|name| PrincipalInfo::new(name, None));
        let executor = entry.display.executor.as_ref().and_then(|e| {
            let display_name = e.name.clone().or_else(|| e.uid.clone())?;
            Some(PrincipalInfo {
                display_name,
                photo_url: None,
                uid: e.uid.clone(),
                is_service_account: e.principal_type.is_some_and(|pt| pt.is_service_account()),
            })
        });
        let created_at = Some(entry.display.created_at.with_timezone(&Local));
        let source_prompt = entry.display.initial_query.clone();
        let harness = entry.display.harness;

        if let Some(task_id) = entry.identity.ambient_agent_task_id {
            let error_message = task.and_then(|task| {
                task.state
                    .is_failure_like()
                    .then(|| task.status_message.as_ref().map(|m| m.message.clone()))
                    .flatten()
            });
            // Fall back to the entry's denormalized total when the task record isn't
            // currently loaded, so the panel stays consistent with the card metadata
            // (which always reads `entry.display.request_usage`).
            let credits = task
                .and_then(AmbientAgentTask::credits_used)
                .or(entry.display.request_usage);
            let cost_in_cents = task
                .and_then(AmbientAgentTask::cost_in_cents)
                .or(entry.display.cost_in_cents);
            let skill_spec = task
                .and_then(|task| task.agent_config_snapshot.as_ref())
                .and_then(|config| config.skill_spec.as_ref())
                .and_then(|spec_str| SkillSpec::from_str(spec_str).ok());

            return ConversationDetailsData {
                mode: PanelMode::Task {
                    task_id: Some(task_id),
                    directory: entry.display.working_directory.clone(),
                    display_status: Some(entry.display.status.clone()),
                    error_message,
                    environment_id: entry.display.environment_id.clone(),
                    runner_id: task
                        .and_then(|task| task.agent_config_snapshot.as_ref())
                        .and_then(|config| config.runner_id.clone()),
                    conversation_id: entry
                        .identity
                        .server_conversation_token
                        .as_ref()
                        .map(|token| token.as_str().to_string()),
                },
                title: entry.display.title.clone(),
                creator,
                executor,
                created_at,
                credits,
                cost_in_cents,
                run_time: task.and_then(AmbientAgentTask::run_time),
                artifacts: entry.display.artifacts.clone(),
                open_action,
                source_prompt,
                copy_link_url,
                skill_spec,
                harness,
                fetch_error: None,
            };
        }

        ConversationDetailsData {
            mode: PanelMode::Conversation {
                directory: entry.display.working_directory.clone(),
                server_conversation_id: entry
                    .identity
                    .server_conversation_token
                    .as_ref()
                    .map(|token| token.as_str().to_string()),
                ai_conversation_id: entry.identity.local_conversation_id,
                status: Some(entry.display.status.to_conversation_status()),
            },
            title: entry.display.title.clone(),
            creator,
            executor: None,
            created_at,
            credits: entry.display.request_usage,
            cost_in_cents: entry.display.cost_in_cents,
            run_time: None,
            artifacts: entry.display.artifacts.clone(),
            open_action,
            source_prompt,
            copy_link_url,
            skill_spec: None,
            harness,
            fetch_error: None,
        }
    }

    /// Minimal details data for when we only know the task id (e.g. shared sessions)
    /// but have not loaded the full `AmbientAgentTask` yet.
    pub(crate) fn from_task_id(
        task_id: AmbientAgentTaskId,
        fetch_error: Option<TaskFetchError>,
    ) -> Self {
        ConversationDetailsData {
            mode: PanelMode::Task {
                task_id: Some(task_id),
                directory: None,
                display_status: None,
                error_message: None,
                environment_id: None,
                runner_id: None,
                conversation_id: None,
            },
            title: "Cloud agent run".to_string(),
            creator: None,
            executor: None,
            created_at: None,
            credits: None,
            cost_in_cents: None,
            run_time: None,
            artifacts: vec![],
            open_action: None,
            source_prompt: None,
            copy_link_url: None,
            skill_spec: None,
            harness: None,
            fetch_error,
        }
    }

    #[allow(clippy::too_many_arguments)]
    #[allow(dead_code)]
    /// Used to populate the details panel from the management view, where we don't always have access
    /// to the full `AIConversation`.
    pub fn from_conversation_metadata(
        ai_conversation_id: AIConversationId,
        title: String,
        creator_name: Option<String>,
        created_at: DateTime<Local>,
        directory: Option<String>,
        credits_used: Option<f32>,
        conversation_id: Option<String>,
        artifacts: Vec<Artifact>,
        open_action: Option<WorkspaceAction>,
        status: Option<ConversationStatus>,
        initial_query: Option<String>,
        copy_link_url: Option<String>,
        harness: Option<Harness>,
    ) -> Self {
        ConversationDetailsData {
            mode: PanelMode::Conversation {
                directory,
                server_conversation_id: conversation_id,
                ai_conversation_id: Some(ai_conversation_id),
                status,
            },
            title,
            creator: creator_name.map(|name| PrincipalInfo::new(name, None)),
            executor: None,
            created_at: Some(created_at),
            credits: credits_used,
            cost_in_cents: None,
            run_time: None,
            open_action,
            artifacts,
            source_prompt: initial_query,
            copy_link_url,
            skill_spec: None,
            harness,
            fetch_error: None,
        }
    }
}

/// Events emitted by the ConversationDetailsPanel.
#[derive(Debug, Clone)]
pub enum ConversationDetailsPanelEvent {
    Close,
    OpenPlanNotebook { notebook_uid: NotebookId },
}

#[derive(Debug, Clone)]
pub enum ConversationDetailsPanelAction {
    Close,
}

pub fn init(_app: &mut AppContext) {}

pub struct ConversationDetailsPanel {
    _data: ConversationDetailsData,
}

impl ConversationDetailsPanel {
    pub fn new(_show_open_button: bool, _initial_width: f32, _ctx: &mut ViewContext<Self>) -> Self {
        Self {
            _data: ConversationDetailsData::default(),
        }
    }

    pub fn set_conversation_details(
        &mut self,
        data: ConversationDetailsData,
        _ctx: &mut ViewContext<Self>,
    ) {
        self._data = data;
    }
}

impl Entity for ConversationDetailsPanel {
    type Event = ConversationDetailsPanelEvent;
}

impl View for ConversationDetailsPanel {
    fn ui_name() -> &'static str {
        "ConversationDetailsPanel"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for ConversationDetailsPanel {
    type Action = ConversationDetailsPanelAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ConversationDetailsPanelAction::Close => ctx.emit(ConversationDetailsPanelEvent::Close),
        }
    }
}
