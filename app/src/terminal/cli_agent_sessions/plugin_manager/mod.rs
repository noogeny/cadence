pub(crate) mod claude;
pub(crate) mod codex;
pub(crate) mod gemini;
pub(crate) mod opencode;

use claude::ClaudeCodePluginManager;
use codex::CodexPluginManager;
use gemini::GeminiPluginManager;
use opencode::OpenCodePluginManager;

use crate::features::FeatureFlag;
use crate::terminal::CLIAgent;

/// Distinguishes whether the plugin instructions modal should show install or update steps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PluginModalKind {
    Install,
    Update,
}

/// A single step in the plugin install/update instructions pane.
pub(crate) struct PluginInstructionStep {
    pub description: &'static str,
    pub command: &'static str,
    /// When true, the code block shows a "Run" button that inserts the command into the terminal.
    /// Defaults-by-convention to `true`; set to `false` for steps that are not runnable
    /// (e.g. config file snippets).
    pub executable: bool,
    /// Optional URL rendered as a clickable "Learn more" link after the description.
    /// When set with an empty `command`, the code block is omitted entirely.
    pub link: Option<&'static str>,
}

/// All content needed to render the plugin instructions pane for a given agent.
pub(crate) struct PluginInstructions {
    pub title: &'static str,
    pub subtitle: &'static str,
    pub steps: &'static [PluginInstructionStep],
    /// Displayed after the steps in the same style as the subtitle, one per paragraph.
    pub post_install_notes: &'static [&'static str],
}

/// Describes the Cadence notification plugin for a specific CLI agent: the minimum compatible
/// version and the manual install/update instructions.
pub(crate) trait CliAgentPluginManager: Send + Sync {
    /// The minimum plugin version required by this Cadence build.
    fn minimum_plugin_version(&self) -> &'static str;

    /// Manual installation instructions for the modal UI.
    fn install_instructions(&self) -> &'static PluginInstructions;

    /// Manual update instructions for the modal UI.
    fn update_instructions(&self) -> &'static PluginInstructions;
}

/// Returns a plugin manager for the given CLI agent, or `None` if the agent
/// doesn't have Cadence notification plugin support.
pub(crate) fn plugin_manager_for(agent: CLIAgent) -> Option<Box<dyn CliAgentPluginManager>> {
    match agent {
        CLIAgent::Claude => Some(Box::new(ClaudeCodePluginManager)),
        CLIAgent::OpenCode
            if FeatureFlag::OpenCodeNotifications.is_enabled()
                && FeatureFlag::HOANotifications.is_enabled() =>
        {
            Some(Box::new(OpenCodePluginManager))
        }
        CLIAgent::Codex
            if FeatureFlag::CodexNotifications.is_enabled()
                && FeatureFlag::HOANotifications.is_enabled() =>
        {
            Some(Box::new(CodexPluginManager))
        }
        CLIAgent::Gemini
            if FeatureFlag::GeminiNotifications.is_enabled()
                && FeatureFlag::HOANotifications.is_enabled() =>
        {
            Some(Box::new(GeminiPluginManager))
        }
        CLIAgent::OpenCode
        | CLIAgent::Codex
        | CLIAgent::Gemini
        | CLIAgent::Grok
        | CLIAgent::Muse
        | CLIAgent::Amp
        | CLIAgent::Droid
        | CLIAgent::Copilot
        | CLIAgent::Pi
        | CLIAgent::OhMyPi
        | CLIAgent::Auggie
        | CLIAgent::CursorCli
        | CLIAgent::Hermes
        | CLIAgent::Kiro
        | CLIAgent::Goose
        | CLIAgent::Vibe
        | CLIAgent::Antigravity
        | CLIAgent::WarpTui
        | CLIAgent::Unknown => None,
    }
}

#[cfg(test)]
#[path = "mod_tests.rs"]
mod tests;
