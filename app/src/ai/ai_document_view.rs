#[cfg(feature = "local_fs")]
use warp_util::path::LineAndColumnArg;
use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, ModelHandle, TypedActionView, View, ViewContext, ViewHandle};

use crate::ai::document::ai_document_model::{AIDocumentId, AIDocumentVersion};
#[cfg(feature = "local_fs")]
use crate::code::editor_management::CodeSource;
use crate::drive::items::WarpDriveItemId;
use crate::pane_group::focus_state::PaneFocusHandle;
use crate::pane_group::pane::view;
use crate::pane_group::{BackingView, PaneConfiguration, PaneEvent};
use crate::terminal::view::TerminalView;
#[cfg(feature = "local_fs")]
use crate::util::file::external_editor::settings::EditorLayout;
#[cfg(feature = "local_fs")]
use crate::util::openable_file_type::FileTarget;

pub fn init(_app: &mut AppContext) {}

#[derive(Debug, Clone, PartialEq)]
pub enum AIDocumentAction {
    Close,
}

#[derive(Debug, Clone)]
pub enum AIDocumentEvent {
    Pane(PaneEvent),
    CloseRequested,
    ViewInWarpDrive(WarpDriveItemId),
    #[cfg(feature = "local_fs")]
    OpenCodeInWarp {
        source: CodeSource,
        layout: EditorLayout,
        line_col: Option<LineAndColumnArg>,
    },
    #[cfg(feature = "local_fs")]
    OpenFileWithTarget {
        path: std::path::PathBuf,
        target: FileTarget,
        line_col: Option<LineAndColumnArg>,
    },
    AttachPlanAsContext(AIDocumentId),
}

impl From<PaneEvent> for AIDocumentEvent {
    fn from(event: PaneEvent) -> Self {
        AIDocumentEvent::Pane(event)
    }
}

pub struct AIDocumentView {
    document_id: AIDocumentId,
    document_version: AIDocumentVersion,
    pane_configuration: ModelHandle<PaneConfiguration>,
    original_terminal_view: Option<ViewHandle<TerminalView>>,
}

impl AIDocumentView {
    pub fn new(
        document_id: AIDocumentId,
        document_version: AIDocumentVersion,
        ctx: &mut ViewContext<Self>,
    ) -> Self {
        let pane_configuration = ctx.add_model(|_ctx| PaneConfiguration::new("Plan"));
        Self {
            document_id,
            document_version,
            pane_configuration,
            original_terminal_view: None,
        }
    }

    pub fn pane_configuration(&self) -> &ModelHandle<PaneConfiguration> {
        &self.pane_configuration
    }

    pub fn document_id(&self) -> &AIDocumentId {
        &self.document_id
    }

    pub fn document_version(&self) -> AIDocumentVersion {
        self.document_version
    }

    pub fn selected_text(&self, _ctx: &AppContext) -> Option<String> {
        None
    }

    pub fn set_original_terminal_view(&mut self, terminal_view: Option<ViewHandle<TerminalView>>) {
        self.original_terminal_view = terminal_view;
    }

    pub fn terminal_view(&self) -> Option<ViewHandle<TerminalView>> {
        self.original_terminal_view.clone()
    }

    pub fn focus(&mut self, _ctx: &mut ViewContext<Self>) {}

    pub fn bind_window(&self, _window_id: warpui::WindowId, _ctx: &mut ViewContext<Self>) {}
}

impl Entity for AIDocumentView {
    type Event = AIDocumentEvent;
}

impl View for AIDocumentView {
    fn ui_name() -> &'static str {
        "AIDocumentView"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for AIDocumentView {
    type Action = AIDocumentAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AIDocumentAction::Close => ctx.emit(AIDocumentEvent::Pane(PaneEvent::Close)),
        }
    }
}

impl BackingView for AIDocumentView {
    type PaneHeaderOverflowMenuAction = AIDocumentAction;
    type CustomAction = AIDocumentAction;
    type AssociatedData = ();

    fn handle_pane_header_overflow_menu_action(
        &mut self,
        action: &Self::PaneHeaderOverflowMenuAction,
        ctx: &mut ViewContext<Self>,
    ) {
        self.handle_action(action, ctx);
    }

    fn handle_custom_action(&mut self, action: &Self::CustomAction, ctx: &mut ViewContext<Self>) {
        self.handle_action(action, ctx);
    }

    fn close(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(AIDocumentEvent::Pane(PaneEvent::Close));
    }

    fn focus_contents(&mut self, _ctx: &mut ViewContext<Self>) {}

    fn set_focus_handle(&mut self, _focus_handle: PaneFocusHandle, _ctx: &mut ViewContext<Self>) {}

    fn render_header_content(
        &self,
        _header_ctx: &view::HeaderRenderContext<'_>,
        _app: &AppContext,
    ) -> view::HeaderContent {
        view::HeaderContent::Custom {
            element: Empty::new().finish(),
            has_custom_draggable_behavior: false,
        }
    }
}
