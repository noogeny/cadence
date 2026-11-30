use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use parking_lot::FairMutex;
use session_sharing_protocol::common::{
    ActivePrompt, AgentPromptFailureReason, AgentPromptRequest, CLIAgentSessionState,
    CommandExecutionFailureReason, ControlAction, ControlActionFailureReason,
    LongRunningCommandAgentInteraction, ParticipantId, SelectedAgentModel,
    UniversalDeveloperInputContextUpdate, WriteToPtyFailureReason,
};
#[cfg(not(any(test, feature = "integration_tests")))]
use session_sharing_protocol::common::{
    LongRunningCommandAgentInteractionState, SelectedConversation, UniversalDeveloperInputContext,
};
use session_sharing_protocol::sharer::{
    AddGuestsResponse, FailedToInitializeSessionReason, Lifetime, LinkAccessLevelUpdateResponse,
    QuotaType, RemoveGuestResponse, SessionEndedReason, SessionSourceType,
    TeamAccessLevelUpdateResponse, UpdatePendingUserRoleResponse,
};
use warp_core::execution_mode::AppExecutionMode;
use warp_errors::report_error;
use warpui::{
    AppContext, ModelContext, ModelHandle, SingletonEntity, ViewContext, ViewHandle, WindowId,
};

use super::terminal_manager::{TerminalManager, TerminalSurfaceInit, TerminalSurfaceResult};
use crate::NetworkStatus;









use crate::context_chips::current_prompt::CurrentPrompt;
use crate::context_chips::prompt_snapshot::PromptSnapshot;
use crate::context_chips::prompt_type::PromptType;
use crate::editor::CrdtOperation;
use crate::features::FeatureFlag;
use crate::network::{NetworkStatusEvent, NetworkStatusKind};
use crate::pane_group::TerminalViewResources;
use crate::persistence::ModelEvent;
use crate::server::server_api::ServerApiProvider;
use crate::terminal::cli_agent_sessions::{
    CLIAgentInputState, CLIAgentSessionStatus, CLIAgentSessionsModel, CLIAgentSessionsModelEvent,
};
use crate::terminal::safe_mode_settings::get_secret_obfuscation_mode;
use crate::terminal::session_settings::{SessionSettings, SessionSettingsChangedEvent};








use crate::terminal::view::{Event as TerminalViewEvent};
use crate::terminal::writeable_pty::terminal_manager_util::wire_up_remote_server_controller_with_view;
use crate::terminal::{TerminalManager as TerminalManagerTrait, TerminalModel, TerminalView};
use crate::view_components::ToastFlavor;
#[cfg(not(any(test, feature = "integration_tests")))]
use crate::workspaces::user_workspaces::TeamScope;
use crate::workspaces::user_workspaces::{ResolvedTeamScope, UserWorkspaces};

const ACL_UPDATE_FAILURE_RESPONSE: &str = "Something went wrong. Please try again.";

/// Whether the given CRDT operation should be dropped when broadcasting
/// sharer input to viewers. In ambient agent sessions the sharer is a
/// headless worker — forwarding its selection ops would produce a phantom
/// cursor on the viewer side. Content ops (Edit / Undo) are kept so the
/// buffer stays in sync.
fn should_skip_sharer_op(is_ambient_session: bool, op: &CrdtOperation) -> bool {
    is_ambient_session && matches!(op, CrdtOperation::UpdateSelections(_))
}


