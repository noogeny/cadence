// On Windows, avoid displaying a console window in release builds.
#![cfg_attr(feature = "release_bundle", windows_subsystem = "windows")]

use anyhow::Result;
use warp_core::AppId;
use warp_core::channel::{Channel, ChannelConfig, ChannelState};
use warp_core::features::FeatureFlag;

const LOCAL_COCKPIT_FEATURES: &[FeatureFlag] = &[
    FeatureFlag::HOANotifications,
    FeatureFlag::AgentManagementView,
    FeatureFlag::AgentManagementDetailsView,
    FeatureFlag::InteractiveConversationManagementView,
    FeatureFlag::LocalClaudeCodexChildHarnesses,
];

fn main() -> Result<()> {
    let mut state = ChannelState::new(
        Channel::Oss,
        ChannelConfig {
            app_id: AppId::new("dev", "local", "Cadence"),
            logfile_name: "cadence.log".into(),
            mcp_static_config: None,
        },
    )
    .with_additional_features(LOCAL_COCKPIT_FEATURES);

    if cfg!(debug_assertions) {
        state = state.with_additional_features(warp_core::features::DEBUG_FLAGS);
    }
    ChannelState::set(state);

    cadence::run()
}

#[cfg(all(not(feature = "extern_plist"), target_os = "macos"))]
embed_plist::embed_info_plist_bytes!(include_bytes!(concat!(
    env!("OUT_DIR"),
    "/Cadence-Info.plist"
)));
