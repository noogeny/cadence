use std::sync::Arc;

use warpui::{Entity, ModelContext, SingletonEntity};

use super::clear_event_queue;
use crate::server::server_api::ServerApi;

/// Local-only no-op telemetry collector (drains buffered events without disk or network I/O).
pub struct TelemetryCollector {
    _server_api: Arc<ServerApi>,
}

impl TelemetryCollector {
    pub fn new(server_api: Arc<ServerApi>) -> Self {
        Self {
            _server_api: server_api,
        }
    }

    pub fn initialize_telemetry_collection(&self, _ctx: &mut ModelContext<TelemetryCollector>) {
        clear_event_queue();
    }

    pub fn write_telemetry_events_to_disk(&self, _ctx: &mut ModelContext<TelemetryCollector>) {
        clear_event_queue();
    }

    pub fn flush_telemetry_events_for_shutdown(&self, _ctx: &mut ModelContext<TelemetryCollector>) {
        clear_event_queue();
    }
}

impl Entity for TelemetryCollector {
    type Event = ();
}

impl SingletonEntity for TelemetryCollector {}
