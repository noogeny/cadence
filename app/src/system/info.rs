#[cfg(windows)]
use std::ffi::OsStr;

use byte_unit::Byte;
#[cfg(windows)]
use sysinfo::ProcessesToUpdate;
use warpui::{Entity, ModelContext, SingletonEntity};

use crate::system::memory_footprint;

/// The threshold at which we emit a memory usage warning, in bytes.
const MEMORY_USAGE_WARNING_THRESHOLD_BYTES: u64 = Byte::GIGABYTE.as_u64() * 10;

/// The interval between excessive-memory checks.
const REFRESH_INTERVAL: std::time::Duration = std::time::Duration::from_secs(5);

pub struct SystemInfo {
    #[cfg(windows)]
    system: sysinfo::System,
    /// Whether excessive memory usage has already been reported.
    has_emitted_memory_warning_event: bool,
    /// Set to the memory footprint that crossed `MEMORY_USAGE_WARNING_THRESHOLD_BYTES` on the
    /// previous poll tick, while we wait for the next tick to confirm the spike is sustained rather
    /// than a transient blip.  `None` when there is no pending confirmation.
    pending_excessive_memory_footprint_bytes: Option<u64>,
}

impl SystemInfo {
    pub fn new(ctx: &mut ModelContext<Self>) -> Self {
        let me = Self {
            #[cfg(windows)]
            system: sysinfo::System::new(),
            has_emitted_memory_warning_event: false,
            pending_excessive_memory_footprint_bytes: None,
        };
        Self::schedule_refresh(ctx);
        me
    }

    fn schedule_refresh(ctx: &mut ModelContext<Self>) {
        ctx.spawn(
            async {
                warpui::r#async::Timer::after(REFRESH_INTERVAL).await;
            },
            |me, _, ctx| {
                me.refresh(
                    #[cfg(feature = "heap_usage_tracking")]
                    ctx,
                );
                Self::schedule_refresh(ctx);
            },
        );
    }

    fn refresh(&mut self, #[cfg(feature = "heap_usage_tracking")] ctx: &mut ModelContext<Self>) {
        let footprint = memory_footprint::memory_footprint_bytes().into();
        self.check_for_excessive_memory_usage(
            footprint,
            #[cfg(feature = "heap_usage_tracking")]
            ctx,
        );
    }

    /// Reports sustained excessive memory usage and dumps a heap profile when tracking is enabled.
    ///
    /// The threshold check uses the process footprint (which includes swapped
    /// and compressed pages) so we actually detect high memory situations.
    ///
    /// A crossing of the threshold is only reported once it's confirmed still excessive on the next
    /// poll tick, rather than on the tick that first observed it, so a short-lived spike that's
    /// freed moments later is skipped instead of producing a worthless heap profile. A skip does
    /// not consume `has_emitted_memory_warning_event`, so an early transient spike doesn't silence
    /// the process for the rest of its lifetime.
    fn check_for_excessive_memory_usage(
        &mut self,
        memory_footprint: Byte,
        #[cfg(feature = "heap_usage_tracking")] ctx: &mut ModelContext<Self>,
    ) {
        if self.has_emitted_memory_warning_event {
            return;
        }

        // Use footprint (not RSS) for the threshold so we catch memory
        // that has been swapped out or compressed by the OS.
        let footprint_bytes = memory_footprint.as_u64();
        let is_excessive = footprint_bytes >= MEMORY_USAGE_WARNING_THRESHOLD_BYTES;

        let Some(triggering_footprint_bytes) = self.pending_excessive_memory_footprint_bytes else {
            self.pending_excessive_memory_footprint_bytes = is_excessive.then_some(footprint_bytes);
            return;
        };
        self.pending_excessive_memory_footprint_bytes = None;

        if !is_excessive {
            log::info!(
                "Memory footprint returned to {footprint_bytes} bytes, back under the \
                 excessive-usage threshold, before confirming a spike that had crossed it at \
                 {triggering_footprint_bytes} bytes; skipping the excessive-memory-usage report \
                 for what looks like a transient spike."
            );
            return;
        }

        // If we're tracking heap usage and detect excessive memory usage,
        // dump the current heap profiling data along with a detailed memory breakdown.
        #[cfg(feature = "heap_usage_tracking")]
        ctx.spawn(
            crate::profiling::dump_jemalloc_heap_profile(memory_footprint::memory_breakdown()),
            |_, _, _| {},
        );

        log::warn!(
            "Sustained memory footprint of {footprint_bytes} bytes exceeds the usage threshold"
        );
        self.has_emitted_memory_warning_event = true;
    }

    /// Returns the [`sysinfo::ProcessRefreshKind`] that should be used when enumerating the entire
    /// process table.
    ///
    /// This samples neither CPU nor memory: on Windows each per-process CPU sample issues an
    /// `NtQueryInformationProcess(ProcessCycleTime)` call, which forces a
    /// `KeFlushProcessWriteBuffers` inter-processor interrupt across every logical core. Across the
    /// whole process table that can pin all cores at `DISPATCH_LEVEL` long enough to trip the DPC
    /// watchdog and bugcheck high-core-count machines.
    #[cfg(windows)]
    fn all_processes_refresh_kind() -> sysinfo::ProcessRefreshKind {
        sysinfo::ProcessRefreshKind::nothing()
    }

    #[cfg(windows)]
    pub fn refresh_all_processes(&mut self) {
        self.system.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true, /* remove_dead_processes */
            Self::all_processes_refresh_kind(),
        );
    }

    #[cfg(windows)]
    pub fn processes_by_name<'a>(
        &'a self,
        name: &'a str,
    ) -> impl Iterator<Item = &'a sysinfo::Process> {
        self.system.processes_by_name(OsStr::new(name))
    }
}

impl Entity for SystemInfo {
    type Event = ();
}

impl SingletonEntity for SystemInfo {}
