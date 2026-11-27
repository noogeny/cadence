use anyhow::{Result, anyhow};
use async_trait::async_trait;
#[cfg(test)]
use mockall::{automock, predicate::*};

use super::ServerApi;
use crate::auth::UserUid;
use crate::cloud_object::CloudObjectEventEntrypoint;
use crate::server::ids::ServerId;
use crate::workspaces::user_workspaces::{
    WorkspacesMetadataResponse, WorkspacesMetadataWithPricing,
};
use crate::workspaces::workspace::{AiOverages, WorkspaceUid};

pub enum PurchaseAddonCreditsOutcome {
    Completed(Box<WorkspacesMetadataResponse>),
    CheckoutRequired { checkout_url: String },
}

#[cfg_attr(test, automock)]
#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
pub trait WorkspaceClient: 'static + Send + Sync {
    async fn generate_stripe_billing_portal_link(&self, team_uid: ServerId) -> Result<String>;
    async fn remove_user_from_workspace(
        &self,
        user_uid: UserUid,
        workspace_uid: WorkspaceUid,
        entrypoint: CloudObjectEventEntrypoint,
    ) -> Result<WorkspacesMetadataWithPricing>;

    async fn update_usage_based_pricing_settings(
        &self,
        team_uid: ServerId,
        usage_based_pricing_enabled: bool,
        max_monthly_spend_cents: Option<u32>,
    ) -> Result<WorkspacesMetadataResponse>;

    async fn refresh_ai_overages(&self) -> Result<AiOverages>;

    async fn purchase_addon_credits(
        &self,
        team_uid: Option<ServerId>,
        credits: i32,
    ) -> Result<PurchaseAddonCreditsOutcome>;

    async fn update_addon_credits_settings(
        &self,
        team_uid: ServerId,
        auto_reload_enabled: Option<bool>,
        max_monthly_spend_cents: Option<i32>,
        selected_auto_reload_credit_denomination: Option<i32>,
    ) -> Result<WorkspacesMetadataResponse>;
}

const LOCAL_ONLY_ERR: &str = "Local-only mode: cloud workspace/billing API removed";

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl WorkspaceClient for ServerApi {
    async fn generate_stripe_billing_portal_link(&self, _team_uid: ServerId) -> Result<String> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn remove_user_from_workspace(
        &self,
        _user_uid: UserUid,
        _workspace_uid: WorkspaceUid,
        _entrypoint: CloudObjectEventEntrypoint,
    ) -> Result<WorkspacesMetadataWithPricing> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_usage_based_pricing_settings(
        &self,
        _team_uid: ServerId,
        _usage_based_pricing_enabled: bool,
        _max_monthly_spend_cents: Option<u32>,
    ) -> Result<WorkspacesMetadataResponse> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn refresh_ai_overages(&self) -> Result<AiOverages> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn purchase_addon_credits(
        &self,
        _team_uid: Option<ServerId>,
        _credits: i32,
    ) -> Result<PurchaseAddonCreditsOutcome> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_addon_credits_settings(
        &self,
        _team_uid: ServerId,
        _auto_reload_enabled: Option<bool>,
        _max_monthly_spend_cents: Option<i32>,
        _selected_auto_reload_credit_denomination: Option<i32>,
    ) -> Result<WorkspacesMetadataResponse> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }
}
