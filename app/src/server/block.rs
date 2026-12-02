use serde::{Deserialize, Serialize};
use warp_graphql::mutations::share_block::DisplaySetting as GqlDisplaySetting;

// These are pixel heights of various parts of an embedded block.

/// This enum is a replica of the `share_block::DisplaySetting` struct auto-generated from the GraphQL Schema.
/// We cannot derive traits on the auto-generated structs because any rust attributes
/// will be rewritten.
#[derive(Serialize, Deserialize, Debug, Clone, PartialEq)]
pub enum DisplaySetting {
    Command,
    Output,
    CommandAndOutput,
    Other(String),
}

impl From<DisplaySetting> for GqlDisplaySetting {
    fn from(value: DisplaySetting) -> Self {
        match value {
            DisplaySetting::Command => GqlDisplaySetting::Command,
            DisplaySetting::Output => GqlDisplaySetting::Output,
            DisplaySetting::CommandAndOutput => GqlDisplaySetting::CommandAndOutput,
            DisplaySetting::Other(s) => GqlDisplaySetting::Other(s),
        }
    }
}
