use std::collections::HashMap;
use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use warp_core::features::FeatureFlag;

use super::{Availability, SlashCommandKind, SlashCommandSurfaces};
use crate::search::slash_command_menu::StaticCommand;
use crate::search::slash_command_menu::static_commands::Argument;
use crate::ui_components::color_dot;

pub const RESET_STATUSLINE: StaticCommand = StaticCommand {
    name: "/reset-statusline",
    description: "Reset the statusline to its default items and ordering",
    kind: SlashCommandKind::ResetStatusline,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};
pub const STATUSLINE: StaticCommand = StaticCommand {
    name: "/statusline",
    description: "Configure the statusline",
    kind: SlashCommandKind::Statusline,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub const VIEW_LOGS: StaticCommand = StaticCommand {
    name: "/view-logs",
    description: "Bundle your logs into a zip archive",
    kind: SlashCommandKind::ViewLogs,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub const MANAGE_BILLING: StaticCommand = StaticCommand {
    name: "/manage-billing",
    description: "Open the team billing page in your browser",
    kind: SlashCommandKind::ManageBilling,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};
pub const UPGRADE: StaticCommand = StaticCommand {
    name: "/upgrade",
    description: "Open the Cadence upgrade page in your browser",
    kind: SlashCommandKind::Upgrade,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};
pub const THEME: StaticCommand = StaticCommand {
    name: "/theme",
    description: "Set color theme",
    kind: SlashCommandKind::Theme,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: Some(Argument {
        hint_text: Some("<auto|light|dark>"),
        is_optional: false,
        should_execute_on_selection: false,
    }),
};

pub const EXIT: StaticCommand = StaticCommand {
    name: "/exit",
    description: "Exit Cadence",
    kind: SlashCommandKind::Exit,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub const STATUS: StaticCommand = StaticCommand {
    name: "/status",
    description: "Show session and account status",
    kind: SlashCommandKind::Status,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub const LOGOUT: StaticCommand = StaticCommand {
    name: "/logout",
    description: "Log out of Cadence",
    kind: SlashCommandKind::Logout,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub static EDIT_SKILL: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/open-skill",
    description: "Open a skill's markdown file in Cadence's built-in editor",
    kind: SlashCommandKind::EditSkill,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/file-code-02.svg",
    },
    availability: Availability::ALWAYS,
    argument: None,
});

pub static INVOKE_SKILL: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/skills",
    description: "Invoke a skill",
    kind: SlashCommandKind::InvokeSkill,
    supported_surfaces: SlashCommandSurfaces::GuiAndTui {
        icon_path: "bundled/svg/stars-01.svg",
    },
    availability: Availability::ALWAYS,
    argument: None,
});

pub static EDIT: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/open-file",
    description: "Open a file in Cadence's code editor",
    kind: SlashCommandKind::Edit,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/file-code-02.svg",
    },
    availability: Availability::LOCAL,
    argument: Some(
        Argument::optional().with_hint_text("<path/to/file[:line[:col]]> or \"@\" to search"),
    ),
});

pub static RENAME_TAB: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/rename-tab",
    description: "Rename the current tab",
    kind: SlashCommandKind::RenameTab,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/pencil-line.svg",
    },
    availability: Availability::ALWAYS,
    argument: Some(Argument::required().with_hint_text("<tab name>")),
});

static SET_TAB_COLOR_HINT: LazyLock<String> = LazyLock::new(|| {
    let mut hint = String::from("<");
    for color in color_dot::TAB_COLOR_OPTIONS {
        hint.push_str(&color.to_string().to_ascii_lowercase());
        hint.push('|');
    }
    hint.push_str("none>");
    hint
});

pub static SET_TAB_COLOR: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/set-tab-color",
    description: "Set the color of the current tab",
    kind: SlashCommandKind::SetTabColor,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/ellipse.svg",
    },
    availability: Availability::ALWAYS,
    argument: Some(Argument::required().with_hint_text(SET_TAB_COLOR_HINT.as_str())),
});

pub const OPEN_CODE_REVIEW: StaticCommand = StaticCommand {
    name: "/open-code-review",
    description: "Open code review",
    kind: SlashCommandKind::OpenCodeReview,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/diff.svg",
    },
    availability: Availability::REPOSITORY,
    argument: None,
};

pub const OPEN_SETTINGS_FILE: StaticCommand = StaticCommand {
    name: "/open-settings-file",
    description: "Open settings file (TOML)",
    kind: SlashCommandKind::OpenSettingsFile,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/file-code-02.svg",
    },
    availability: Availability::LOCAL,
    argument: None,
};

