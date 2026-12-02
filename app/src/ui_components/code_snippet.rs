use warpui::elements::{
    Border, Container, CornerRadius, CrossAxisAlignment, Empty, Flex, MainAxisAlignment,
    MainAxisSize, MouseStateHandle, ParentElement, Radius, Text,
};
use warpui::ui_components::components::UiComponent;
use warpui::{AppContext, Element, EventContext, SingletonEntity};

use crate::appearance::Appearance;
use crate::ui_components::blended_colors;
use crate::ui_components::buttons::icon_button;
use crate::ui_components::icons::Icon;

const CORNER_RADIUS: f32 = 8.;
const HORIZONTAL_PADDING: f32 = 16.;
const VERTICAL_PADDING: f32 = 10.;

#[derive(Default, Clone)]
pub struct CodeSnippetButtonHandles {
    pub copy_button: MouseStateHandle,
    pub run_button: MouseStateHandle,
}

pub type HandleCode = Box<dyn FnMut(String, &mut EventContext)>;

/// A selectable code snippet with an optional footer label and copy / run-in-terminal buttons.
pub fn render_code_snippet(
    code: &str,
    label: Option<String>,
    on_execute: Option<HandleCode>,
    on_copy: Option<HandleCode>,
    handles: CodeSnippetButtonHandles,
    app: &AppContext,
) -> Box<dyn Element> {
    let appearance = Appearance::as_ref(app);
    let theme = appearance.theme();

    let code_element = Text::new(
        code.to_owned(),
        appearance.monospace_font_family(),
        appearance.monospace_font_size(),
    )
    .with_color(blended_colors::text_main(theme, theme.surface_1()))
    .with_selectable(true)
    .finish();

    let label_element = label.map_or_else(
        || Empty::new().finish(),
        |label| {
            Text::new_inline(
                label,
                appearance.monospace_font_family(),
                appearance.monospace_font_size(),
            )
            .with_color(blended_colors::text_sub(theme, theme.surface_3()))
            .finish()
        },
    );

    let mut buttons = Flex::row().with_cross_axis_alignment(CrossAxisAlignment::Center);
    let buttons_spec = [
        (on_copy, Icon::Copy, "Copy", handles.copy_button),
        (
            on_execute,
            Icon::TerminalInput,
            "Run in terminal",
            handles.run_button,
        ),
    ];
    for (handler, icon, tooltip, mouse_state) in buttons_spec {
        let Some(mut handler) = handler else {
            continue;
        };
        let ui_builder = appearance.ui_builder().clone();
        let code = code.to_owned();
        buttons.add_child(
            Container::new(
                icon_button(appearance, icon, false, mouse_state)
                    .with_tooltip(move || ui_builder.tool_tip(tooltip.to_owned()).build().finish())
                    .build()
                    .on_click(move |ctx, _, _| handler(code.clone(), ctx))
                    .finish(),
            )
            .with_margin_left(8.)
            .finish(),
        );
    }

    let footer = Flex::row()
        .with_cross_axis_alignment(CrossAxisAlignment::Center)
        .with_main_axis_alignment(MainAxisAlignment::SpaceBetween)
        .with_main_axis_size(MainAxisSize::Max)
        .with_child(label_element)
        .with_child(buttons.finish())
        .finish();

    let content = Flex::column()
        .with_cross_axis_alignment(CrossAxisAlignment::Stretch)
        .with_child(
            Container::new(code_element)
                .with_padding_top(VERTICAL_PADDING)
                .with_horizontal_padding(HORIZONTAL_PADDING)
                .finish(),
        )
        .with_child(
            Container::new(footer)
                .with_padding_top(6.)
                .with_padding_bottom(12.)
                .with_horizontal_padding(HORIZONTAL_PADDING)
                .finish(),
        )
        .finish();

    Container::new(content)
        .with_background(theme.surface_2())
        .with_border(Border::all(1.).with_border_fill(theme.outline()))
        .with_corner_radius(CornerRadius::with_all(Radius::Pixels(CORNER_RADIUS)))
        .finish()
}
