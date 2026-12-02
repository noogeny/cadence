use settings::macros::define_settings_group;
use settings::{RespectUserSyncSetting, SupportedPlatforms, SyncToCloud};
use strum_macros::EnumIter;
use warp_core::features::FeatureFlag;
use warpui::{AppContext, SingletonEntity};

use crate::tab_configs::TabConfig;
use crate::user_config::WarpConfig;

/// The default mode for new terminal sessions.
#[derive(
    Default,
    Debug,
    serde::Serialize,
    serde::Deserialize,
    PartialEq,
    Copy,
    Clone,
    EnumIter,
    schemars::JsonSchema,
    settings_value::SettingsValue,
)]
#[schemars(
    description = "Default mode for new sessions.",
    rename_all = "snake_case"
)]
pub enum DefaultSessionMode {
    #[default]
    Terminal,
    /// Opens the user-defined tab config named by `default_tab_config_path`.
    TabConfig,
    /// Opens a local Docker sandbox; falls back to `Terminal` when `LocalDockerSandbox` is off.
    DockerSandbox,
}

settings::macros::implement_setting_for_enum!(
    DefaultSessionMode,
    NewSessionSettings,
    SupportedPlatforms::ALL,
    SyncToCloud::Globally(RespectUserSyncSetting::Yes),
    surface: settings::SettingSurfaces::GUI,
    private: false,
    toml_path: "general.default_session_mode",
    description: "The default mode for new terminal sessions.",
);

impl DefaultSessionMode {
    pub fn display_name(&self) -> &'static str {
        match self {
            DefaultSessionMode::Terminal => "Terminal",
            DefaultSessionMode::TabConfig => "Tab Config",
            DefaultSessionMode::DockerSandbox => "Local Docker Sandbox",
        }
    }
}

define_settings_group!(NewSessionSettings, settings: [
    // Use `default_session_mode()` for the effective value.
    default_session_mode_internal: DefaultSessionMode,
    // Machine-local because tab config paths vary per machine.
    default_tab_config_path: DefaultTabConfigPath {
        type: String,
        default: String::new(),
        supported_platforms: SupportedPlatforms::ALL,
        sync_to_cloud: SyncToCloud::Never,
        surface: settings::SettingSurfaces::GUI,
        private: false,
        toml_path: "general.default_tab_config_path",
    },
]);

impl NewSessionSettings {
    pub fn default_session_mode(&self) -> DefaultSessionMode {
        match self.default_session_mode_internal {
            DefaultSessionMode::DockerSandbox if !FeatureFlag::LocalDockerSandbox.is_enabled() => {
                DefaultSessionMode::Terminal
            }
            mode @ (DefaultSessionMode::Terminal
            | DefaultSessionMode::TabConfig
            | DefaultSessionMode::DockerSandbox) => mode,
        }
    }

    /// The stored default tab config path; only meaningful when the mode is `TabConfig`.
    pub fn default_tab_config_path(&self) -> &str {
        &self.default_tab_config_path
    }

    /// The loaded `TabConfig` matching `default_tab_config_path`, if any.
    pub fn resolved_default_tab_config(&self, app: &AppContext) -> Option<TabConfig> {
        let path_str = self.default_tab_config_path.as_str();
        if path_str.is_empty() {
            return None;
        }
        let path = std::path::Path::new(path_str);
        WarpConfig::as_ref(app)
            .tab_configs()
            .iter()
            .find(|config| config.source_path.as_deref() == Some(path))
            .cloned()
    }
}
