use std::sync::Arc;

use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, TypedActionView, View, ViewContext, ViewHandle};

use crate::ai_assistant::AskAIType;
use crate::editor::{EditorOptions, EditorView};
use crate::server::server_api::ServerApi;
use crate::server::server_api::ai::AIClient;

pub const HEXAGON_ALERT_SVG_PATH: &str = "bundled/svg/alert-hexagon.svg";

pub enum AIAssistantPanelEvent {
    ClosePanel,
    PasteInTerminalInput(Arc<String>),
    FocusTerminalInput,
    OpenWorkflowModalWithCommand(String),
}

pub struct AIAssistantPanelView {
    editor: ViewHandle<EditorView>,
}

#[derive(Debug, Clone)]
pub enum AIAssistantAction {
    ClosePanel,
    PreparedPrompt(&'static str),
}

pub fn init(_app: &mut AppContext) {}

impl AIAssistantPanelView {
    pub fn new(
        _server_api: Arc<ServerApi>,
        _ai_client: Arc<dyn AIClient>,
        ctx: &mut ViewContext<Self>,
    ) -> Self {
        let editor = ctx.add_typed_action_view(|ctx| EditorView::new(EditorOptions::default(), ctx));
        Self { editor }
    }

    pub fn ask_ai(&mut self, _ask_type: &AskAIType, _ctx: &mut ViewContext<Self>) {}

    pub fn editor(&self) -> &ViewHandle<EditorView> {
        &self.editor
    }
}

impl Entity for AIAssistantPanelView {
    type Event = AIAssistantPanelEvent;
}

impl View for AIAssistantPanelView {
    fn ui_name() -> &'static str {
        "AIAssistantPanelView"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for AIAssistantPanelView {
    type Action = AIAssistantAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            AIAssistantAction::ClosePanel => ctx.emit(AIAssistantPanelEvent::ClosePanel),
            AIAssistantAction::PreparedPrompt(_) => {}
        }
    }
}
