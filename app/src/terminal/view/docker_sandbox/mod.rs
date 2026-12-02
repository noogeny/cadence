use warpui::ViewContext;
#[cfg(not(target_family = "wasm"))]
use warpui::{View, ViewHandle};

use super::TerminalView;
#[cfg(feature = "remote_tty")]
use crate::terminal::remote_tty::TerminalManager as RemoteTtyTerminalManager;

/// Default base Docker image used for newly created sandbox shells.
///
/// `None` means "let sbx pick its own default template".
///
/// TODO(advait): Replace this with the base image read off the associated
/// `AmbientAgentEnvironment` (see `BaseImage::DockerImage`). Requires moving
/// the environment lookup ahead of `create_and_push_docker_sandbox`, which
/// currently happens asynchronously in `initialize_docker_sandbox_environment`
/// after the PTY is spawned. Tracked in Ben's review comment on PR #24550.
#[cfg(feature = "local_tty")]
pub(crate) const DEFAULT_DOCKER_SANDBOX_BASE_IMAGE: Option<&str> = None;

impl TerminalView {
    /// Kick off async environment initialization for a docker sandbox terminal.
    #[cfg(not(target_family = "wasm"))]
    pub(crate) fn initialize_docker_sandbox_environment<V: View>(
        _terminal_view: &ViewHandle<TerminalView>,
        _ctx: &mut ViewContext<V>,
    ) {
    }
}
