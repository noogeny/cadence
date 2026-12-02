use warpui::{Entity, ModelContext, SingletonEntity};

use super::clear_event_queue;

/// Local-only no-op telemetry collector (drains buffered events without disk or network I/O).
pub struct TelemetryCollector;

impl TelemetryCollector {
    pub fn initialize_telemetry_collection(&self, _ctx: &mut ModelContext<TelemetryCollector>) {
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