/// Honors an already-authorized agent prompt. Callers must have already checked that
/// `participant_id` may submit this prompt. Routes to exactly one of three destinations:
/// - A live CLI-harness PTY, when one is already running for this pane.
/// - `PendingCliHarnessPromptQueue`, when this pane's task is configured for (registered
///   against) a third-party CLI harness whose session hasn't started a live PTY yet. This must
///   never fall through to the Oz path below: a 3rd-party-harness task has no local
///   `AIConversation` representation, so doing so would spawn a wrong, native "canonical"
///   conversation for the run (see `PendingCliHarnessPromptQueue`'s doc comment).
/// - The Oz harness, via `BlocklistAIController`, for every other (genuinely native) case.
fn accept_agent_prompt(
    terminal_view: &ViewHandle<TerminalView>,
    request: AgentPromptRequest,
    participant_id: ParticipantId,
    ctx: &mut AppContext,
) {
    // warp-server-injected follow-ups carry the query itself. Viewer-typed prompts and older
    // relays leave it unset; those are attributed to the viewer from presence so the server
    // never records them as the sharer's own input. A payload that does not decode is sent
    // with an explicit unavailable origin and falls back to `prompt` + `attachments`.
    let base = match request.user_query_b64.as_deref() {
        Some(encoded) => BaseUserQuery::decode_b64(encoded)
            .unwrap_or_else(|| BaseUserQuery::unattributed("user_query_unavailable")),
        None => {
            let presence = terminal_view
                .as_ref(ctx)
                .shared_session_presence_manager()
                .map(|manager| manager.as_ref(ctx));
            let profile =
                presence.and_then(|presence| presence.participant_profile(&participant_id));
            BaseUserQuery::for_viewer(profile)
        }
    };

    let terminal_view_id = terminal_view.id();
    if cli_harness_task_id.is_some()
        && CLIAgentSessionsModel::as_ref(ctx)
            .session(terminal_view_id)
            .is_some_and(|session| matches!(session.status, CLIAgentSessionStatus::Cancelled))
        || terminal_view
            .as_ref(ctx)
            .ai_controller()
            .as_ref(ctx)
            .rejects_shared_session_prompts(ctx)
    {
        return;
    }
    let has_active_cli_agent = CLIAgentSessionsModel::as_ref(ctx)
        .session(terminal_view_id)
        .is_some();
    if has_active_cli_agent {
        log::info!(
            "event=prompt_routed terminal_id={terminal_view_id:?} participant_id={participant_id} destination=live_cli",
        );
        // Reuse the rich input submit pipeline so agent-specific
        // strategies are applied. Bypasses the rich-input-UI side effects
        // (telemetry, draft clear, editor buffer clear, pending-image consumption).
        terminal_view.update(ctx, |view, ctx| {
            view.submit_text_to_cli_agent_pty(base.format_third_party_prompt(&request.prompt), ctx);
        });
        return;
    }

    // `register_cli_session` runs at harness setup time, before the harness process is
    // launched (see its call site in `AgentDriver::subscribe_to_cli_agent_session_events`), so
    // this is true independent of whether the CLI-harness session above has actually started a
    // live PTY yet.
    if let Some(task_id) = cli_harness_task_id {
        log::info!(
            "event=prompt_routed terminal_id={terminal_view_id:?} participant_id={participant_id} task_id={task_id} destination=pending_cli",
        );
        if !request.attachments.is_empty() {
            log::warn!(
                "accept_agent_prompt: dropping {} file attachment(s) from a shared-session \
                 prompt queued for task {task_id}'s not-yet-started CLI-harness session; \
                 attachment delivery to a CLI harness PTY is not supported",
                request.attachments.len()
            );
        }
        return;
    }

    // Execute the agent prompt in the Oz-harness case.
    terminal_view.update(ctx, |view, ctx| {
        // Restore the sharer's frozen visual state. The buffer is cleared by
        // system_clear_buffer when SentRequest fires from
        // execute_warp_agent_prompt_from_shared_session_injection.
        view.input().update(ctx, |input, ctx| {
            input.unfreeze_agent_input(false, ctx);
        });

        view.ai_controller().update(ctx, |ai_controller, ctx| {
            log::info!(
                "event=prompt_routed terminal_id={terminal_view_id:?} participant_id={participant_id} destination=native bound_conversation_id={:?}",
                ai_controller.native_prompt_conversation_id(),
            );
            ai_controller.execute_warp_agent_prompt_from_shared_session_injection(
                request.prompt.clone(),
                request.server_conversation_token,
                request.attachments.clone(),
                participant_id.clone(),
                Some(base),
                ctx,
            );
        });
    });
}

/// Configuration for constructing the GUI terminal surface.
pub(crate) struct TerminalViewSurfaceConfig {
    pub(crate) resources: TerminalViewResources,
    pub(crate) model_event_sender: Option<SyncSender<ModelEvent>>,
    pub(crate) window_id: WindowId,

