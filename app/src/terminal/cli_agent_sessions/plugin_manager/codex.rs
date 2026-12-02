use std::sync::LazyLock;

use super::{CliAgentPluginManager, PluginInstructionStep, PluginInstructions};
use crate::features::FeatureFlag;

// Keep in sync with the plugin version in warpdotdev/codex-warp.
const MINIMUM_PLUGIN_VERSION: &str = "0.4.3";
// Keep in sync with the orchestration plugin version in warpdotdev/codex-warp.

pub(super) struct CodexPluginManager;

impl CliAgentPluginManager for CodexPluginManager {
    fn minimum_plugin_version(&self) -> &'static str {
        if FeatureFlag::CodexPlugin.is_enabled() {
            MINIMUM_PLUGIN_VERSION
        } else {
            "0.0.0"
        }
    }

    fn install_instructions(&self) -> &'static PluginInstructions {
        if FeatureFlag::CodexPlugin.is_enabled() {
            &PLUGIN_INSTALL_INSTRUCTIONS
        } else {
            &NATIVE_INSTALL_INSTRUCTIONS
        }
    }

    fn update_instructions(&self) -> &'static PluginInstructions {
        if FeatureFlag::CodexPlugin.is_enabled() {
            &PLUGIN_UPDATE_INSTRUCTIONS
        } else {
            &EMPTY_INSTRUCTIONS
        }
    }
}

static PLUGIN_INSTALL_INSTRUCTIONS: LazyLock<PluginInstructions> =
    LazyLock::new(|| PluginInstructions {
        title: "Install Cadence Plugin for Codex",
        subtitle: "Run the following commands, then restart Codex.",
        steps: &[
            PluginInstructionStep {
                description: "Add the Cadence plugin marketplace repository",
                command: "codex plugin marketplace add warpdotdev/codex-warp",
                executable: true,
                link: None,
            },
            PluginInstructionStep {
                description: "Install the Cadence plugin",
                command: "codex plugin add warp@codex-warp",
                executable: true,
                link: None,
            },
        ],
        post_install_notes: &["Restart Codex to activate the plugin."],
    });

static NATIVE_INSTALL_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
        title: "Enable Cadence Notifications for Codex",
        subtitle: "Update Codex to the latest version, then enable in-focus notifications so Cadence can display them while you work.",
        steps: &[
            PluginInstructionStep {
                description: "Update Codex to the latest version.",
                command: "",
                executable: false,
                link: Some("https://developers.openai.com/codex/cli#upgrade"),
            },
            PluginInstructionStep {
                description: "Set the notification condition to \"always\" in your Codex config. Open or create ~/.codex/config.toml and add:",
                command: "[tui]\nnotification_condition = \"always\"",
                executable: false,
                link: None,
            },
        ],
        post_install_notes: &["Restart Codex to apply the changes."],
    }
});

static EMPTY_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| PluginInstructions {
    title: "",
    subtitle: "",
    steps: &[],
    post_install_notes: &[],
});

static PLUGIN_UPDATE_INSTRUCTIONS: LazyLock<PluginInstructions> = LazyLock::new(|| {
    PluginInstructions {
        title: "Update Cadence Plugin for Codex",
        subtitle: "Run the following commands, then restart Codex.",
        steps: &[
            PluginInstructionStep {
                description: "Upgrade the marketplace",
                command: "codex plugin marketplace upgrade codex-warp",
                executable: true,
                link: None,
            },
            PluginInstructionStep {
                description: "Reinstall the Cadence plugin",
                command: "codex plugin add warp@codex-warp",
                executable: true,
                link: None,
            },
        ],
        post_install_notes: &[
            "Restart Codex to activate the update.",
            "If this fails because codex-warp is not configured as a Git marketplace, remove and re-add the marketplace.",
        ],
    }
});
