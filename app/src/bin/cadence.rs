// On Windows, avoid displaying a console window in release builds.
#![cfg_attr(feature = "release_bundle", windows_subsystem = "windows")]

use anyhow::Result;
use warp_core::AppId;
use warp_core::channel::{Channel, ChannelConfig, ChannelState, OzConfig, WarpServerConfig};
use warp_core::features::FeatureFlag;

const LOCAL_COCKPIT_FEATURES: &[FeatureFlag] = &[
    FeatureFlag::SkipFirebaseAnonymousUser,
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
            server_config: WarpServerConfig::local_only(),
            oz_config: OzConfig::local_only(),
            telemetry_config: None,
            crash_reporting_config: None,
            autoupdate_config: None,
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
embed_plist::embed_info_plist_bytes!(
    r#"
    <?xml version="1.0" encoding="UTF-8"?>
    <!DOCTYPE plist PUBLIC "-//Apple Computer//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
    <plist version="1.0">
    <dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>English</string>
    <key>CFBundleDisplayName</key>
    <string>Cadence</string>
    <key>CFBundleExecutable</key>
    <string>cadence</string>
    <key>CFBundleIdentifier</key>
    <string>dev.local.Cadence</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Cadence</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>0.1.0</string>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.developer-tools</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>UIDesignRequiresCompatibility</key>
    <true/>
    <key>CFBundleURLTypes</key>
    <array><dict><key>CFBundleURLName</key><string>Cadence</string><key>CFBundleURLSchemes</key><array><string>cadence</string></array></dict></array>
    </dict>
    </plist>
"#
    .as_bytes()
);
