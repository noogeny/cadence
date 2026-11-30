use warpui::elements::{Element, Empty};
use warpui::{
    AppContext, Entity, EntityId, ModelHandle, TypedActionView, View, ViewContext, WindowId,
};

use super::TipsCompleted;
use crate::changelog_model::ChangelogModel;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ResourceCenterPage {
    Main,
    Keybindings,
}

pub enum ResourceCenterEvent {
    Close,
    Escape,
}

pub struct ResourceCenterView {
    current_page: ResourceCenterPage,
}

#[derive(Debug, Clone)]
pub enum ResourceCenterAction {
    Close,
}

impl ResourceCenterView {
    pub fn new(
        _ctx: &mut ViewContext<Self>,
        _tips_completed: ModelHandle<TipsCompleted>,
        _changelog_model_handle: ModelHandle<ChangelogModel>,
    ) -> Self {
        Self {
            current_page: ResourceCenterPage::Main,
        }
    }

    pub fn get_current_page(&self) -> ResourceCenterPage {
        self.current_page
    }

    pub fn set_current_page(&mut self, new_page: ResourceCenterPage, _ctx: &mut ViewContext<Self>) {
        self.current_page = new_page;
    }

    pub fn close(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(ResourceCenterEvent::Close);
    }

    pub fn set_action_target(
        &mut self,
        _window_id: WindowId,
        _input_id: Option<EntityId>,
        _ctx: &mut ViewContext<Self>,
    ) {
    }
}

impl Entity for ResourceCenterView {
    type Event = ResourceCenterEvent;
}

impl TypedActionView for ResourceCenterView {
    type Action = ResourceCenterAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            ResourceCenterAction::Close => ctx.emit(ResourceCenterEvent::Close),
        }
    }
}

impl View for ResourceCenterView {
    fn ui_name() -> &'static str {
        "ResourceCenterView"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}
