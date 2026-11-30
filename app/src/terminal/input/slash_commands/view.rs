use ai::skills::SkillReference;
use warpui::elements::ChildView;
use warpui::{AppContext, Element, Entity, ModelHandle, View, ViewContext, ViewHandle};


use crate::search::slash_command_menu::SlashCommandId;
use crate::terminal::input::buffer_model::InputBufferModel;
use crate::terminal::input::inline_menu::{InlineMenuEvent, InlineMenuPositioner, InlineMenuView};
use crate::terminal::input::slash_command_model::{SlashCommandEntryState, SlashCommandModel};
use crate::terminal::input::slash_commands::{
    AcceptSlashCommandOrSavedPrompt, GuiSlashCommandDataSource, GuiZeroStateDataSource,
    SlashCommandMixer, UpdatedActiveCommands, build_slash_command_mixer, slash_command_query,
};
use crate::terminal::input::suggestions_mode_model::{
    InputSuggestionsModeEvent, InputSuggestionsModeModel,
};

#[derive(Debug, Clone, Copy)]
pub enum CloseReason {
    NoResults,
    ManualDismissal,
}

impl CloseReason {
    pub fn is_manual_dismissal(&self) -> bool {
        matches!(self, Self::ManualDismissal)
    }

    pub fn is_no_results(&self) -> bool {
        matches!(self, Self::NoResults)
    }
}

/// Events emitted by the slash commands menu
#[derive(Debug, Clone)]
pub enum SlashCommandsEvent {
    Close(CloseReason),
    /// `cmd_or_ctrl_enter` is true if accepted via Cmd/Ctrl+Enter (vs Enter/click).
    SelectedStaticCommand {
        id: SlashCommandId,
        cmd_or_ctrl_enter: bool,
    },
    /// A skill was selected from the menu. Contains the skill name (for buffer insertion)
    /// and path/bundled_skill_id (for execution context).
    SelectedSkill {
        reference: SkillReference,
        name: String,
    },
}

/// Wrapper around `InlineMenuView` specialized for slash commands.
///
/// This view:
/// - Creates and owns the slash command data sources
/// - Sets up the mixer with those sources
/// - Maps `InlineMenuEvent<SelectItem>` to `SlashCommandsEvent`
/// - Subscribes to `SlashCommandModel` for query updates
pub struct InlineSlashCommandView {
    menu_view: ViewHandle<InlineMenuView<AcceptSlashCommandOrSavedPrompt>>,
    suggestions_mode_model: ModelHandle<InputSuggestionsModeModel>,
    mixer: ModelHandle<SlashCommandMixer>,
    input_buffer_model: ModelHandle<InputBufferModel>,
}

impl InlineSlashCommandView {

    fn run_query_for_current_slash_filter(&mut self, ctx: &mut ViewContext<Self>) {
        let Some(filter) = self
            .input_buffer_model
            .as_ref(ctx)
            .current_value()
            .strip_prefix('/')
            .map(ToOwned::to_owned)
        else {
            return;
        };

        self.mixer.update(ctx, move |mixer, ctx| {
            if mixer.current_query().is_some_and(|q| q.text == filter) {
                return;
            }
            mixer.run_query(slash_command_query(&filter), ctx);
        });
    }

    fn handle_selection(
        &mut self,
        item: &AcceptSlashCommandOrSavedPrompt,
        cmd_or_ctrl_enter: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        match item {
            AcceptSlashCommandOrSavedPrompt::SlashCommand { id } => {
                ctx.emit(SlashCommandsEvent::SelectedStaticCommand {
                    id: *id,
                    cmd_or_ctrl_enter,
                });
            }
            AcceptSlashCommandOrSavedPrompt::Skill { name, reference } => {
                ctx.emit(SlashCommandsEvent::SelectedSkill {
                    reference: reference.clone(),
                    name: name.clone(),
                });
            }
        }
    }

    pub fn select_up(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view.update(ctx, |v, ctx| v.select_up(ctx));
    }

    pub fn select_down(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view.update(ctx, |v, ctx| v.select_down(ctx));
    }

    pub fn accept_selected_item(&self, cmd_or_ctrl_enter: bool, ctx: &mut ViewContext<Self>) {
        self.menu_view
            .update(ctx, |v, ctx| v.accept_selected_item(cmd_or_ctrl_enter, ctx));
    }

    pub fn result_count(&self, app: &AppContext) -> usize {
        self.mixer.as_ref(app).results().len()
    }
}

impl View for InlineSlashCommandView {
    fn ui_name() -> &'static str {
        "InlineSlashCommandView"
    }

    fn render(&self, _app: &warpui::AppContext) -> Box<dyn Element> {
        ChildView::new(&self.menu_view).finish()
    }
}

impl Entity for InlineSlashCommandView {
    type Event = SlashCommandsEvent;
}
