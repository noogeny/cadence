use anyhow::{Result, anyhow};
use async_trait::async_trait;
#[cfg(test)]
use mockall::automock;

use super::ServerApi;

#[cfg_attr(not(feature = "tui"), allow(dead_code))]
#[derive(serde::Serialize, serde::Deserialize)]
pub struct FactoryGitTokenResponse {
    pub token: String,
    expires_at: chrono::DateTime<chrono::Utc>,
}

impl FactoryGitTokenResponse {
    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    pub fn expires_in(&self, delta: chrono::TimeDelta) -> bool {
        self.expires_at < chrono::Utc::now() + delta
    }
}

#[cfg_attr(test, automock)]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait FactoryClient: 'static + Send + Sync {
    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    async fn get_factory_git_token(&self, uid: String) -> Result<FactoryGitTokenResponse>;
}

const LOCAL_ONLY_ERR: &str = "Local-only mode: cloud factory API removed";

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl FactoryClient for ServerApi {
    async fn get_factory_git_token(&self, _uid: String) -> Result<FactoryGitTokenResponse> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }
}
