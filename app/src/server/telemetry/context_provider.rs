use warp_core::telemetry::{TelemetryContextModel, TelemetryContextProvider};
use warpui::{AppContext, ModelContext, SingletonEntity};

use crate::anonymous_id::AnonymousId;

pub struct AppTelemetryContextProvider {}

impl AppTelemetryContextProvider {
    pub fn new_context_provider(
        _ctx: &mut ModelContext<TelemetryContextModel>,
    ) -> TelemetryContextModel {
        Box::new(Self {})
    }
}

impl TelemetryContextProvider for AppTelemetryContextProvider {
    fn user_id(&self, _ctx: &AppContext) -> Option<String> {
        None
    }

    fn anonymous_id(&self, ctx: &AppContext) -> String {
        AnonymousId::as_ref(ctx).get()
    }
}
