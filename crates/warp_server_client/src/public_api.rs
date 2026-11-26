use std::collections::BTreeMap;

use anyhow::{Context as _, Result};
use cloud_objects::ids::ServerId;
use serde::de::DeserializeOwned;
use warp_core::channel::ChannelState;
use warp_errors::{ErrorExt, register_error};
use warp_graphql::platform_error::{PlatformErrorInfo, PlatformErrorMessageFormat};

use crate::base_client::{AmbientHeaderPolicy, BaseClient, TEAM_UID_HEADER};

#[derive(serde::Deserialize)]
pub struct PresignedDownloadResponse {
    pub url: String,
}

/// Typed error for HTTP operations so retry classifiers can inspect status failures.
#[derive(Debug, thiserror::Error)]
#[error("HTTP request failed with status {status}: {body}")]
pub struct HttpStatusError {
    pub status: u16,
    pub body: String,
    platform_error: Option<PlatformErrorInfo>,
    api_error_message: Option<String>,
}

impl HttpStatusError {
    pub fn new(status: u16, body: String) -> Self {
        let api_error = serde_json::from_str::<PublicApiError>(&body).ok();
        let platform_error = api_error.as_ref().and_then(PublicApiError::platform_error);
        let api_error_message = api_error.map(|error| error.error);
        Self {
            status,
            body,
            platform_error,
            api_error_message,
        }
    }

    pub fn platform_error(&self) -> Option<&PlatformErrorInfo> {
        self.platform_error.as_ref()
    }

    fn api_error_message(&self) -> Option<&str> {
        self.api_error_message.as_deref()
    }
}

impl ErrorExt for HttpStatusError {
    fn is_actionable(&self) -> bool {
        !matches!(self.status, 408 | 429)
    }
}

register_error!(HttpStatusError);

#[derive(serde::Deserialize)]
struct PublicApiError {
    error: String,
    #[serde(rename = "type")]
    type_uri: Option<String>,
    title: Option<String>,
    status: Option<i32>,
    detail: Option<String>,
    #[serde(rename = "instance")]
    _instance: Option<String>,
    retryable: Option<bool>,
    debug: Option<String>,
    trace_id: Option<String>,
    #[serde(flatten)]
    metadata: BTreeMap<String, serde_json::Value>,
}

impl PublicApiError {
    fn platform_error(&self) -> Option<PlatformErrorInfo> {
        let code = self
            .type_uri
            .as_deref()?
            .strip_prefix("https://docs.warp.dev/errors/")
            .and_then(|code| code.parse().ok())?;
        let title = self.title.clone()?;
        let user_facing_messages =
            BTreeMap::from([(PlatformErrorMessageFormat::PlainText, title.clone())]);
        let metadata = self
            .metadata
            .iter()
            .filter_map(|(key, value)| value.as_str().map(|value| (key.clone(), value.to_string())))
            .collect();

        Some(PlatformErrorInfo {
            error_message: Some(title),
            code,
            http_status: self.status,
            user_facing_messages,
            detail: self.detail.clone(),
            retryable: self.retryable?,
            is_user_error: None,
            metadata,
            debug: self.debug.clone(),
            metrics_category: None,
            trace_id: self.trace_id.clone(),
        })
    }
}

impl BaseClient {
    /// Disabled in local-only mode.
    pub async fn download_presigned(&self, _url: &str) -> Result<bytes::Bytes> {
        Err(anyhow::anyhow!(
            "Local-only mode: presigned downloads are disabled"
        ))
    }

    pub async fn get_public_api_response(&self, path: &str) -> Result<http_client::Response> {
        self.get_public_api_response_for_team(path, None).await
    }

    pub async fn get_public_api_response_for_team(
        &self,
        _path: &str,
        _team_uid: Option<ServerId>,
    ) -> Result<http_client::Response> {
        Err(anyhow::anyhow!(
            "Local-only mode: server API requests are disabled"
        ))
    }

    pub async fn get_public_api<R>(&self, path: &str) -> Result<R>
    where
        R: DeserializeOwned,
    {
        self.get_public_api_for_team(path, None).await
    }

    pub async fn get_public_api_for_team<R>(
        &self,
        path: &str,
        team_uid: Option<ServerId>,
    ) -> Result<R>
    where
        R: DeserializeOwned,
    {
        let response = self
            .get_public_api_response_for_team(path, team_uid)
            .await?;
        let response_url = response.url().clone();
        response
            .json::<R>()
            .await
            .with_context(|| format!("Failed to deserialize response from {response_url}"))
    }
}

#[cfg(test)]
#[path = "public_api_tests.rs"]
mod tests;
