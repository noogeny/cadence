//! Derives the agent icon ([`IconWithStatusVariant`]) for a terminal view, so every surface
//! (vertical tabs, pane header, notifications) renders the same agent with the same brand
//! color, glyph, and status.
use warpui::{AppContext, SingletonEntity};

use crate::terminal::CLIAgent;
use crate::terminal::cli_agent_sessions::CLIAgentSessionsModel;
use crate::terminal::view::TerminalView;
use crate::ui_components::icon_with_status::IconWithStatusVariant;

/// Returns the agent-icon variant for a live [`TerminalView`], or `None` when the terminal is
/// not running a recognized CLI agent.
///
/// Status is only shown for plugin-backed sessions whose handler reports rich status;
/// command-detected sessions only know that an agent is running.
pub(crate) fn terminal_view_agent_icon_variant(
    terminal_view: &TerminalView,
    app: &AppContext,
) -> Option<IconWithStatusVariant> {
    let session = CLIAgentSessionsModel::as_ref(app)
        .session(terminal_view.id())
        .filter(|session| !matches!(session.agent, CLIAgent::Unknown))?;
    let status = (session.listener.is_some() && session.supports_rich_status())
        .then(|| session.status.to_conversation_status());
    Some(IconWithStatusVariant::CLIAgent {
        agent: session.agent,
        status,
    })
}
