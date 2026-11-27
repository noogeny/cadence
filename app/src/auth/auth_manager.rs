//! Local-only no-op `AuthManager`.
//!
//! Cadence operates 100% locally with zero login, zero Firebase/OAuth flows, and zero cloud accounts.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use warp_server_client::auth::{AuthClient, MintCustomTokenError, UserAuthenticationError};
use warpui::{Entity, ModelContext, SingletonEntity};

use super::{AuthRedirectPayload, AuthViewVariant};
use crate::server::server_api::ServerApi;
use crate::server::telemetry::AnonymousUserSignupEntrypoint;

#[derive(Debug)]
#[allow(dead_code)]
pub enum AuthManagerEvent {
    AuthComplete,
    AuthFailed(UserAuthenticationError),
    CreateAnonymousUserFailed,
    SkippedLogin,
    NeedsReauth,
    AttemptedLoginGatedFeature {
        auth_view_variant: AuthViewVariant,
    },
    LoginOverrideDetected(AuthRedirectPayload),
    MintCustomTokenFailed(MintCustomTokenError),
    ReceivedDeviceAuthorizationCode {
        #[cfg_attr(target_family = "wasm", allow(unused))]
        verification_url: String,
        #[cfg_attr(target_family = "wasm", allow(unused))]
        verification_url_complete: Option<String>,
        #[cfg_attr(target_family = "wasm", allow(unused))]
        user_code: String,
    },
}

pub type LoginGatedFeature = &'static str;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PersistedCurrentUserInformation {
    pub email: String,
}

pub struct AuthManager;

impl Entity for AuthManager {
    type Event = AuthManagerEvent;
}

impl SingletonEntity for AuthManager {}

impl AuthManager {
    pub fn new(
        _server_api: Arc<ServerApi>,
        _auth_client: Arc<dyn AuthClient>,
        _ctx: &mut ModelContext<Self>,
    ) -> Self {
        Self
    }

    #[cfg(any(test, feature = "test-util"))]
    pub fn new_for_test(_ctx: &mut ModelContext<Self>) -> Self {
        Self
    }

    pub fn initialize_user_from_auth_payload(
        &mut self,
        _payload: AuthRedirectPayload,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    pub fn resume_interrupted_auth_payload(
        &mut self,
        _payload: AuthRedirectPayload,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    pub fn initialize_user_from_session_cookie(&self, _ctx: &mut ModelContext<Self>) {}

    pub fn refresh_user(&self, _ctx: &mut ModelContext<Self>) {}

    pub fn authenticate_api_key(&self, _api_key: String, _ctx: &mut ModelContext<Self>) {}

    pub fn authorize_device(&self, _ctx: &mut ModelContext<Self>) {}

    pub fn set_needs_reauth(&self, _needs_reauth: bool, _ctx: &mut ModelContext<Self>) {}

    pub fn create_anonymous_user(
        &mut self,
        _referral_code: Option<String>,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    pub fn attempt_login_gated_feature(
        &self,
        _feature: LoginGatedFeature,
        _auth_view_variant: AuthViewVariant,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    pub fn anonymous_user_hit_drive_object_limit(&self, _ctx: &mut ModelContext<Self>) {}

    pub fn initiate_anonymous_user_linking(
        &self,
        _entrypoint: AnonymousUserSignupEntrypoint,
        _ctx: &mut ModelContext<Self>,
    ) {
    }

    pub fn open_url_maybe_with_anonymous_token(
        &self,
        _ctx: &mut ModelContext<Self>,
        _url_fn: Box<dyn FnOnce(Option<&str>) -> String>,
    ) {
    }

    pub fn copy_anonymous_user_linking_url_to_clipboard(&self, _ctx: &mut ModelContext<Self>) {}

    pub fn sign_up_url(&mut self) -> String {
        String::new()
    }

    pub fn sign_in_url(&mut self) -> String {
        String::new()
    }

    pub fn upgrade_url(&mut self) -> String {
        String::new()
    }

    pub fn login_options_url(&mut self, _custom_token: &str) -> String {
        String::new()
    }

    pub fn link_sso_url(&mut self, _email: &str) -> String {
        String::new()
    }

    pub fn set_user_onboarded(&self, _ctx: &mut ModelContext<Self>) {}
}
