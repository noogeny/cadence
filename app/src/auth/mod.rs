//! Local-only authentication stub for Cadence.
//!
//! All login screens, OAuth/SSO flows, Firebase token exchange, and logout dialogs
//! have been physically removed.

pub mod auth_manager;
pub use auth_manager::AuthManager;
pub use warp_server_auth::{auth_state, credentials, user, user_uid};
pub use auth_state::AuthStateProvider;
pub use user_uid::UserUid;

use warpui::AppContext;

/// Placeholder kept only for disabled legacy action variants that have not yet been removed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AuthViewVariant {
    Initial,
    RequireLoginCloseable,
    ShareRequirementCloseable,
}

/// Placeholder kept for legacy auth redirect payloads (always ignored in local-only mode).
#[derive(Clone, Debug)]
pub struct AuthRedirectPayload;

impl AuthRedirectPayload {
    pub fn from_url(_url: url::Url) -> anyhow::Result<Self> {
        anyhow::bail!("Cloud authentication is disabled in local-only Cadence")
    }
}

pub mod auth_view_modal {
    pub use super::{AuthRedirectPayload, AuthViewVariant};
}

pub fn init(_app: &mut AppContext) {}

pub fn web_logout_url() -> String {
    "http://127.0.0.1:0/local-only".to_string()
}

#[cfg(feature = "tui")]
pub fn web_logout_url_with_continue(_continue_url: &str) -> Option<String> {
    None
}

pub fn maybe_log_out(_app: &mut AppContext) {}

pub fn log_out(_app: &mut AppContext) {}
