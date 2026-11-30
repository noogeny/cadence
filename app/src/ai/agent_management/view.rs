use cloud_object_models::notebook::NotebookId;
use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, TypedActionView, View, ViewContext};

use crate::ai::agent_conversations_model::AgentConversationEntryId;
use crate::app_state::PersistedAgentManagementFilters;
use crate::workflows::WorkflowType;

pub fn init(_app: &mut AppContext) {}

pub type ManagementCardItemId = AgentConversationEntryId;

pub struct AgentManagementView {
    filters: PersistedAgentManagementFilters,
}

impl AgentManagementView {
    pub fn new(
        persisted_filters: Option<PersistedAgentManagementFilters>,
        _ctx: &mut ViewContext<Self>,
    ) -> Self {
        Self {
            filters: persisted_filters.unwrap_or_default(),
        }
    }

    pub fn get_filters(&self) -> PersistedAgentManagementFilters {
        self.filters.clone()
    }

    pub fn apply_environment_filter_from_link(
        &mut self,
        _environment_id: String,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn show_setup_guide_from_link(&mut self, _ctx: &mut ViewContext<Self>) {}
}

#[derive(Debug, Clone)]
pub enum AgentManagementViewAction {
    ClearFilters,
}

pub enum AgentManagementViewEvent {
    OpenNewTabAndRunWorkflow(Box<WorkflowType>),
    OpenPlanNotebook { notebook_uid: NotebookId },
}

impl Entity for AgentManagementView {
    type Event = AgentManagementViewEvent;
}

impl View for AgentManagementView {
    fn ui_name() -> &'static str {
        "AgentManagementView"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl TypedActionView for AgentManagementView {
    type Action = AgentManagementViewAction;

    fn handle_action(&mut self, _action: &Self::Action, _ctx: &mut ViewContext<Self>) {}
}
