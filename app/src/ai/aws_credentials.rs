use std::sync::Arc;
use std::time::Duration;

pub use ai::api_keys::AwsCredentials;
use ai::api_keys::{ApiKeyManager, AwsCredentialsState};
use futures::future::BoxFuture;
use parking_lot::FairMutex;
use warpui::{ModelContext, ModelHandle};

use crate::server::team_scope::RequestTeamScope;
use crate::terminal::model::terminal_model::TerminalModel;
use crate::terminal::model_events::ModelEventDispatcher;

/// Errors that can occur when loading AWS credentials.
#[derive(Debug, Clone)]
pub enum LoadAwsCredentialsError {
    NotConfigured,
    CredentialsLoadFailed(String),
}

impl std::fmt::Display for LoadAwsCredentialsError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotConfigured => write!(f, "No AWS credentials configured"),
            Self::CredentialsLoadFailed(msg) => {
                write!(f, "Failed to load AWS credentials: {msg}")
            }
        }
    }
}

impl std::error::Error for LoadAwsCredentialsError {}

#[allow(dead_code)]
pub(crate) const AWS_BEDROCK_STS_AUDIENCE: &str = "sts.amazonaws.com";
#[allow(dead_code)]
pub(crate) const BEDROCK_IDENTITY_TOKEN_DURATION: Duration = Duration::from_secs(60 * 60);

#[allow(dead_code)]
#[derive(Clone)]
pub(crate) struct BedrockOidcCredentialsConfig {
    pub task_id: String,
    pub role_arn: String,
    pub region: String,
}

#[allow(dead_code)]
pub(crate) fn bedrock_identity_token_error(error: anyhow::Error) -> anyhow::Error {
    error.context("Failed to mint AWS Bedrock task identity token")
}

#[allow(dead_code)]
pub(crate) fn aws_role_session_name(run_id: &str) -> String {
    format!("Oz_Run_{run_id}")
}

pub async fn load_aws_credentials_from_sdk(
    _profile: &str,
) -> Result<AwsCredentials, LoadAwsCredentialsError> {
    Err(LoadAwsCredentialsError::NotConfigured)
}

/// Extension trait for `ApiKeyManager` to handle AWS credential refresh (no-op in local-only Cadence).
pub trait AwsCredentialRefresher {
    fn register_model_event_dispatcher(
        &mut self,
        model_events: &ModelHandle<ModelEventDispatcher>,
        terminal_model: Arc<FairMutex<TerminalModel>>,
        ctx: &mut ModelContext<Self>,
    ) where
        Self: Sized;

    fn subscribe_to_settings_changes(&mut self, ctx: &mut ModelContext<Self>)
    where
        Self: Sized;
}

impl AwsCredentialRefresher for ApiKeyManager {
    fn register_model_event_dispatcher(
        &mut self,
        _model_events: &ModelHandle<ModelEventDispatcher>,
        _terminal_model: Arc<FairMutex<TerminalModel>>,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    fn subscribe_to_settings_changes(&mut self, ctx: &mut ModelContext<Self>) {
        self.set_aws_credentials_state(AwsCredentialsState::Disabled, ctx);
    }
}

pub(crate) fn refresh_local_chain_aws_credentials(
    manager: &mut ApiKeyManager,
    ctx: &mut ModelContext<ApiKeyManager>,
) {
    manager.set_aws_credentials_state(AwsCredentialsState::Disabled, ctx);
}

#[allow(dead_code)]
pub(crate) fn refresh_aws_credentials_oidc(
    _config: BedrockOidcCredentialsConfig,
    _request_scope: Option<RequestTeamScope>,
    manager: &mut ApiKeyManager,
    ctx: &mut ModelContext<ApiKeyManager>,
) -> BoxFuture<'static, Result<(), String>> {
    manager.set_aws_credentials_state(AwsCredentialsState::Disabled, ctx);
    futures::FutureExt::boxed(futures::future::ready(Err(
        "Cloud OIDC removed in local-only Cadence".to_string(),
    )))
}
