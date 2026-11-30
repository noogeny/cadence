use std::collections::HashSet;

use warpui::{AppContext, SingletonEntity};

use super::History;
use crate::input_suggestions::HistoryInputSuggestion;
use crate::suggestions::ignored_suggestions_model::{IgnoredSuggestionsModel, SuggestionType};
use crate::terminal::model::session::SessionId;

impl History {
    /// Returns the session's command history for up-arrow navigation, sorted oldest to newest
    /// and deduplicated so only the latest occurrence of each command remains.
    pub(crate) fn up_arrow_suggestions(
        &self,
        session_id: Option<SessionId>,
        app: &AppContext,
    ) -> Vec<HistoryInputSuggestion<'_>> {
        let ignored_suggestions = app
            .has_singleton_model::<IgnoredSuggestionsModel>()
            .then(|| IgnoredSuggestionsModel::handle(app).as_ref(app));

        let mut suggestions: Vec<_> = session_id
            .and_then(|session_id| self.commands(session_id))
            .unwrap_or_default()
            .into_iter()
            .filter(|entry| {
                ignored_suggestions.is_none_or(|ignored_suggestions| {
                    !ignored_suggestions.is_ignored(&entry.command, SuggestionType::ShellCommand)
                })
            })
            .map(|entry| HistoryInputSuggestion::Command { entry })
            .collect();

        let all_live_session_ids = self.all_live_session_ids();
        suggestions.sort_by(|a, b| a.cmp(b, session_id, &all_live_session_ids));

        let mut seen = HashSet::new();
        let mut keep: Vec<_> = suggestions
            .into_iter()
            .rev()
            .filter(|suggestion| {
                let text = suggestion.normalized_text();
                !text.is_empty() && seen.insert(text.to_owned())
            })
            .collect();
        keep.reverse();
        keep
    }
}
