mod session;

use std::result::Result as StdResult;
use std::sync::Arc;

use anyhow::{Result, anyhow};
use async_trait::async_trait;
use cloud_objects::ids::ServerId;
use instant::Duration;
#[cfg(any(test, feature = "test-util"))]
use mockall::automock;
pub use session::*;
use thiserror::Error;
pub use user_uid::{TEST_USER_EMAIL, TEST_USER_UID, UserUid};
use warp_errors::{AnyhowErrorExt, ErrorExt, register_error};
use warp_graphql::mutations::create_anonymous_user::{
    AnonymousUserType, CreateAnonymousUserResult,
};
use warp_graphql::mutations::expire_api_key::ExpireApiKeyResult;
use warp_graphql::mutations::generate_api_key::GenerateApiKeyResult;
use warp_graphql::mutations::mint_custom_token::MintCustomTokenResult;
use warp_graphql::mutations::update_user_settings::UpdateUserSettingsInput;
use warp_graphql::queries::api_keys::ApiKeyProperties;
use warp_graphql::queries::get_user::UserOutput as GqlUserOutput;
use warp_server_auth::credentials::{AuthToken, Credentials, FirebaseToken, LoginToken};
pub use warp_server_auth::user_uid;

use crate::base_client::BaseClient;
use crate::ids::ApiKeyUid;

pub const EXPERIMENT_ID_HEADER: &str = "X-Warp-Experiment-Id";

#[derive(Clone, Debug, serde::Deserialize)]
pub struct AgentIdentity {
    pub uid: String,
    pub name: String,
    pub available: bool,
}

#[derive(Copy, Clone, Debug, Default)]
pub struct SyncedUserSettings {
    pub is_cloud_conversation_storage_enabled: bool,
    pub is_crash_reporting_enabled: bool,
    pub is_telemetry_enabled: bool,
}

pub struct FetchUserResult {
    pub user_output: GqlUserOutput,
    pub credentials: Credentials,
    pub from_refresh: bool,
}

#[cfg_attr(any(test, feature = "test-util"), automock)]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait AuthClient: Send + Sync {
    async fn create_anonymous_user(
        &self,
        referral_code: Option<String>,
        anonymous_user_type: AnonymousUserType,
    ) -> Result<CreateAnonymousUserResult>;

    async fn get_or_refresh_access_token(&self) -> Result<AuthToken>;

    async fn fetch_user(
        &self,
        token: LoginToken,
        for_refresh: bool,
    ) -> StdResult<FetchUserResult, UserAuthenticationError>;

    async fn fetch_new_custom_token(&self) -> Result<MintCustomTokenResult>;

    fn on_custom_token_fetched(
        &self,
        response: Result<MintCustomTokenResult>,
    ) -> Result<String, MintCustomTokenError>;

    async fn fetch_user_properties<'a>(&self, auth_token: Option<&'a str>)
    -> Result<GqlUserOutput>;

    async fn get_user_settings(&self) -> Result<Option<SyncedUserSettings>>;

    async fn set_is_telemetry_enabled(&self, value: bool) -> Result<()>;

    async fn set_is_crash_reporting_enabled(&self, value: bool) -> Result<()>;

    async fn set_is_cloud_conversation_storage_enabled(&self, value: bool) -> Result<()>;

    async fn update_user_settings(&self, input: UpdateUserSettingsInput) -> Result<()>;

    async fn set_user_is_onboarded(&self) -> Result<bool>;

    async fn request_device_code(
        &self,
    ) -> StdResult<oauth2::StandardDeviceAuthorizationResponse, UserAuthenticationError>;

    async fn exchange_device_access_token(
        &self,
        details: &oauth2::StandardDeviceAuthorizationResponse,
        timeout: Duration,
    ) -> StdResult<FirebaseToken, UserAuthenticationError>;

    async fn list_api_keys(&self, team_uid: Option<ServerId>) -> Result<Vec<ApiKeyProperties>>;

    async fn create_api_key(
        &self,
        name: String,
        team_id: Option<cynic::Id>,
        agent_uid: Option<cynic::Id>,
        expires_at: Option<warp_graphql::scalars::Time>,
    ) -> Result<GenerateApiKeyResult>;

    async fn expire_api_key(&self, key_uid: &ApiKeyUid) -> Result<ExpireApiKeyResult>;

    async fn list_agent_identities(&self, team_uid: Option<ServerId>)
    -> Result<Vec<AgentIdentity>>;
}

/// Local-only no-op `AuthClient` implementation: never performs cloud authentication or GraphQL calls.
pub struct AuthClientImpl {
    _base_client: Arc<BaseClient>,
}

impl AuthClientImpl {
    pub fn new(base_client: Arc<BaseClient>) -> Self {
        Self {
            _base_client: base_client,
        }
    }
}

