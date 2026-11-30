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
    let cli_harness_task_id = LocalAgentTaskSyncModel::as_ref(ctx)
        .cli_harness_task_id_for_terminal_view(terminal_view_id);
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
        PendingCliHarnessPromptQueue::handle(ctx).update(ctx, |queue, _ctx| {
            queue.queue(
                task_id,
                QueuedCliHarnessPrompt {
                    prompt: base.format_third_party_prompt(&request.prompt),
                    participant_id: participant_id.clone(),
                },
            );
        });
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


    pub(crate) has_conversation_restoration: bool,
    pub(crate) is_historical: bool,
    pub(crate) should_use_live_appearance: bool,
    pub(crate) has_restored_command_blocks: bool,
}



/// Resolves the block list used by the GUI `TerminalView` surface.
pub(crate) fn terminal_view_restored_blocks(
    restored_blocks: Option<&Vec<SerializedBlockListItem>>,
    conversation_restoration: &Option<ConversationRestorationInNewPaneType>,
) -> Option<Vec<SerializedBlockListItem>> {
    restored_blocks
        .filter(|blocks| !blocks.is_empty())
        .cloned()
        .or_else(|| match conversation_restoration {
            Some(ConversationRestorationInNewPaneType::Historical { conversation, .. })
            | Some(ConversationRestorationInNewPaneType::Forked { conversation, .. }) => {
                Some(conversation.to_serialized_blocklist_items())
            }
            Some(ConversationRestorationInNewPaneType::Startup { conversations, .. }) => {
                let mut items: Vec<_> = conversations
                    .iter()
                    .flat_map(|c| c.to_serialized_blocklist_items())
                    .collect();
                // Because there are multiple conversations that may have interleaved timestamps, we need to sort by start_ts
                items.sort_by_key(|item| item.start_ts());
                if items.is_empty() { None } else { Some(items) }
            }
            _ => None,
        })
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


impl TerminalManager<TerminalView> {
    /// Streams all historical agent conversations from this terminal to viewers.
    /// This is called when starting a shared  session mid-conversation so that viewers
    /// can see all conversation history and properly continue conversations.
    fn stream_historical_agent_conversations(
        terminal_view: &ViewHandle<TerminalView>,
        model: &Arc<FairMutex<TerminalModel>>,
        ctx: &mut AppContext,
    ) {
        // Get all conversations for this terminal view
        // Any conversation could be continued during session sharing
        let conversations: Vec<AIConversation> = BlocklistAIHistoryModel::as_ref(ctx)
            .all_live_conversations_for_terminal_surface(terminal_view.id())
            .filter(|conv| conv.exchange_count() > 0)
            .cloned()
            .collect();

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

        // Reconstruct and send all conversations' messages as ResponseEvent objects
        // Exchanges are sorted chronologically to handle interleaved conversations
        // Historical events use the original conversation token, so no need to pass forked_from.
        let events = reconstruct_response_events_from_conversations(&conversations);
        for event in events {
            model
                .lock()
                .send_agent_response_for_shared_session(&event, sharer_id.clone(), None);
        }
        model
            .lock()
            .send_agent_conversation_replay_ended_for_shared_session();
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

        model_lock.set_obfuscate_secrets(get_secret_obfuscation_mode(ctx));
        model_lock.clear_ordered_terminal_events_for_shared_session_tx();

        // Drop the lock so that it can be taken by the other entities that
        // need to do cleanup.
        drop(model_lock);


        terminal_view.update(ctx, |view, ctx| {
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
            self.view.update(app, |terminal_view, ctx| {
                // This emits an event that is handled in [`Self::end_shared_session`].
                // We still need to call this in order to emit a telemetry event.
                terminal_view.stop_sharing_session(
                    SharedSessionActionSource::Closed {
                        is_confirm_close_session,
                    },
                    ctx,
                )
            });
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
