use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, TypedActionView, View, ViewContext};

use crate::cloud_object::Owner;
use crate::server::ids::SyncId;

pub const BODY_HEIGHT: f32 = 244.;

#[derive(Debug)]
pub enum ImportModalAction {
    Close,
}

pub enum ImportModalEvent {
    OpenTargetWithHashedId(String),
    Close,
}

pub struct ImportModal;

impl ImportModal {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        Self
    }

    pub fn open_with_target(
        &mut self,
        _owner: Owner,
        _initial_folder_id: Option<SyncId>,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn open_file_picker(&mut self, _ctx: &mut ViewContext<Self>) {}
}

impl Entity for ImportModal {
    type Event = ImportModalEvent;
}

impl View for ImportModal {
    fn ui_name() -> &'static str {
        "ImportModal"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for ImportModal {
    type Action = ImportModalAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ImportModalAction::Close => ctx.emit(ImportModalEvent::Close),
        }
    }
}
