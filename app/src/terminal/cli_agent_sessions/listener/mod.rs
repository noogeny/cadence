use warpui::{EntityId, ModelContext, ModelHandle, SingletonEntity};

use super::{CLIAgentEvent, CLIAgentSessionsModel};
use crate::features::FeatureFlag;
use crate::terminal::CLIAgent;
use crate::terminal::cli_agent_sessions::event::{
    CLIAgentEventPayload, CLIAgentEventSource, CLIAgentEventType, parse_event,
};
use crate::terminal::model_events::{ModelEvent, ModelEventDispatcher};

/// Per-agent handler that filters and transforms parsed CLI agent events.
/// Each CLI agent can have a different implementation depending on which events
/// it cares about.
trait CLIAgentSessionHandler {
    /// Attempt to parse a raw `PluggableNotification` into a typed event.
    /// The default implementation delegates to the structured JSON parser
    /// (`parse_event`); agents with non-JSON notification formats (e.g. Codex
    /// OSC 9 plain text) should override this.
    ///
    /// `plugin_already_active` is true when the session has already received a
    /// structured OSC 777 notification; Codex uses it to drop OSC 9 fallback
    /// once the rich plugin is active. Other handlers ignore it.
    fn try_parse(
        &mut self,
        title: Option<&str>,
        body: &str,
        plugin_already_active: bool,
    ) -> Option<CLIAgentEvent> {
        let _ = plugin_already_active;
        parse_event(title, body)
    }

    /// Decide whether a parsed event should be forwarded to the sessions model.
    /// Returns the event (possibly transformed) if it should be processed.
    fn handle_event(&mut self, event: CLIAgentEvent) -> Option<CLIAgentEvent>;
}

/// Returns `true` if the given CLI agent has a supported session handler.
pub fn is_agent_supported(agent: &CLIAgent) -> bool {
    matches!(
        agent,
        CLIAgent::Claude
            | CLIAgent::OpenCode
            | CLIAgent::Codex
            | CLIAgent::Gemini
            | CLIAgent::Auggie
            | CLIAgent::Droid
            | CLIAgent::Pi
            | CLIAgent::OhMyPi
            | CLIAgent::Grok
            | CLIAgent::Muse
            | CLIAgent::WarpTui
            | CLIAgent::Antigravity
    )
}

/// Creates the appropriate handler for the given CLI agent.
fn create_handler(agent: &CLIAgent) -> Option<Box<dyn CLIAgentSessionHandler>> {
    match agent {
        // Auggie and Pi are supported via community-maintained plugins
        // (https://github.com/augmentmoogi/auggie-warp,
        // https://github.com/badlogic/pi-mono). OhMyPi emits these structured
        // OSC 777 events natively. Droid can be supported by user-configured
        // hooks or future integrations that emit the same events. We don't ship
        // install flows for these agents here — we just listen.
        // WarpTui emits OSC 777 events directly (no external plugin needed).
        CLIAgent::Claude
        | CLIAgent::OpenCode
        | CLIAgent::Gemini
        | CLIAgent::Auggie
        | CLIAgent::Droid
        | CLIAgent::Pi
        | CLIAgent::OhMyPi
        | CLIAgent::Muse
        | CLIAgent::WarpTui
        | CLIAgent::Antigravity => Some(Box::new(DefaultSessionListener)),
        CLIAgent::Codex | CLIAgent::Grok => {
            Some(Box::new(Osc9FallbackSessionHandler { agent: *agent }))
        }
        CLIAgent::Hermes
        | CLIAgent::Kiro
        | CLIAgent::Amp
        | CLIAgent::Copilot
        | CLIAgent::CursorCli
        | CLIAgent::Goose
        | CLIAgent::Vibe
        | CLIAgent::Unknown => None,
    }
}

/// Default handler shared by agents whose events need no special filtering
/// beyond skipping the initial `SessionStart`.
struct DefaultSessionListener;

impl CLIAgentSessionHandler for DefaultSessionListener {
    fn handle_event(&mut self, event: CLIAgentEvent) -> Option<CLIAgentEvent> {
        // Skip session_start events (handled during listener construction)
        if event.event == CLIAgentEventType::SessionStart {
            return None;
        }

        Some(event)
    }
}

