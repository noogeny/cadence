use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, TypedActionView, View, ViewContext};

use crate::drive::sharing::{ContentEditability, ShareableObject};
use crate::server::telemetry::SharingDialogSource;

pub struct SharingDialog {
    target: Option<ShareableObject>,
}

#[derive(Debug, Clone)]
pub enum SharingDialogEvent {
    Close,
}

#[derive(Debug, Clone)]
pub enum SharingDialogAction {
    Close,
}

pub fn init(_app: &mut AppContext) {}

impl SharingDialog {
    pub fn new(target: Option<ShareableObject>, _ctx: &mut ViewContext<Self>) -> Self {
        Self { target }
    }

    pub fn set_target(&mut self, target: Option<ShareableObject>, _ctx: &mut ViewContext<Self>) {
        self.target = target;
    }

    pub fn has_target(&self) -> bool {
        self.target.is_some()
    }

    pub fn has_shared_session_target(&self) -> bool {
        false
    }

    pub fn has_shared_session_link(&self, _app: &AppContext) -> bool {
        false
    }

    pub fn refresh_shared_session_link(&mut self, _ctx: &mut ViewContext<Self>) {}

    pub fn show_qr_code(&mut self, _ctx: &mut ViewContext<Self>) {}

    pub fn is_unsharable_conversation(&self, _app: &AppContext) -> bool {
        true
    }

    pub fn editability(&self, _app: &AppContext) -> ContentEditability {
        ContentEditability::ReadOnly
    }

    pub fn report_open(&self, _source: SharingDialogSource, _ctx: &mut ViewContext<Self>) {}

    pub fn copy_link(&self, _ctx: &mut ViewContext<Self>) {}

    pub fn add_invitee_email(&mut self, _invitee_email: String, _ctx: &mut ViewContext<Self>) {}
}

impl Entity for SharingDialog {
    type Event = SharingDialogEvent;
}

impl View for SharingDialog {
    fn ui_name() -> &'static str {
        "SharingDialog"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for SharingDialog {
    type Action = SharingDialogAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            SharingDialogAction::Close => ctx.emit(SharingDialogEvent::Close),
        }
    }
}
