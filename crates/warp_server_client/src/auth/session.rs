use std::fmt;
use std::result::Result as StdResult;
use std::sync::Arc;

use anyhow::{Result, bail};
use instant::Duration;
use warp_server_auth::auth_state::AuthState;
use warp_server_auth::credentials::{AuthToken, Credentials, FirebaseToken, LoginToken};

use super::UserAuthenticationError;

#[derive(Clone, Debug)]
pub enum AuthEvent {
    NeedsReauth,
    IapChallengeReceived,
    AccessTokenRefreshed { token: AuthToken },
    StagingAccessBlocked,
    UserAccountDisabled,
}

/// Local-only session stub. All cloud/Firebase/OAuth network flows have been removed.
pub struct AuthSession {
    auth_state: Arc<AuthState>,
    auth_events_tx: async_channel::Sender<AuthEvent>,
}

impl fmt::Debug for AuthSession {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AuthSession").finish_non_exhaustive()
    }
}

impl AuthSession {
    pub fn new(
        _client: Arc<http_client::Client>,
        auth_state: Arc<AuthState>,
        auth_events_tx: async_channel::Sender<AuthEvent>,
    ) -> Self {
        Self {
            auth_state,
            auth_events_tx,
        }
    }

    pub fn auth_state(&self) -> &Arc<AuthState> {
        &self.auth_state
    }

    pub fn allowed_to_refresh_token(&self) -> bool {
        false
    }

    pub fn emit_needs_reauth(&self) {
        let _ = self.auth_events_tx.try_send(AuthEvent::NeedsReauth);
    }

    pub async fn get_or_refresh_access_token(&self) -> Result<AuthToken> {
        bail!("Cloud authentication is disabled in local-only Cadence")
    }

    pub async fn exchange_credentials(
        &self,
        token: LoginToken,
    ) -> StdResult<Credentials, UserAuthenticationError> {
        match token {
            LoginToken::ApiKey(key) => Ok(Credentials::ApiKey {
                key,
                owner_type: None,
            }),
            LoginToken::SessionCookie => Ok(Credentials::SessionCookie),
            LoginToken::Firebase(_) => Err(UserAuthenticationError::Unexpected(anyhow::anyhow!(
                "Cloud authentication is disabled in local-only Cadence"
            ))),
        }
    }

    pub async fn request_device_code(
        &self,
    ) -> StdResult<oauth2::StandardDeviceAuthorizationResponse, UserAuthenticationError> {
        Err(UserAuthenticationError::Unexpected(anyhow::anyhow!(
            "Device login is disabled in local-only Cadence"
        )))
    }

    pub async fn exchange_device_access_token(
        &self,
        _details: &oauth2::StandardDeviceAuthorizationResponse,
        _timeout: Duration,
    ) -> StdResult<FirebaseToken, UserAuthenticationError> {
        Err(UserAuthenticationError::Unexpected(anyhow::anyhow!(
            "Device login is disabled in local-only Cadence"
        )))
    }
}