struct Osc9FallbackSessionHandler {
    agent: CLIAgent,
}

impl Osc9FallbackSessionHandler {
    fn parse_osc9_text(agent: CLIAgent, body: &str) -> Option<CLIAgentEvent> {
        let body = body.trim();
        if body.is_empty() {
            return None;
        }

        Some(CLIAgentEvent {
            v: 1,
            agent,
            event: CLIAgentEventType::Stop,
            session_id: None,
            cwd: None,
            project: None,
            payload: CLIAgentEventPayload {
                // Codex OSC 9 body contains the assistant's reply text, not the user prompt/title.
                response: Some(body.to_owned()),
                ..Default::default()
            },
            source: CLIAgentEventSource::CodexOsc9Fallback,
        })
    }
}

impl CLIAgentSessionHandler for Osc9FallbackSessionHandler {
    fn try_parse(
        &mut self,
        title: Option<&str>,
        body: &str,
        plugin_already_active: bool,
    ) -> Option<CLIAgentEvent> {
        if let Some(event) = parse_event(title, body) {
            if event.agent != self.agent {
                return None;
            }
            if self.agent == CLIAgent::Codex && !FeatureFlag::CodexPlugin.is_enabled() {
                return None;
            }
            return Some(event);
        }
        // OSC 9 notifications have no title. Skip OSC 9 once the rich plugin is
        // active, otherwise we'd process both OSC 777 and OSC 9 notifications.
        if title.is_some() || plugin_already_active {
            return None;
        }
        Self::parse_osc9_text(self.agent, body)
    }

    fn handle_event(&mut self, event: CLIAgentEvent) -> Option<CLIAgentEvent> {
        Some(event)
    }
}

/// Per-agent listener that subscribes to PTY events and forwards them to the
/// sessions model. Stored on [`super::CLIAgentSession`] so its lifetime is
/// tied to the session; dropping the handle cleans up the subscription.
pub struct CLIAgentSessionListener {
    terminal_view_id: EntityId,
    inner: Box<dyn CLIAgentSessionHandler>,
    #[cfg(not(target_family = "wasm"))]
    _antigravity_poller: Option<warpui::r#async::SpawnedFutureHandle>,
    #[cfg(not(target_family = "wasm"))]
    _claude_subagent_poller: Option<warpui::r#async::SpawnedFutureHandle>,
    #[cfg(not(target_family = "wasm"))]
    _codex_subagent_poller: Option<warpui::r#async::SpawnedFutureHandle>,
}

impl warpui::Entity for CLIAgentSessionListener {
    type Event = ();
}

impl CLIAgentSessionListener {
    pub fn new(
        terminal_view_id: EntityId,
        agent: CLIAgent,
        model_event_dispatcher: &ModelHandle<ModelEventDispatcher>,
        ctx: &mut ModelContext<Self>,
    ) -> Self {
        let handler =
            create_handler(&agent).expect("is_agent_supported must be checked before calling new");

        // Subscribe to subsequent OSC events from this terminal's PTY.
        // Parsing is delegated to the handler's `try_parse`; the handler's
        // `handle_event` then filters/transforms the result.
        ctx.subscribe_to_model(model_event_dispatcher, move |me, _, event, ctx| {
            if let ModelEvent::PluggableNotification { title, body } = event {
                let view_id = me.terminal_view_id;
                let plugin_already_active = CLIAgentSessionsModel::as_ref(ctx)
                    .session(view_id)
                    .is_some_and(|session| session.received_rich_notification);
                let Some(parsed) =
                    me.inner
                        .try_parse(title.as_deref(), body, plugin_already_active)
                else {
                    return;
                };
                if let Some(event) = me.inner.handle_event(parsed) {
                    CLIAgentSessionsModel::handle(ctx).update(ctx, |sessions_model, ctx| {
                        sessions_model.update_from_event(view_id, &event, ctx);
                    });
                }
            }
        });

        #[cfg(not(target_family = "wasm"))]
        let antigravity_poller = if agent == CLIAgent::Antigravity {
            let started_at = chrono::Utc::now();
            Some(Self::schedule_antigravity_poll(
                terminal_view_id,
                started_at,
                std::time::Duration::from_millis(400),
                ctx,
            ))
        } else {
            None
        };

        #[cfg(not(target_family = "wasm"))]
        let claude_subagent_poller = if agent == CLIAgent::Claude {
            let started_at = chrono::Utc::now();
            Some(Self::schedule_claude_subagent_poll(
                terminal_view_id,
                started_at,
                std::time::Duration::from_millis(800),
                ctx,
            ))
        } else {
            None
        };

        #[cfg(not(target_family = "wasm"))]
        let codex_subagent_poller = if agent == CLIAgent::Codex {
            let started_at = chrono::Utc::now();
            Some(Self::schedule_codex_subagent_poll(
                terminal_view_id,
                started_at,
                std::time::Duration::from_millis(800),
                ctx,
            ))
        } else {
            None
        };

        Self {
            terminal_view_id,
            inner: handler,
            #[cfg(not(target_family = "wasm"))]
            _antigravity_poller: antigravity_poller,
            #[cfg(not(target_family = "wasm"))]
            _claude_subagent_poller: claude_subagent_poller,
            #[cfg(not(target_family = "wasm"))]
            _codex_subagent_poller: codex_subagent_poller,
        }
    }

