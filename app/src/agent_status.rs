use warp_core::ui::appearance::Appearance;
use warp_core::ui::color::coloru_with_opacity;
use warp_core::ui::theme::{Fill, WarpTheme};
use warpui::Element;
use warpui::color::ColorU;
use warpui::elements::{ConstrainedBox, Container, CornerRadius, Radius};

use crate::ui_components::icons::Icon;

/// Padding around the status icon.
pub const STATUS_ELEMENT_PADDING: f32 = 2.;

/// Run state of an agent session, as shown in tabs, the sidebar and notifications.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ConversationStatus {
    InProgress,
    /// The last turn finished with success.
    Success,
    /// The last turn completed with an error.
    Error,
    /// The agent is blocked waiting on the user.
    Blocked {
        blocked_action: String,
    },
}

impl std::fmt::Display for ConversationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConversationStatus::InProgress => write!(f, "In progress"),
            ConversationStatus::Success => write!(f, "Done"),
            ConversationStatus::Error => write!(f, "Error"),
            ConversationStatus::Blocked { .. } => write!(f, "Blocked"),
        }
    }
}

impl ConversationStatus {
    pub fn render_icon(&self, appearance: &Appearance) -> warpui::elements::Icon {
        let (icon, color) = self.status_icon_and_color(appearance.theme());
        warpui::elements::Icon::new(icon.into(), color)
    }

    pub fn status_icon_and_color(&self, theme: &WarpTheme) -> (Icon, ColorU) {
        match self {
            ConversationStatus::InProgress => (Icon::ClockLoader, theme.ansi_fg_magenta()),
            ConversationStatus::Success => (Icon::Check, theme.ansi_fg_green()),
            ConversationStatus::Error => (Icon::Triangle, theme.ansi_fg_red()),
            ConversationStatus::Blocked { .. } => (Icon::StopFilled, theme.ansi_fg_yellow()),
        }
    }
}

/// Renders the status pill used by agent tabs and rows.
pub fn render_status_element(
    status: &ConversationStatus,
    icon_size: f32,
    appearance: &Appearance,
) -> Box<dyn Element> {
    let (icon, color) = status.status_icon_and_color(appearance.theme());
    Container::new(
        ConstrainedBox::new(icon.to_warpui_icon(Fill::from(color)).finish())
            .with_width(icon_size)
            .with_height(icon_size)
            .finish(),
    )
    .with_uniform_padding(STATUS_ELEMENT_PADDING)
    .with_background(coloru_with_opacity(color, 10))
    .with_corner_radius(CornerRadius::with_all(Radius::Pixels(4.)))
    .finish()
}