    pub(crate) conversation_restoration: Option<ConversationRestorationInNewPaneType>,
    pub(crate) has_conversation_restoration: bool,
    pub(crate) is_historical: bool,
    pub(crate) should_use_live_appearance: bool,
    pub(crate) has_restored_command_blocks: bool,
}


/// Creates the GUI terminal surface and its manager-owned post-wiring closure.
pub(crate) fn create_terminal_view_surface(
    config: TerminalViewSurfaceConfig,
    surface_init: TerminalSurfaceInit,
    ctx: &mut AppContext,
) -> TerminalSurfaceResult<
    TerminalView,
    impl FnOnce(&mut TerminalManager<TerminalView>, &ViewHandle<TerminalView>, &mut AppContext) + use<>,
> {
    let TerminalSurfaceInit {
        wakeups_rx,
        model_events,
        model,
        sessions,
        size_info,
        colors,
        inactive_pty_reads_rx,
    } = surface_init;
    let TerminalViewSurfaceConfig {
        resources,
        model_event_sender,
        window_id,
        initial_input_config,
        conversation_restoration,
        has_conversation_restoration,
        is_historical,
        should_use_live_appearance,
        has_restored_command_blocks,
    } = config;
    let current_prompt = ctx.add_model(|ctx| {
        CurrentPrompt::new_with_model_events(
            sessions.clone(),
            Some((&model_events, model.clone())),
            ctx,
        )
    });
    let prompt_type = ctx.add_model(|ctx| PromptType::new_dynamic(current_prompt.clone(), ctx));
    let view = ctx.add_typed_action_view(window_id, |ctx| {
        TerminalView::new(
            resources,
            wakeups_rx,
            model_events,
            model,
            sessions,
            size_info,
            colors,
            model_event_sender,
            prompt_type.clone(),
            initial_input_config,
            conversation_restoration,
            Some(inactive_pty_reads_rx),
            false,
            ctx,
        )
    });

    TerminalSurfaceResult {
        surface: view,
        post_wire: move |terminal_manager: &mut TerminalManager<TerminalView>,
                         view: &ViewHandle<TerminalView>,
                         ctx: &mut AppContext| {
            // Append the session restoration separator to the block list if there are any
            // restored blocks (command blocks or AI conversations) to show.
            let should_show_restoration_separator = (has_conversation_restoration
                || has_restored_command_blocks)
                && !should_use_live_appearance;

            if should_show_restoration_separator {
                terminal_manager
                    .model()
                    .lock()
                    .block_list_mut()
                    .append_session_restoration_separator_to_block_list(is_historical);
            }

            // In unit tests, we know we aren't going to bootstrap a shell
            // so if we're waiting on starting a shared session until bootstrapped,
            // just attempt to start it now.
            #[cfg(test)]
            if matches!(
                terminal_manager.model().lock().shared_session_status(),
                SharedSessionStatus::SharePendingPreBootstrap { .. }
            ) {
                view.update(ctx, |view, ctx| {
                    view.attempt_to_share_session(
                        SharedSessionScrollbackType::All,
                        None,
                        SharedSessionSource::user(None),
                        false,
                        ctx,
                    )
                });
            }

            wire_up_remote_server_controller_with_view(
                &terminal_manager.remote_server_controller(),
                view,
                ctx,
            );

            // Wire up TerminalView-specific session sharing (sharer setup, prompt/presence/LLM/
            // input-mode/conversation broadcasts, agent-view registration, network status).
            terminal_manager.session_sharer = wire_up_terminal_view_session_sharing(
                view,
                current_prompt,
                prompt_type,
                terminal_manager.model(),
                window_id,
                ctx,
            );
        },
    }
}

