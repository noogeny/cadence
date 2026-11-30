use ai::skills::SkillReference;
use warpui::elements::ChildView;
use warpui::{Element, Entity, EntityId, ModelHandle, View, ViewContext, ViewHandle};


use crate::search::data_source::Query;
use crate::search::mixer::{SearchMixer, SearchMixerEvent};
use crate::terminal::input::buffer_model::{InputBufferModel, InputBufferUpdateEvent};
use crate::terminal::input::inline_menu::{InlineMenuEvent, InlineMenuPositioner, InlineMenuView};
use crate::terminal::input::skills::data_source::{
    AcceptSkill, SkillSelectorDataSource, UpdatedAvailableSkills,
};
use crate::terminal::input::suggestions_mode_model::{
    InputSuggestionsModeEvent, InputSuggestionsModeModel,
};
use crate::terminal::model::session::active_session::ActiveSession;


#[derive(Debug, Clone)]
pub enum InlineSkillSelectorEvent {
    SelectedSkill {
        skill_name: String,
        skill_reference: SkillReference,
    },
}

pub struct InlineSkillSelectorView {
    menu_view: ViewHandle<InlineMenuView<AcceptSkill>>,
    mixer: ModelHandle<SearchMixer<AcceptSkill>>,
    data_source: ModelHandle<SkillSelectorDataSource>,
    suggestions_mode_model: ModelHandle<InputSuggestionsModeModel>,
    input_buffer_model: ModelHandle<InputBufferModel>,
}

impl InlineSkillSelectorView {


    /// Sets whether bundled skills are included in results.
    /// Should be called before opening the menu.
    pub fn set_include_bundled(&self, include_bundled: bool, ctx: &mut ViewContext<Self>) {
        self.data_source.update(ctx, |ds, _| {
            ds.set_include_bundled(include_bundled);
        });
    }

    pub fn select_up(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view.update(ctx, |v, ctx| v.select_up(ctx));
    }

    pub fn select_down(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view.update(ctx, |v, ctx| v.select_down(ctx));
    }

    pub fn accept_selected_item(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view
            .update(ctx, |v, ctx| v.accept_selected_item(false, ctx));
    }
}

impl View for InlineSkillSelectorView {
    fn ui_name() -> &'static str {
        "InlineSkillSelectorView"
    }

    fn render(&self, _app: &warpui::AppContext) -> Box<dyn Element> {
        ChildView::new(&self.menu_view).finish()
    }
}

impl Entity for InlineSkillSelectorView {
    type Event = InlineSkillSelectorEvent;
}