const LOCAL_ONLY_AUTH_ERROR: &str = "Local-only mode: cloud authentication is disabled";

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl AuthClient for AuthClientImpl {
    async fn create_anonymous_user(
        &self,
        _referral_code: Option<String>,
        _anonymous_user_type: AnonymousUserType,
    ) -> Result<CreateAnonymousUserResult> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    async fn get_or_refresh_access_token(&self) -> Result<AuthToken> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    async fn fetch_user(
        &self,
        _token: LoginToken,
        _for_refresh: bool,
    ) -> StdResult<FetchUserResult, UserAuthenticationError> {
        Err(UserAuthenticationError::DeniedAccessToken(
            LOCAL_ONLY_AUTH_ERROR.to_string(),
        ))
    }

    async fn fetch_new_custom_token(&self) -> Result<MintCustomTokenResult> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    fn on_custom_token_fetched(
        &self,
        _response: Result<MintCustomTokenResult>,
    ) -> Result<String, MintCustomTokenError> {
        Err(MintCustomTokenError::Unknown)
    }

    async fn fetch_user_properties<'a>(
        &self,
        _auth_token: Option<&'a str>,
    ) -> Result<GqlUserOutput> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    async fn get_user_settings(&self) -> Result<Option<SyncedUserSettings>> {
        Ok(None)
    }

    async fn set_is_telemetry_enabled(&self, _value: bool) -> Result<()> {
        Ok(())
    }

    async fn set_is_crash_reporting_enabled(&self, _value: bool) -> Result<()> {
        Ok(())
    }

    async fn set_is_cloud_conversation_storage_enabled(&self, _value: bool) -> Result<()> {
        Ok(())
    }

    async fn update_user_settings(&self, _input: UpdateUserSettingsInput) -> Result<()> {
        Ok(())
    }

    async fn set_user_is_onboarded(&self) -> Result<bool> {
        Ok(true)
    }

    async fn request_device_code(
        &self,
    ) -> StdResult<oauth2::StandardDeviceAuthorizationResponse, UserAuthenticationError> {
        Err(UserAuthenticationError::DeniedAccessToken(
            LOCAL_ONLY_AUTH_ERROR.to_string(),
        ))
    }

    async fn exchange_device_access_token(
        &self,
        _details: &oauth2::StandardDeviceAuthorizationResponse,
        _timeout: Duration,
    ) -> StdResult<FirebaseToken, UserAuthenticationError> {
        Err(UserAuthenticationError::DeniedAccessToken(
            LOCAL_ONLY_AUTH_ERROR.to_string(),
        ))
    }

    async fn list_api_keys(&self, _team_uid: Option<ServerId>) -> Result<Vec<ApiKeyProperties>> {
        Ok(Vec::new())
    }

    async fn create_api_key(
        &self,
        _name: String,
        _team_id: Option<cynic::Id>,
        _agent_uid: Option<cynic::Id>,
        _expires_at: Option<warp_graphql::scalars::Time>,
    ) -> Result<GenerateApiKeyResult> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    async fn expire_api_key(&self, _key_uid: &ApiKeyUid) -> Result<ExpireApiKeyResult> {
        Err(anyhow!(LOCAL_ONLY_AUTH_ERROR))
    }

    async fn list_agent_identities(
        &self,
        _team_uid: Option<ServerId>,
    ) -> Result<Vec<AgentIdentity>> {
        Ok(Vec::new())
    }
}

#[derive(Error, Debug)]
pub enum UserAuthenticationError {
    #[error("Authentication denied: {0}")]
    DeniedAccessToken(String),
    #[error("User account disabled: {0}")]
    UserAccountDisabled(String),
    #[error("Invalid state parameter in auth redirect")]
    InvalidStateParameter,
    #[error("Missing state parameter in auth redirect")]
    MissingStateParameter,
    #[error("Timed out requesting a sign-in link after {attempts} attempts")]
    DeviceCodeRequestTimedOut { attempts: usize },
    #[error("unexpected error occurred when fetching an ID token: {0:#}")]
    Unexpected(#[from] anyhow::Error),
}

impl ErrorExt for UserAuthenticationError {
    fn is_actionable(&self) -> bool {
        match self {
            UserAuthenticationError::DeniedAccessToken(_)
            | UserAuthenticationError::UserAccountDisabled(_)
            | UserAuthenticationError::DeviceCodeRequestTimedOut { .. } => false,
            UserAuthenticationError::Unexpected(error) => error.is_actionable(),
            UserAuthenticationError::InvalidStateParameter
            | UserAuthenticationError::MissingStateParameter => true,
        }
    }
}
register_error!(UserAuthenticationError);

#[derive(Error, Debug)]
pub enum MintCustomTokenError {
    #[error("Received a user facing error: {0}")]
    UserFacingError(String),
    #[error("Failed to create new custom token with unknown error")]
    Unknown,
}
