use async_channel::Sender;
use itertools::Itertools as _;
pub use warp_terminal::shell::{shell_escape_single_quotes, shell_quote_arg};
use warp_util::path::ShellFamily;

use crate::terminal::model::session::command_executor::{
    InBandCommand, InBandCommandCancelledEvent,
};
use crate::terminal::shell::ShellType;

/// Set of events sent by command executors.
pub enum ExecutorCommandEvent {
    /// The command should be executed.
    ExecuteCommand {
        command: InBandCommand,
        /// A Sender that can be used to signal that the command has been cancelled.
        /// Lets us unblock the command in the executor.
        cancel_tx: Sender<InBandCommandCancelledEvent>,
    },
    /// The command identified by `id` should be cancelled.
    CancelCommand { id: String },
}

/// Serializes `pairs` as variable assignments that `shell_type` will apply to the command that
/// follows them.
pub fn serialize_env_vars_for_shell<'a>(
    pairs: impl IntoIterator<Item = (&'a str, &'a str)>,
    shell_type: ShellType,
) -> String {
    let shell_family = ShellFamily::from(shell_type);
    let quote = |value: &str| match shell_family {
        ShellFamily::Posix => shell_family.escape(value).into_owned(),
        ShellFamily::PowerShell => format!("'{}'", value.replace('\'', "''")),
    };
    pairs
        .into_iter()
        .map(|(name, value)| {
            let name = shell_family.escape(name);
            let value = quote(value);
            match shell_type {
                // Fish doesn't support the `NAME=value command` env syntax.
                ShellType::Fish => format!("set -x {name} {value};"),
                ShellType::Bash | ShellType::Zsh => format!("{name}={value}"),
                ShellType::PowerShell => format!("$env:{name} = {value};"),
            }
        })
        .join(" ")
}