    #[cfg(not(target_family = "wasm"))]
    fn schedule_codex_subagent_poll(
        terminal_view_id: EntityId,
        started_at: chrono::DateTime<chrono::Utc>,
        delay: std::time::Duration,
        ctx: &mut ModelContext<Self>,
    ) -> warpui::r#async::SpawnedFutureHandle {
        ctx.spawn(
            async move {
                warpui::r#async::Timer::after(delay).await;
            },
            move |me, _, ctx| {
                let (cwd, session_id) = {
                    let model = CLIAgentSessionsModel::as_ref(ctx);
                    let Some(session) = model.session(terminal_view_id) else {
                        return;
                    };
                    if session.agent != CLIAgent::Codex {
                        return;
                    }
                    let cwd = session.session_context.cwd.clone().or_else(|| {
                        crate::cockpit::LocalCockpitModel::as_ref(ctx)
                            .cwd_for_terminal(terminal_view_id)
                    });
                    (cwd, session.session_context.session_id.clone())
                };

                if cwd.is_none() && session_id.is_none() {
                    me._codex_subagent_poller = Some(Self::schedule_codex_subagent_poll(
                        terminal_view_id,
                        started_at,
                        std::time::Duration::from_secs(2),
                        ctx,
                    ));
                    return;
                }

                me._codex_subagent_poller = Some(ctx.spawn(
                    blocking::unblock(move || {
                        super::codex_subagent_sync::scan_thread_snapshot(
                            cwd.as_deref(),
                            session_id.as_deref(),
                            started_at,
                            12,
                        )
                    }),
                    move |me, snapshot, ctx| {
                        CLIAgentSessionsModel::handle(ctx).update(ctx, |sessions_model, ctx| {
                            sessions_model.sync_codex_session_status(
                                terminal_view_id,
                                snapshot.thread_id,
                                snapshot.title,
                                snapshot.live_status,
                                snapshot.subagents,
                                ctx,
                            );
                        });
                        me._codex_subagent_poller = Some(Self::schedule_codex_subagent_poll(
                            terminal_view_id,
                            started_at,
                            std::time::Duration::from_secs(1),
                            ctx,
                        ));
                    },
                ));
            },
        )
    }

    #[cfg(not(target_family = "wasm"))]
    fn schedule_claude_subagent_poll(
        terminal_view_id: EntityId,
        started_at: chrono::DateTime<chrono::Utc>,
        delay: std::time::Duration,
        ctx: &mut ModelContext<Self>,
    ) -> warpui::r#async::SpawnedFutureHandle {
        ctx.spawn(
            async move {
                warpui::r#async::Timer::after(delay).await;
            },
            move |me, _, ctx| {
                let (cwd, session_id) = {
                    let model = CLIAgentSessionsModel::as_ref(ctx);
                    let Some(session) = model.session(terminal_view_id) else {
                        return;
                    };
                    if session.agent != CLIAgent::Claude {
                        return;
                    }
                    let cwd = session.session_context.cwd.clone().or_else(|| {
                        crate::cockpit::LocalCockpitModel::as_ref(ctx)
                            .cwd_for_terminal(terminal_view_id)
                    });
                    (cwd, session.session_context.session_id.clone())
                };

                if cwd.is_none() {
                    me._claude_subagent_poller = Some(Self::schedule_claude_subagent_poll(
                        terminal_view_id,
                        started_at,
                        std::time::Duration::from_secs(2),
                        ctx,
                    ));
                    return;
                }

                me._claude_subagent_poller = Some(ctx.spawn(
                    blocking::unblock(move || {
                        super::claude_subagent_sync::scan_session_snapshot(
                            cwd.as_deref(),
                            session_id.as_deref(),
                            started_at,
                            12,
                        )
                    }),
                    move |me, snapshot, ctx| {
                        CLIAgentSessionsModel::handle(ctx).update(ctx, |sessions_model, ctx| {
                            sessions_model.sync_session_metadata(
                                terminal_view_id,
                                snapshot.session_id,
                                snapshot.title,
                                snapshot.subagents,
                                ctx,
                            );
                        });
                        me._claude_subagent_poller = Some(Self::schedule_claude_subagent_poll(
                            terminal_view_id,
                            started_at,
                            std::time::Duration::from_secs(2),
                            ctx,
                        ));
                    },
                ));
            },
        )
    }

    #[cfg(not(target_family = "wasm"))]
    fn schedule_antigravity_poll(
        terminal_view_id: EntityId,
        started_at: chrono::DateTime<chrono::Utc>,
        delay: std::time::Duration,
        ctx: &mut ModelContext<Self>,
    ) -> warpui::r#async::SpawnedFutureHandle {
        ctx.spawn(
            async move {
                warpui::r#async::Timer::after(delay).await;
            },
            move |me, _, ctx| {
                let (cwd, bound_id, claimed_ids) = {
                    let model = CLIAgentSessionsModel::as_ref(ctx);
                    let Some(session) = model.session(terminal_view_id) else {
                        return;
                    };
                    if session.agent != CLIAgent::Antigravity {
                        return;
                    }
                    let cwd = session.session_context.cwd.clone().or_else(|| {
                        crate::cockpit::LocalCockpitModel::as_ref(ctx)
                            .cwd_for_terminal(terminal_view_id)
                    });
                    (
                        cwd,
                        session.session_context.session_id.clone(),
                        model.claimed_antigravity_session_ids(terminal_view_id),
                    )
                };

                me._antigravity_poller = Some(ctx.spawn(
                    blocking::unblock(move || {
                        super::antigravity_sync::find_matching_conversation(
                            cwd.as_deref(),
                            bound_id.as_deref(),
                            &claimed_ids,
                            started_at,
                        )
                    }),
                    move |me, matched, ctx| {
                        if let Some(summary) = matched {
                            let subagents: Vec<super::CLIAgentSubagent> = summary
                                .subagents
                                .into_iter()
                                .map(|sub| super::CLIAgentSubagent {
                                    id: sub.conversation_id,
                                    name: sub.name,
                                    title: sub.title,
                                    is_running: sub.is_running,
                                    depth: sub.depth,
                                    updated_at: sub.last_modified_utc,
                                })
                                .collect();
                            CLIAgentSessionsModel::handle(ctx).update(
                                ctx,
                                |sessions_model, ctx| {
                                    sessions_model.sync_antigravity_session(
                                        terminal_view_id,
                                        summary.conversation_id,
                                        summary.title,
                                        summary.is_running,
                                        subagents,
                                        ctx,
                                    );
                                },
                            );
                        }
                        me._antigravity_poller = Some(Self::schedule_antigravity_poll(
                            terminal_view_id,
                            started_at,
                            std::time::Duration::from_millis(1500),
                            ctx,
                        ));
                    },
                ));
            },
        )
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
