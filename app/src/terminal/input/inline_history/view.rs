//! Inline history menu view for up-arrow history with conversations, commands and prompts.
use std::collections::HashSet;

use pathfinder_color::ColorU;
use warp_core::ui::appearance::Appearance;
use warp_core::ui::theme::Fill;
use warp_core::ui::theme::color::internal_colors;
use warpui::elements::ChildView;
use warpui::{AppContext, Element, Entity, EntityId, ModelHandle, View, ViewContext, ViewHandle};



use crate::features::FeatureFlag;
use crate::search::data_source::{Query, QueryFilter};
use crate::search::mixer::{SearchMixer, SearchMixerEvent};
use crate::settings_view::SettingsSection;
use crate::terminal::input::buffer_model::{InputBufferModel, InputBufferUpdateEvent};
use crate::terminal::input::inline_history::data_source::{
    AcceptHistoryItem, InlineHistoryMenuDataSource,
};
use crate::terminal::input::inline_menu::{
    InlineMenuEvent, InlineMenuHeaderConfig, InlineMenuModel, InlineMenuPositioner,
    InlineMenuTabConfig, InlineMenuView,
};
use crate::terminal::input::suggestions_mode_model::{
    InputSuggestionsModeEvent, InputSuggestionsModeModel,
};
use crate::terminal::model::session::active_session::ActiveSession;
use crate::ui_components::icons::Icon;
use crate::view_components::action_button::{ActionButton, ActionButtonTheme, ButtonSize};
use crate::workspace::WorkspaceAction;

#[derive(Debug, Clone)]
pub enum InlineHistoryMenuEvent {
    NavigateToConversation {
        
    },
    AcceptCommand {
        command: String,
    },
    AcceptAIPrompt {
        query_text: String,
    },
    SelectCommand {
        command: String,
    },
    SelectAIPrompt {
        query_text: String,
    },
    /// Emitted when a conversation row becomes selected so any previously
    /// previewed command or prompt text is cleared from the input buffer.
    SelectConversation,
    NoResults,
    /// Emitted when the inline menu should be closed and additionally restore the
    /// original input buffer contents.
    Close,
}

#[derive(Clone)]
/// Identifies a history item well enough to reselect the same logical item
/// after rerunning the current query.
enum HistoryItemIdentity {

    Command(String),
    AIPrompt(String),
}

impl HistoryItemIdentity {
    fn from_item(item: &AcceptHistoryItem) -> Self {
        match item {
            AcceptHistoryItem::Conversation {
                conversation_id, ..
            } => Self::Conversation(*conversation_id),
            AcceptHistoryItem::Command { command, .. } => Self::Command(command.clone()),
            AcceptHistoryItem::AIPrompt { query_text } => Self::AIPrompt(query_text.clone()),
        }
    }

    fn matches(&self, item: &AcceptHistoryItem) -> bool {
        match (self, item) {
            (
                Self::Conversation(expected_id),
                AcceptHistoryItem::Conversation {
                    conversation_id, ..
                },
            ) => *expected_id == *conversation_id,
            (Self::Command(expected_command), AcceptHistoryItem::Command { command, .. }) => {
                expected_command == command
            }
            (Self::AIPrompt(expected_query), AcceptHistoryItem::AIPrompt { query_text }) => {
                expected_query == query_text
            }
            _ => false,
        }
    }
}

struct ConfigureButtonTheme;

impl ActionButtonTheme for ConfigureButtonTheme {
    fn background(&self, _hovered: bool, _appearance: &Appearance) -> Option<Fill> {
        None
    }