/// Wires up `TerminalView`-specific session sharing: the local sharer (`Network`),
/// prompt/presence/LLM/input-mode/conversation broadcasts, agent-view registration, and
/// network-status reconnection handling. Returns the sharer cell the manager stores.
///
/// This is the GUI session-sharing boundary. The reusable protocol/model pieces
/// (`shared_session::sharer::Network`, ordered terminal event flow, shared handlers)
/// remain unchanged; this helper groups the `TerminalView`-dependent wiring so it is
/// easy to identify and work on separately from the generic manager.
#[allow(clippy::too_many_arguments)]
fn wire_up_terminal_view_session_sharing(
    view: &ViewHandle<TerminalView>,
    current_prompt: ModelHandle<CurrentPrompt>,
    prompt_type: ModelHandle<PromptType>,
    model: Arc<FairMutex<TerminalModel>>,
    window_id: WindowId,
    ctx: &mut AppContext,
) -> Rc<RefCell<Option<ModelHandle<Network>>>> {
    let session_sharer_clone = session_sharer.clone();

    // Send warp prompt updates.
    ctx.observe_model(&current_prompt, move |current_prompt, ctx| {
        // If for some reason ctx.notify() was called on the warp prompt but we're using ps1, do nothing.
        if *SessionSettings::as_ref(ctx).honor_ps1 {
            return
        }
        let prompt_snapshot = current_prompt.read(ctx, |current_prompt, ctx| {
            PromptSnapshot::from_current_prompt(current_prompt, ctx)
        });
        if let Some(network) = session_sharer_clone.borrow().as_ref() {
            let Ok(serialized_prompt) = serde_json::to_string(&prompt_snapshot) else {
                report_error!("Failed to serialize prompt snapshot to send active prompt update to shared session server");
                return
            };
            network.update(ctx, |network, _| {
                network.send_active_prompt_update_if_changed(session_sharing_protocol::common::ActivePrompt::WarpPrompt(serialized_prompt))
            });
        }
    });

    let session_sharer_clone = session_sharer.clone();
    ctx.subscribe_to_model(&SessionSettings::handle(ctx), move |_, event, ctx| {
        if let SessionSettingsChangedEvent::HonorPS1 { .. } = event {
            if !*SessionSettings::as_ref(ctx).honor_ps1 {
                // We don't need to send a WarpPrompt message here when turning off PS1 because this will be sent
                // as part of observing the warp prompt and sending messages on updates.
                return;
            }
            if let Some(network) = session_sharer_clone.borrow().as_ref() {
                network.update(ctx, |network, _| {
                    network.send_active_prompt_update_if_changed(
                        session_sharing_protocol::common::ActivePrompt::PS1,
                    )
                });
            }
        }
    });


    // Send model selection updates during session sharing
    let session_sharer_for_models = session_sharer.clone();
    let terminal_view_id = view.id();
    let weak_view_for_models = view.downgrade();
    let model_remote_update_guard = sharer_remote_update_guard.clone();
    ctx.subscribe_to_model(&LLMPreferences::handle(ctx), move |_prefs, event, ctx| {

        if !model_remote_update_guard.should_broadcast() {
            return;
        }

        if let Some(network) = session_sharer_for_models.borrow().as_ref() {
            let Some(window_id) = weak_view_for_models.window_id(ctx) else {
                return;
            };
            let scope = ResolvedTeamScope::from_scope(
                &UserWorkspaces::as_ref(ctx).team_context_for_window(window_id),
            );
            let selected_model_id: String = llm_prefs
                .get_active_base_model(&scope, ctx, Some(terminal_view_id))
                .id
                .clone()
                .into();

            // The send method will check if it actually changed and skip if not
            network.update(ctx, |network, _| {
                network.send_universal_developer_input_context_update(
                    UniversalDeveloperInputContextUpdate {
                        selected_model: Some(SelectedAgentModel::new(selected_model_id)),
                        ..Default::default()
                    },
                )
            });
        }
    });

    // Send input mode updates during session sharing.
    // When AgentView is enabled, we only send updates when in an active agent view.
    // For ambient agent sessions, input mode is controlled locally, so we skip sending updates.
    let session_sharer_for_input_mode = session_sharer.clone();
    let ai_input_model = view.as_ref(ctx).ai_input_model().clone();
    let agent_view_controller_for_input_mode = view.as_ref(ctx).agent_view_controller().clone();
    let model_for_input_mode = model.clone();
    let input_mode_remote_update_guard = sharer_remote_update_guard.clone();
    ctx.subscribe_to_model(&ai_input_model, move |_, event, ctx| {
        if !input_mode_remote_update_guard.should_broadcast() {
            return;
        }

        // In ambient agent sessions, input mode is controlled locally.
        if model_for_input_mode
            .lock()
            .is_shared_ambient_agent_session()
        {
            return;
        }

        // When AgentView is enabled, only send input mode updates when in an active agent view.
        if FeatureFlag::AgentView.is_enabled()
            && !agent_view_controller_for_input_mode.as_ref(ctx).is_active()
        {
            return;
        }

        let config = event.updated_config();
        if let Some(network) = session_sharer_for_input_mode.borrow().as_ref() {
            // The send method will check if it actually changed and skip if not
            network.update(ctx, |network, _| {
                network.send_universal_developer_input_context_update(
                    UniversalDeveloperInputContextUpdate {
                        input_mode: Some((*config).into()),
                        ..Default::default()
                    },
                )
            });
        }
    });

    let agent_view_controller = view.as_ref(ctx).agent_view_controller().clone();
    let active_session = view.as_ref(ctx).active_session().clone();

    let ai_context_model = view.as_ref(ctx).ai_context_model().clone();

    // Send selected conversation updates during session sharing.
    if FeatureFlag::AgentView.is_enabled() {
        // When agent view is enabled, we listen to the agent view controller
        // as the authoritative source for which conversation is selected.
        let session_sharer_for_conversation = session_sharer.clone();
        let ai_context_model_for_conversation = ai_context_model.clone();
        let conversation_remote_update_guard = sharer_remote_update_guard.clone();
        ctx.subscribe_to_model(
            &agent_view_controller,
            move |agent_view_controller, event, ctx| match event {
                
                
                
            },
        );
    } else {
        // When agent view is disabled, we fallback to the legacy behavior
        // of listening for pending query state changes to know which conversation is selected.
        let session_sharer_for_conversation = session_sharer.clone();
        let agent_view_controller_for_conversation = agent_view_controller.clone();
        let conversation_remote_update_guard = sharer_remote_update_guard.clone();
        ctx.subscribe_to_model(&ai_context_model, move |ai_context_model, event, ctx| {

            if !conversation_remote_update_guard.should_broadcast() {
                return;
            }

            TerminalManager::<TerminalView>::send_selected_conversation_update_for_sharer(
                &session_sharer_for_conversation,
                &agent_view_controller_for_conversation,
                &ai_context_model,
                ctx,
            );
        });
    }
    // Also send after a request is submitted so viewers stay pinned to the intended conversation
    let session_sharer_for_sent_request = session_sharer.clone();
    let agent_view_controller_for_sent_request = agent_view_controller.clone();
    let ai_context_model_for_sent_request = ai_context_model.clone();
    let ai_controller_for_sent_request = view.as_ref(ctx).ai_controller().clone();
    // Finally, when the server assigns a token, resend with the concrete token,
    // & when the user toggles auto-approve, fan out an update.
    let session_sharer_for_stream_init = session_sharer.clone();
    let view_id_for_stream_init = view.id();
    let weak_view_for_stream_init = view.downgrade();
    let auto_approve_remote_update_guard = sharer_remote_update_guard.clone();
    ctx.subscribe_to_model(
        &BlocklistAIHistoryModel::handle(ctx),
        move |_, event, ctx| {
            match event {
                
                
                // Upgrade a manual `User` share's sidecar `source_task_id`
                // from `None` to `Some(_)` once the active conversation
                // gets its `task_id`, so inherited child shares can
                // discover the orchestrator task. Existing viewers stay
                // on the old value (the protocol has no
                // `UpdateSourceType` upstream message) until they
                // reconnect.
                
                _ => {}
            }
        },
    );

    // Always wire up the model but check the flag when a share is attempted.
    TerminalManager::<TerminalView>::wire_up_session_sharer_with_view(
        view,
        prompt_type,
        session_sharer.clone(),
        model.clone(),
        window_id,
        sharer_remote_update_guard,
        ctx,
    );

    TerminalManager::<TerminalView>::handle_network_status_events(
        view,
        session_sharer.clone(),
        ctx,
    );

    session_sharer
}

