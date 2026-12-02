use std::sync::Arc;

use warpui::{Action, TypedActionView, View, ViewContext, ViewHandle};

use crate::ui_components::icons::Icon;
use crate::view_components::action_button::{
    ActionButton, ActionButtonTheme, AdjoinedSide, ButtonSize, KeystrokeSource,
};

// Size switch thresholds for responsive button behavior

/// Stores normal and compact (i.e. without a keybinding display) versions of action buttons
/// for use in views that need to display buttons in different modes.
#[derive(Clone)]
pub struct CompactibleActionButton {
    compact_button: ViewHandle<ActionButton>,
    expanded_button: ViewHandle<ActionButton>,
}

impl CompactibleActionButton {
    /// Creates a new button pair with compact and regular variants.
    pub fn new<T, A>(
        label: String,
        keybinding: Option<KeystrokeSource>,
        size: ButtonSize,
        action: A,
        compact_icon: Icon,
        theme: Arc<dyn ActionButtonTheme>,
        ctx: &mut ViewContext<'_, T>,
    ) -> Self
    where
        T: TypedActionView<Action = A> + View,
        A: Action + Clone + 'static,
    {
        let action_for_compact = action.clone();
        let compact_button = ctx.add_typed_action_view(|ctx| {
            let mut compact_button =
                ActionButton::new_with_boxed_theme(String::new(), Arc::clone(&theme))
                    .with_size(size)
                    .with_icon(compact_icon)
                    .with_tooltip(label.clone())
                    .on_click(move |ctx| ctx.dispatch_typed_action(action_for_compact.clone()));

            if let Some(ref kb) = keybinding
                && let Some(tooltip_sublabel) = kb.displayed(ctx)
            {
                compact_button = compact_button.with_tooltip_sublabel(tooltip_sublabel);
            }

            compact_button
        });

        let expanded_button = ctx.add_typed_action_view(move |ctx| {
            let mut button = ActionButton::new_with_boxed_theme(label.clone(), theme)
                .with_size(size)
                .on_click(move |ctx| ctx.dispatch_typed_action(action.clone()));

            if let Some(kb) = keybinding {
                button = button.with_keybinding(kb, ctx);
            }

            button
        });

        Self {
            compact_button,
            expanded_button,
        }
    }

    pub fn set_adjoined_side<T: View>(
        &mut self,
        adjoined_side: AdjoinedSide,
        ctx: &mut ViewContext<T>,
    ) {
        self.compact_button.update(ctx, |button, ctx| {
            button.set_adjoined_side(adjoined_side, ctx);
        });
        self.expanded_button.update(ctx, |button, ctx| {
            button.set_adjoined_side(adjoined_side, ctx);
        });
    }
}