    fn text_color(
        &self,
        hovered: bool,
        _background: Option<Fill>,
        appearance: &Appearance,
    ) -> ColorU {
        let theme = appearance.theme();
        if hovered {
            internal_colors::text_main(theme, theme.background())
        } else {
            internal_colors::text_sub(theme, theme.background())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryTab {
    All,
    Commands,
    Prompts,
}

fn build_tab_configs(is_agent_view: bool) -> Vec<InlineMenuTabConfig<HistoryTab>> {
    if !is_agent_view {
        return vec![InlineMenuTabConfig {
            id: HistoryTab::All,
            label: "All".to_string(),
            filters: HashSet::new(),
        }];
    }

    vec![
        InlineMenuTabConfig {
            id: HistoryTab::All,
            label: "All".to_string(),
            filters: HashSet::new(),
        },
        InlineMenuTabConfig {
            id: HistoryTab::Commands,
            label: "Commands".to_string(),
            filters: HashSet::from([QueryFilter::Commands]),
        },
        InlineMenuTabConfig {
            id: HistoryTab::Prompts,
            label: "Prompts".to_string(),
            filters: HashSet::from([QueryFilter::PromptHistory]),
        },
    ]
}

pub struct InlineHistoryMenuView {
    menu_view: ViewHandle<InlineMenuView<AcceptHistoryItem, HistoryTab>>,
    mixer: ModelHandle<SearchMixer<AcceptHistoryItem>>,
    model: ModelHandle<InlineMenuModel<AcceptHistoryItem, HistoryTab>>,
    buffer_model: ModelHandle<InputBufferModel>,
    pending_tab_switch_selection: Option<HistoryItemIdentity>,
    caller_supplied_tabs: bool,
    pending_initial_buffer_sync: bool,
}

impl InlineHistoryMenuView {



    /// Returns the model handle for external use (e.g., by message bars).
    pub fn model(&self) -> &ModelHandle<InlineMenuModel<AcceptHistoryItem, HistoryTab>> {
        &self.model
    }

    pub fn render_results_only(&self, app: &AppContext) -> Box<dyn Element> {
        self.menu_view.as_ref(app).render_results_only(
            /* should_render_results_in_reverse */ false, /* horizontal_padding */ 0.,
            app,
        )
    }

    pub fn result_count(&self, app: &AppContext) -> usize {
        self.menu_view.as_ref(app).result_count()
    }

    pub fn select_up(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view.update(ctx, |v, ctx| v.select_up(ctx));
    }

    pub fn select_down(&self, ctx: &mut ViewContext<Self>) {
        let should_close = self.menu_view.read(ctx, |v, _| {
            let result_count = v.result_count();
            let is_last_item_selected =
                result_count > 0 && v.selected_idx().is_some_and(|idx| idx == result_count - 1);
            is_last_item_selected || result_count == 0
        });

        if should_close {
            ctx.emit(InlineHistoryMenuEvent::Close);
        } else {
            self.menu_view.update(ctx, |v, ctx| v.select_down(ctx));
        }
    }

    pub fn select_next_tab(&self, ctx: &mut ViewContext<Self>) -> bool {
        self.menu_view.update(ctx, |v, ctx| v.select_next_tab(ctx))
    }

    pub fn accept_selected_item(&self, ctx: &mut ViewContext<Self>) {
        self.menu_view
            .update(ctx, |v, ctx| v.accept_selected_item(false, ctx));
    }

    pub fn arm_initial_buffer_sync(&mut self) {
        self.pending_initial_buffer_sync = true;
    }

    fn open_with_current_buffer(&mut self, ctx: &mut ViewContext<Self>) {
        let query_text = self.buffer_model.as_ref(ctx).current_value().to_owned();
        let filters = self.model.as_ref(ctx).active_tab_filters();
        self.mixer.update(ctx, |mixer, ctx| {
            mixer.run_query(
                Query {
                    text: query_text,
                    filters,
                },
                ctx,
            );
        });
    }

    fn rerun_query(&self, ctx: &mut ViewContext<Self>) {
        let filters = self.model.as_ref(ctx).active_tab_filters();
        let query_text = self.current_query_text(ctx);
        self.mixer.update(ctx, |mixer, ctx| {
            mixer.run_query(
                Query {
                    text: query_text,
                    filters,
                },
                ctx,
            );
        });
    }

    fn current_query_text(&self, ctx: &ViewContext<Self>) -> String {
        // Read the query text from the mixer rather than the editor buffer. While the
        // inline history menu is open, moving the highlighted row can preview that
        // item in the editor buffer. When we rerun the search after a tab change, we
        // want to preserve the user's typed query, not the temporary preview text.
        self.mixer
            .as_ref(ctx)
            .current_query()
            .map(|q| q.text.clone())
            .unwrap_or_default()
    }
}

impl View for InlineHistoryMenuView {
    fn ui_name() -> &'static str {
        "InlineHistoryMenuView"
    }

    fn render(&self, _app: &warpui::AppContext) -> Box<dyn Element> {
        ChildView::new(&self.menu_view).finish()
    }
}

impl Entity for InlineHistoryMenuView {
    type Event = InlineHistoryMenuEvent;
}
