mod collector;
pub mod context_provider;
mod events;
mod macros;
pub mod secret_redaction;

use std::path::Path;

use anyhow::Result;
pub use collector::*;
pub use events::*;

use crate::auth::UserUid;
use crate::settings::PrivacySettingsSnapshot;

/// Removes all telemetry events from the app telemetry event queue.
pub fn clear_event_queue() {
    let _ = warpui::telemetry::flush_events();
}

/// Local-only no-op telemetry client (zero network I/O, zero RudderStack transport).
#[derive(Default)]
pub struct TelemetryApi;

impl TelemetryApi {
    pub fn new() -> Self {
        Self
    }

    pub async fn flush_events(&self, _settings_snapshot: PrivacySettingsSnapshot) -> Result<usize> {
        let _ = warpui::telemetry::flush_events();
        Ok(0)
    }

    pub async fn flush_persisted_events_to_rudder(
        &self,
        _path: &Path,
        _settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        Ok(())
    }

    pub fn flush_and_persist_events(
        &self,
        _max_event_count: usize,
        _settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        let _ = warpui::telemetry::flush_events();
        Ok(())
    }

    pub async fn send_telemetry_event(
        &self,
        _user_id: Option<UserUid>,
        _anonymous_id: String,
        _event: impl warp_core::telemetry::TelemetryEvent,
        _settings_snapshot: PrivacySettingsSnapshot,
    ) -> Result<()> {
        Ok(())
    }
}
