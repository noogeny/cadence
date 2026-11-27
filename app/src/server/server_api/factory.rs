use anyhow::{Result, anyhow};
use async_trait::async_trait;
#[cfg(test)]
use mockall::automock;
use warp_graphql::mutations::upsert_runner::UpsertRunnerInput;
use warp_graphql::queries::get_runners::{Runner, RunnerSortBy};

use super::ServerApi;
use crate::server::team_scope::RequestTeamScope;

#[cfg_attr(target_family = "wasm", allow(dead_code))]
pub struct UpsertedRunner {
    pub runner: Runner,
    pub is_update: bool,
}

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
    async fn get_runners(
        &self,
        sort_by: Option<RunnerSortBy>,
        team_scope: Option<RequestTeamScope>,
    ) -> Result<Vec<Runner>>;

    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    async fn upsert_runner(
        &self,
        input: UpsertRunnerInput,
        team_scope: Option<RequestTeamScope>,
    ) -> Result<UpsertedRunner>;

    #[cfg_attr(target_family = "wasm", allow(dead_code))]
    async fn delete_runner(&self, uid: String) -> Result<String>;

    #[cfg_attr(not(feature = "tui"), allow(dead_code))]
    async fn get_factory_git_token(&self, uid: String) -> Result<FactoryGitTokenResponse>;
}

const LOCAL_ONLY_ERR: &str = "Local-only mode: cloud factory API removed";

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl FactoryClient for ServerApi {
    async fn get_runners(
        &self,
        _sort_by: Option<RunnerSortBy>,
        _team_scope: Option<RequestTeamScope>,
    ) -> Result<Vec<Runner>> {
        Ok(Vec::new())
    }

    async fn upsert_runner(
        &self,
        _input: UpsertRunnerInput,
        _team_scope: Option<RequestTeamScope>,
    ) -> Result<UpsertedRunner> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn delete_runner(&self, _uid: String) -> Result<String> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn get_factory_git_token(&self, _uid: String) -> Result<FactoryGitTokenResponse> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }
}
