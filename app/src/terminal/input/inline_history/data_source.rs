//! Data source for the inline history menu.
//!
//! Ordering semantics match the legacy up-arrow history menu:
//! - Items from different sessions appear before items from the current session
//! - Within each group, items are sorted by timestamp (oldest first)
//! - Commands are deduplicated, keeping the most recent occurrence
//! - The result is that current session items appear at the bottom (closer to input)

use chrono::Local;
use ordered_float::OrderedFloat;
use warpui::{AppContext, Entity, EntityId, ModelHandle, SingletonEntity};

use crate::input_suggestions::HistoryInputSuggestion;
use crate::search::SyncDataSource;
use crate::search::data_source::{Query, QueryFilter, QueryResult};
use crate::search::mixer::DataSourceRunErrorWrapper;
use crate::terminal::history::{History, UpArrowHistoryConfig};
use crate::terminal::input::inline_history::search_item::InlineHistoryItem;
use crate::terminal::input::inline_menu::{
    InlineMenuAction, InlineMenuClickBehavior, InlineMenuType,
};
use crate::terminal::model::session::active_session::ActiveSession;

#[derive(Clone, Debug)]
pub enum AcceptHistoryItem {
    Command { command: String },
}

impl AcceptHistoryItem {
    pub fn buffer_replacement_text(&self) -> Option<&String> {
        match self {
            AcceptHistoryItem::Command { command } => Some(command),
        }
    }
}

impl InlineMenuAction for AcceptHistoryItem {
    const MENU_TYPE: InlineMenuType = InlineMenuType::InlineHistoryMenu;

    fn click_behavior(&self) -> InlineMenuClickBehavior {
        InlineMenuClickBehavior::SelectOnClick
    }
}

/// Data source that provides command history for a terminal view.
pub struct InlineHistoryMenuDataSource {
    terminal_view_id: EntityId,
    active_session: ModelHandle<ActiveSession>,
}

impl InlineHistoryMenuDataSource {
    pub fn new(terminal_view_id: EntityId, active_session: ModelHandle<ActiveSession>) -> Self {
        Self {
            terminal_view_id,
            active_session,
        }
    }
}

impl SyncDataSource for InlineHistoryMenuDataSource {
    type Action = AcceptHistoryItem;

    fn run_query(
        &self,
        query: &Query,
        app: &AppContext,
    ) -> Result<Vec<QueryResult<Self::Action>>, DataSourceRunErrorWrapper> {
        if !(query.filters.is_empty() || query.filters.contains(&QueryFilter::Commands)) {
            return Ok(Vec::new());
        }
        let trimmed_query = query.text.trim();
        let prefix_match_len = trimmed_query.len();
        let session_id = self.active_session.as_ref(app).session(app).map(|s| s.id());

        let mut results = Vec::new();
        for suggestion in History::as_ref(app).up_arrow_suggestions_for_terminal_surface(
            self.terminal_view_id,
            session_id,
            UpArrowHistoryConfig {
                include_commands: true,
                include_prompts: false,
            },
            app,
        ) {
            let HistoryInputSuggestion::Command { entry } = &suggestion else {
                continue;
            };
            let command = suggestion.normalized_text();
            if !trimmed_query.is_empty() && !command.starts_with(trimmed_query) {
                continue;
            }
            let item = InlineHistoryItem::command(
                command.to_owned(),
                entry.start_ts.unwrap_or_else(Local::now),
            )
            .with_prefix_match_len(prefix_match_len)
            .with_score(OrderedFloat(results.len() as f64));
            results.push(QueryResult::from(item));
        }
        Ok(results)
    }
}

impl Entity for InlineHistoryMenuDataSource {
    type Event = ();
}