impl TerminalManager<TerminalView> {
    /// Streams all historical agent conversations from this terminal to viewers.
    /// This is called when starting a shared  session mid-conversation so that viewers
    /// can see all conversation history and properly continue conversations.
    fn stream_historical_agent_conversations(
        terminal_view: &ViewHandle<TerminalView>,
        model: &Arc<FairMutex<TerminalModel>>,
        ctx: &mut AppContext,
    ) {

        if conversations.is_empty() {
            return;
        }

        // Get the sharer's participant id to use for historical conversations
        let sharer_id = terminal_view
            .as_ref(ctx)
            .shared_session_presence_manager()
            .map(|manager| manager.as_ref(ctx).sharer_id());

        model
            .lock()
            .send_agent_conversation_replay_started_for_shared_session();

        for event in events {
            model
                .lock()
                .send_agent_response_for_shared_session(&event, sharer_id.clone(), None);
        }
        model
            .lock()
            .send_agent_conversation_replay_ended_for_shared_session();
    }


    #[allow(clippy::too_many_arguments)]
    fn start_sharing_session(
        terminal_view: ViewHandle<TerminalView>,
        prompt_type: ModelHandle<PromptType>,
        shared_session_model: Rc<RefCell<Option<ModelHandle<Network>>>>,
        scrollback_type: SharedSessionScrollbackType,
        lifetime: Lifetime,
        source: SharedSessionSource,
        model: Arc<FairMutex<TerminalModel>>,
        window_id: WindowId,
        sharer_remote_update_guard: RemoteUpdateGuard,
        ctx: &mut AppContext,
    ) {
        let mut session_sharer = shared_session_model.borrow_mut();

        // If it's already being shared, then this should no-op.
        // In practice, this event shouldn't even be emitted if that's the case.
        if session_sharer.is_some() {
            log::warn!("Tried to share a session that's already being shared.");
            return;
        }
        log::info!("Starting shared session");

        // Record the source on the model so we can distinguish ambient agent
        // sessions from user-initiated shared sessions in the UI logic, and so
        // the orchestrator task id is discoverable regardless of which variant
        // the share is.
        model.lock().set_shared_session_source(source.clone());
        Self::log_shared_session_lifecycle(
            &terminal_view,
            &model,
            "start_requested",
            "trigger=terminal_view_start_sharing",
            ctx,
        );
        if matches!(source.source_type, SessionSourceType::AmbientAgent { .. }) {
            let terminal_view_id = terminal_view.id();
        }

        // Snapshot the conversation the user has selected at click time so the
        // share is linked to that run, even if selection drifts before the
        // server confirms session creation.
        let selected_conversation_id = terminal_view
            .as_ref(ctx)
            .ai_context_model()
            .as_ref(ctx)
            .selected_conversation_id(ctx);

        let active_prompt = if *SessionSettings::as_ref(ctx).honor_ps1 {
            ActivePrompt::PS1
        } else {
            let current_prompt_snapshot = prompt_type.as_ref(ctx).snapshot(ctx);
            let Ok(serialized_prompt) = serde_json::to_string(&current_prompt_snapshot) else {
                report_error!(
                    "Failed to serialize prompt snapshot to send active prompt update to shared session server"
                );
                return;
            };
            ActivePrompt::WarpPrompt(serialized_prompt)
        };

        let selection = terminal_view.read(ctx, |view, ctx| {
            view.get_shared_session_presence_selection(ctx)
        });

        let (events_tx, events_rx) = async_channel::unbounded();

        let scrollback_first_block_index = scrollback_type.first_block_index(&model.lock());

        // TODO: rather than picking which constructor we use here,
        // we might want to use a dedicated terminal manager for tests.
        cfg_if::cfg_if! {
            if #[cfg(any(test, feature = "integration_tests"))] {
                let _ = lifetime;
                let network = ctx.add_model(|ctx| Network::new_for_test(
                    model.clone(),
                    events_rx,
                    active_prompt,
                    selection,
                    max_session_size,
                    ctx,
                ));
            } else {
                let input_config = terminal_view.as_ref(ctx).input_config(ctx);
                let input_replica_id = terminal_view
                    .as_ref(ctx)
                    .input()
                    .as_ref(ctx)
                    .editor()
                    .as_ref(ctx)
                    .replica_id(ctx);
                // Compute current auto-approve state from the AI context model
                let auto_approve_agent_actions = terminal_view
                    .as_ref(ctx)
                    .ai_context_model()
                    .as_ref(ctx)
                    .pending_query_autoexecute_override(ctx)
                    .is_autoexecute_any_action();

                // Get selected conversation token to send in initial context
                let agent_view_controller =
                    terminal_view.as_ref(ctx).agent_view_controller().clone();
                let context_model = terminal_view.as_ref(ctx).ai_context_model().clone();

                let (
                    long_running_command_agent_interaction_state,
                    long_running_command_agent_interaction,
                ) = {
                    let model = model.lock();
                    let active_block = model.block_list().active_block();
                    if active_block.is_active_and_long_running() {
                        let state = if active_block.is_agent_in_control() {
                                LongRunningCommandAgentInteractionState::InControl
                            } else if active_block.is_agent_tagged_in() {
                                LongRunningCommandAgentInteractionState::TaggedIn
                            } else {
                                LongRunningCommandAgentInteractionState::NotInteracting
                            };
                        (
                            Some(state),
                            Some(LongRunningCommandAgentInteraction {
                                block_id: active_block.id().clone().into(),
                                state,
                            }),
                        )
                    } else {
                        (Some(LongRunningCommandAgentInteractionState::NotInteracting), None)
                    }
                };

                // Include CLI agent session state in initial context so
                // late-joining viewers see the footer immediately.
                let terminal_view_id = terminal_view.id();
                let cli_agent_session = {
                    let sessions_model = CLIAgentSessionsModel::as_ref(ctx);
                    match sessions_model.session(terminal_view_id) {
                        Some(session) => CLIAgentSessionState::Active {
                            cli_agent: session.agent.to_serialized_name(),
                            is_rich_input_open: sessions_model.is_input_open(terminal_view_id),
                        },
                        None => CLIAgentSessionState::Inactive,
                    }
                };

                let universal_developer_input_context = UniversalDeveloperInputContext {
                    input_mode: Some(input_config.into()),
                    selected_conversation,
                    auto_approve_agent_actions: Some(auto_approve_agent_actions),
                    selected_model: None,
                    long_running_command_agent_interaction_state,
                    long_running_command_agent_interaction,
                    cli_agent_session,
                };

                let team_uid = ResolvedTeamScope::from_scope(
                    &UserWorkspaces::as_ref(ctx).team_context_for_window(window_id),
                )
                .team_uid();
            }
        }