pub const CHANGELOG: StaticCommand = StaticCommand {
    name: "/changelog",
    description: "Open the latest changelog",
    kind: SlashCommandKind::Changelog,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/book-open.svg",
    },
    availability: Availability::ALWAYS,
    argument: None,
};

// Accepts an optional argument so that buffers like `/feedback some text` still parse to
// this command (the trailing text is ignored on execution). Without this, typing any
// argument after `/feedback` would fall through and be treated as plain input.
pub static FEEDBACK: LazyLock<StaticCommand> = LazyLock::new(|| StaticCommand {
    name: "/feedback",
    description: "Send feedback",
    kind: SlashCommandKind::Feedback,
    supported_surfaces: SlashCommandSurfaces::GuiOnly {
        icon_path: "bundled/svg/feedback.svg",
    },
    availability: Availability::ALWAYS,
    argument: Some(Argument::optional().with_execute_on_selection()),
});

/// TUI-only: the GUI switches teams from the title-bar pill, which opens a new window for the
/// chosen team rather than re-scoping the current one. The TUI has a single window, so it
/// switches in place instead.
pub const TEAM: StaticCommand = StaticCommand {
    name: "/team",
    description: "Switch the active team",
    kind: SlashCommandKind::Team,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub const VIM_MODE: StaticCommand = StaticCommand {
    name: "/vim-mode",
    description: "Toggle Vim mode",
    kind: SlashCommandKind::VimMode,
    supported_surfaces: SlashCommandSurfaces::TuiOnly,
    availability: Availability::ALWAYS,
    argument: None,
};

pub static COMMAND_REGISTRY: LazyLock<Registry> = LazyLock::new(Registry::new);

/// A unique identifier for a static slash command.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
pub struct SlashCommandId(Uuid);

impl SlashCommandId {
    pub fn new() -> Self {
        Self(Uuid::new_v4())
    }
}

impl Default for SlashCommandId {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Registry {
    commands: HashMap<SlashCommandId, StaticCommand>,
}

impl Default for Registry {
    fn default() -> Self {
        Self::new()
    }
}

impl Registry {
    pub fn new() -> Self {
        let mut commands = HashMap::new();
        for command in all_commands_for_all_surfaces() {
            commands.insert(SlashCommandId::new(), command);
        }
        Self { commands }
    }

    pub fn all_commands_by_id(&self) -> impl Iterator<Item = (SlashCommandId, &StaticCommand)> {
        self.commands.iter().map(|(id, cmd)| (*id, cmd))
    }

    pub fn all_commands(&self) -> impl Iterator<Item = &StaticCommand> {
        self.commands.values()
    }

    pub fn get_command(&self, id: &SlashCommandId) -> Option<&StaticCommand> {
        self.commands.get(id)
    }

    pub fn get_command_with_name(&self, name: &str) -> Option<&StaticCommand> {
        self.commands.values().find(|command| command.name == name)
    }

    #[cfg(test)]
    pub fn get_command_id_with_name(&self, name: &str) -> Option<&SlashCommandId> {
        self.commands
            .iter()
            .find(|(_, command)| command.name == name)
            .map(|(id, _)| id)
    }
}

#[cfg(test)]
fn all_commands(settings_mode: settings::SettingsMode) -> Vec<StaticCommand> {
    all_commands_for_all_surfaces()
        .into_iter()
        .filter(|command| command.supports_surface(settings_mode))
        .collect()
}

fn all_commands_for_all_surfaces() -> Vec<StaticCommand> {
    let mut commands = vec![
        EXIT,
        FEEDBACK.clone(),
        UPGRADE,
        MANAGE_BILLING,
        LOGOUT,
        RENAME_TAB.clone(),
        SET_TAB_COLOR.clone(),
        STATUSLINE,
        RESET_STATUSLINE,
        THEME,
        VIM_MODE,
        TEAM,
        STATUS,
        VIEW_LOGS,
        OPEN_CODE_REVIEW,
    ];

    if FeatureFlag::Changelog.is_enabled() {
        commands.push(CHANGELOG);
    }

    if !cfg!(target_family = "wasm") {
        commands.push(EDIT.clone());
    }

    if FeatureFlag::ListSkills.is_enabled() && !cfg!(target_family = "wasm") {
        commands.push(EDIT_SKILL.clone());
        commands.push(INVOKE_SKILL.clone());
    }

    if FeatureFlag::SettingsFile.is_enabled() && cfg!(feature = "local_fs") {
        commands.push(OPEN_SETTINGS_FILE);
    }

    commands
}
