use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, ModelHandle, TypedActionView, View, ViewContext};

use crate::ai::custom_model_routers::CustomModelRouter;
use crate::pane_group::focus_state::PaneFocusHandle;
use crate::pane_group::pane::view;
use crate::pane_group::{BackingView, PaneConfiguration, PaneEvent};

pub const HEADER_TEXT: &str = "Router Editor";

#[derive(Debug, Clone)]
pub enum CustomRouterEditorEvent {
    Pane(PaneEvent),
}

#[derive(Debug, Clone, PartialEq)]
pub enum CustomRouterEditorAction {
    Close,
}

pub struct CustomRouterEditorView {
    pane_configuration: ModelHandle<PaneConfiguration>,
}

impl CustomRouterEditorView {
    pub fn new(_existing: Option<CustomModelRouter>, ctx: &mut ViewContext<Self>) -> Self {
        let pane_configuration = ctx.add_model(|_ctx| PaneConfiguration::new(HEADER_TEXT));
        Self { pane_configuration }
    }

    pub fn pane_configuration(&self) -> ModelHandle<PaneConfiguration> {
        self.pane_configuration.clone()
    }

    pub fn focus(&mut self, _ctx: &mut ViewContext<Self>) {}
}

impl Entity for CustomRouterEditorView {
    type Event = CustomRouterEditorEvent;
}

impl View for CustomRouterEditorView {
    fn ui_name() -> &'static str {
        "CustomRouterEditorView"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for CustomRouterEditorView {
    type Action = CustomRouterEditorAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            CustomRouterEditorAction::Close => {
                ctx.emit(CustomRouterEditorEvent::Pane(PaneEvent::Close));
            }
        }
    }
}

impl BackingView for CustomRouterEditorView {
    type PaneHeaderOverflowMenuAction = CustomRouterEditorAction;
    type CustomAction = ();
    type AssociatedData = ();

    fn handle_pane_header_overflow_menu_action(
        &mut self,
        action: &Self::PaneHeaderOverflowMenuAction,
        ctx: &mut ViewContext<Self>,
    ) {
        self.handle_action(action, ctx);
    }

    fn close(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(CustomRouterEditorEvent::Pane(PaneEvent::Close));
    }

    fn focus_contents(&mut self, ctx: &mut ViewContext<Self>) {
        self.focus(ctx);
    }

    fn render_header_content(
        &self,
        _ctx: &view::HeaderRenderContext<'_>,
        _app: &AppContext,
    ) -> view::HeaderContent {
        view::HeaderContent::Standard(view::StandardHeader {
            title: HEADER_TEXT.into(),
            title_secondary: None,
            title_style: None,
            title_clip_config: warpui::text_layout::ClipConfig::start(),
            title_max_width: None,
            left_of_title: None,
            right_of_title: None,
            left_of_overflow: None,
            options: view::StandardHeaderOptions {
                always_show_icons: true,
                ..Default::default()
            },
        })
    }

    fn set_focus_handle(&mut self, _focus_handle: PaneFocusHandle, _ctx: &mut ViewContext<Self>) {}
}