        // Secret redaction relies on a lookback, so it can't work with
        // real-time session sharing.
        model
            .lock()
            .disable_secret_obfuscation_for_shared_sesson_creator(scrollback_first_block_index);

        // Set the event sender on the model for ordered terminal events.
        model
            .lock()
            .set_ordered_terminal_events_for_shared_session_tx(events_tx);

        let shared_session_model_clone = shared_session_model.clone();
        ctx.subscribe_to_model(&network, move |network, event, ctx| match event {
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
            
        });

        *session_sharer = Some(network);
    }

    fn log_shared_session_lifecycle(
        terminal_view: &ViewHandle<TerminalView>,
        model: &Arc<FairMutex<TerminalModel>>,
        event: &'static str,
        details: impl std::fmt::Display,
        ctx: &AppContext,
    ) {
        let session_id = terminal_view.as_ref(ctx).shared_session_id().cloned();
        let (source_type, source_task_id) = {
            let model = model.lock();
            match model.shared_session_source() {
                Some(source) => {
                    let source_type = match &source.source_type {
                        SessionSourceType::User => "user",
                        SessionSourceType::AmbientAgent { .. } => "ambient_agent",
                    };
                    (
                        source_type,
                        source.orchestrator_task_id().map(str::to_owned),
                    )
                }
                None => ("unknown", None),
            }
        };
        log::info!(
            "Shared session local lifecycle: event={event} session_id={session_id:?} source_type={source_type} source_task_id={source_task_id:?} {details}"
        );
    }

    /// Contains necessary logic for stopping the current shared session.
    fn cleanup_shared_session(
        terminal_view: &ViewHandle<TerminalView>,
        model: Arc<FairMutex<TerminalModel>>,
        ctx: &mut AppContext,
    ) {
        let mut model_lock = model.lock();
        if !model_lock.shared_session_status().is_sharer() {
            log::warn!("Attempted to stop sharing current session that is not being shared");
            return;
        }

        model_lock.set_obfuscate_secrets(get_secret_obfuscation_mode(ctx));
        model_lock.clear_ordered_terminal_events_for_shared_session_tx();

        // Drop the lock so that it can be taken by the other entities that
        // need to do cleanup.
        drop(model_lock);


        terminal_view.update(ctx, |view, ctx| {
            view.on_session_share_ended(ctx);
        });
    }





    #[cfg(test)]
    pub fn session_sharer(&self) -> Rc<RefCell<Option<ModelHandle<Network>>>> {
        self.session_sharer.clone()
    }

    /// Returns the PTY process id, for integration tests.
    #[cfg(feature = "integration_tests")]
    pub fn pid(&self) -> Option<u32> {
        self.pid
    }
}

