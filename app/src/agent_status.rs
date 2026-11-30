use warp_core::ui::appearance::Appearance;
use warp_core::ui::color::coloru_with_opacity;
use warp_core::ui::theme::color::internal_colors;
use warp_core::ui::theme::{AnsiColorIdentifier, Fill, WarpTheme};
use warpui::Element;
use warpui::color::ColorU;
use warpui::elements::{ConstrainedBox, Container, CornerRadius, Radius};

use crate::ui_components::blended_colors;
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
    /// The last turn was cancelled by the user.
    Cancelled,
    /// The agent is blocked waiting on the user.
    Blocked { blocked_action: String },
}

impl std::fmt::Display for ConversationStatus {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ConversationStatus::InProgress => write!(f, "In progress"),
            ConversationStatus::Success => write!(f, "Done"),
            ConversationStatus::Error => write!(f, "Error"),
            ConversationStatus::Cancelled => write!(f, "Cancelled"),
            ConversationStatus::Blocked { .. } => write!(f, "Blocked"),
        }
    }
}

impl ConversationStatus {
    pub fn render_icon(&self, appearance: &Appearance) -> warpui::elements::Icon {
        let normal = &appearance.theme().terminal_colors().normal;
        let (icon, color) = match self {
            ConversationStatus::InProgress => {
                (Icon::Circle, AnsiColorIdentifier::Magenta.to_ansi_color(normal))
            }
            ConversationStatus::Success => {
                (Icon::Check, AnsiColorIdentifier::Green.to_ansi_color(normal))
            }
            ConversationStatus::Error => {
                (Icon::Triangle, AnsiColorIdentifier::Red.to_ansi_color(normal))
            }
            ConversationStatus::Cancelled => {
                (Icon::StopFilled, blended_colors::neutral_5(appearance.theme()))
            }
            ConversationStatus::Blocked { .. } => {
                (Icon::StopFilled, AnsiColorIdentifier::Yellow.to_ansi_color(normal))
            }
        };
        warpui::elements::Icon::new(icon.into(), color)
    }

    pub fn status_icon_and_color(&self, theme: &WarpTheme) -> (Icon, ColorU) {
        match self {
            ConversationStatus::InProgress => (Icon::ClockLoader, theme.ansi_fg_magenta()),
            ConversationStatus::Success => (Icon::Check, theme.ansi_fg_green()),
            ConversationStatus::Error => (Icon::Triangle, theme.ansi_fg_red()),
            ConversationStatus::Cancelled => (Icon::StopFilled, internal_colors::neutral_5(theme)),
            ConversationStatus::Blocked { .. } => (Icon::StopFilled, theme.ansi_fg_yellow()),
        }
    }

    pub fn is_in_progress(&self) -> bool {
        matches!(self, ConversationStatus::InProgress)
    }

    pub fn is_blocked(&self) -> bool {
        matches!(self, ConversationStatus::Blocked { .. })
    }

    /// True iff the run is finished and cannot resume on its own.
    pub fn is_done(&self) -> bool {
        matches!(
            self,
            ConversationStatus::Success | ConversationStatus::Error | ConversationStatus::Cancelled
        )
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
