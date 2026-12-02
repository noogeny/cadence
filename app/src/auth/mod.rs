//! Local-only authentication stub for Cadence.
//!
//! All login screens, OAuth/SSO flows, Firebase token exchange, and logout dialogs
//! have been physically removed.

pub use auth_state::AuthStateProvider;
pub use warp_server_auth::auth_state;
use warpui::AppContext;

pub fn init(_app: &mut AppContext) {}

#[cfg(feature = "tui")]
pub fn web_logout_url_with_continue(_continue_url: &str) -> Option<String> {
    None
}

pub fn log_out(_app: &mut AppContext) {}