impl TerminalManagerTrait for TerminalManager<TerminalView> {
    fn model(&self) -> Arc<FairMutex<TerminalModel>> {
        self.model.clone()
    }
    fn recover_cloud_shell(
        &mut self,
        request: crate::terminal::shell_recovery::CloudShellRecoveryRequest,
        ctx: &mut ModelContext<Box<dyn TerminalManagerTrait>>,
    ) -> bool {
        TerminalManager::recover_cloud_shell(self, request, ctx)
    }
    fn replace_shell(
        &mut self,
        request: crate::terminal::shell_recovery::ShellReplacementRequest,
        ctx: &mut ModelContext<Box<dyn TerminalManagerTrait>>,
    ) -> anyhow::Result<()> {
        TerminalManager::replace_shell(self, request, ctx)
    }

    fn on_session_bootstrapped(
        &mut self,
        session_id: crate::terminal::model::session::SessionId,
        ctx: &mut ModelContext<Box<dyn TerminalManagerTrait>>,
    ) {
        TerminalManager::on_session_bootstrapped(self, session_id, ctx);
    }

    fn on_view_detached(
        &self,
        // The detach type is intentionally ignored: a sharer always stops sharing immediately,
        // even on a reversible `HiddenForClose` detach. This is desirable for security — a sharer
        // should not continue accepting commands from viewers while the session is not visible.
        detach_type: crate::pane_group::pane::DetachType,
        app: &mut AppContext,
    ) {
        let shared_session_status = self.model.lock().shared_session_status().clone();
        if shared_session_status.is_sharer() {
            Self::log_shared_session_lifecycle(
                &self.view,
                &self.model,
                "view_detached",
                format_args!("detach_type={detach_type:?}"),
                app,
            );
            let is_confirm_close_session =
                *SessionSettings::as_ref(app).should_confirm_close_session;
            // The window could close before the event from above is processed, so directly stop sharing here.
            Self::end_shared_session(
                &self.view,
                self.session_sharer.clone(),
                SessionEndedReason::EndedBySharer,
                self.model.clone(),
                app,
            )
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// Reports viewer input on a cloud agent's shared session so the agent driver can treat someone
/// debugging in the session as activity.
///
/// Scoped to those sessions because a cloud agent's sharer is a process that can hold the session
/// open on the strength of this signal. Ordinary shared sessions have no consumer for it, and
/// these fire at keystroke frequency.
fn emit_shared_session_viewer_input(view: &TerminalView, ctx: &mut ViewContext<TerminalView>) {
    if !view.model.lock().is_shared_ambient_agent_session() {
        return;
    }
    ctx.emit(TerminalViewEvent::SharedSessionViewerInput);
}

/// Send a Shutdown event to each PTY's event loop and waits for the
/// event loop to terminate.
/// This is needed on Windows to ensure all OpenConsole processes are
/// cleaned up before the main thread exits.
#[cfg(windows)]
pub fn shutdown_all_pty_event_loops(ctx: &mut AppContext) {
    let terminal_managers: Vec<ModelHandle<Box<dyn TerminalManagerTrait>>> = ctx.models_of_type();
    terminal_managers.into_iter().for_each(|terminal_manager| {
        terminal_manager.update(ctx, |terminal_manager, _ctx| {
            if let Some(manager) = terminal_manager
                .as_any_mut()
                .downcast_mut::<TerminalManager<TerminalView>>()
            {
                manager.shutdown_event_loop();
            }
        })
    })
}

#[cfg(test)]
#[path = "terminal_view_adaptor_tests.rs"]
mod tests;
