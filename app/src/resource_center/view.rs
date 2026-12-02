use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, EntityId, TypedActionView, View, ViewContext, WindowId};

#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ResourceCenterPage {
    #[default]
    Main,
    Keybindings,
}

pub enum ResourceCenterEvent {
    Close,
    Escape,
}

#[derive(Default)]
pub struct ResourceCenterView {
    current_page: ResourceCenterPage,
}

#[derive(Debug, Clone)]
pub enum ResourceCenterAction {
    Close,
}

impl ResourceCenterView {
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
