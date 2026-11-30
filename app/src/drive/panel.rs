use futures::Future;
use warpui::elements::{Element, Empty};
use warpui::{AppContext, Entity, TypedActionView, View, ViewContext};

use super::items::WarpDriveItemId;
use super::{CloudObjectTypeAndId, DriveObjectType};
use crate::ai::document::ai_document_model::AIDocumentId;
use crate::cloud_object::{Owner, Space};
use crate::env_vars::CloudEnvVarCollection;
use crate::env_vars::manager::EnvVarCollectionSource;
use crate::notebooks::manager::NotebookSource;
use crate::server::ids::{ServerId, SyncId};
use crate::server::telemetry::SharingDialogSource;
use crate::workflows::manager::WorkflowOpenSource;
use crate::workflows::{CloudWorkflow, WorkflowViewMode};

pub const MIN_SIDEBAR_WIDTH: f32 = 250.;
pub const MAX_SIDEBAR_WIDTH_RATIO: f32 = 0.75;
pub const WARP_DRIVE_POSITION_ID: &str = "warp_drive";

pub struct DrivePanel;

#[derive(Clone, Debug)]
pub enum DrivePanelAction {
    OpenSearch,
    FocusDriveIndex,
}

#[derive(Clone, Debug)]
pub enum DrivePanelEvent {
    RunWorkflow(Box<CloudWorkflow>),
    InvokeEnvironmentVariables {
        env_var_collection: Box<CloudEnvVarCollection>,
        in_subshell: bool,
    },
    OpenSearch,
    OpenSharedObjectsCreationDeniedModal(DriveObjectType, ServerId),
    OpenTeamSettingsPage,
    OpenAIFactCollection,
    OpenMCPServerCollection,
    OpenImportModal {
        owner: Owner,
        initial_folder_id: Option<SyncId>,
    },
    OpenWorkflowModalWithNew {
        space: Space,
        initial_folder_id: Option<SyncId>,
    },
    OpenWorkflowModalWithCloudWorkflow(SyncId),
    OpenNotebook(NotebookSource),
    OpenEnvVarCollection(EnvVarCollectionSource),
    OpenWorkflowInPane(WorkflowOpenSource, WorkflowViewMode),
    FocusWarpDrive,
    AttachPlanAsContext(AIDocumentId),
}

impl DrivePanel {
    pub fn new(_ctx: &mut ViewContext<Self>) -> Self {
        Self
    }

    pub fn move_object_to_team_owner(
        &mut self,
        _cloud_object_type_and_id: CloudObjectTypeAndId,
        _space: Space,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn set_selected_object(
        &mut self,
        _id: Option<WarpDriveItemId>,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn run_workflow(&mut self, workflow: CloudWorkflow, ctx: &mut ViewContext<Self>) {
        ctx.emit(DrivePanelEvent::RunWorkflow(Box::new(workflow)));
    }

    pub fn invoke_environment_variables(
        &mut self,
        env_var_collection: CloudEnvVarCollection,
        in_subshell: bool,
        ctx: &mut ViewContext<Self>,
    ) {
        ctx.emit(DrivePanelEvent::InvokeEnvironmentVariables {
            env_var_collection: Box::new(env_var_collection),
            in_subshell,
        });
    }

    pub fn open_existing_workflow_in_pane(
        &self,
        workflow_id: SyncId,
        open_mode: WorkflowViewMode,
        ctx: &mut ViewContext<Self>,
    ) {
        ctx.emit(DrivePanelEvent::OpenWorkflowInPane(
            WorkflowOpenSource::Existing(workflow_id),
            open_mode,
        ));
    }

    pub fn open_workflow_modal_with_new(
        &mut self,
        ctx: &mut ViewContext<Self>,
        space: Space,
        initial_folder_id: Option<SyncId>,
    ) {
        ctx.emit(DrivePanelEvent::OpenWorkflowModalWithNew {
            space,
            initial_folder_id,
        });
    }

    pub fn open_existing_notebook(&self, notebook_id: SyncId, ctx: &mut ViewContext<Self>) {
        ctx.emit(DrivePanelEvent::OpenNotebook(NotebookSource::Existing(
            notebook_id,
        )));
    }

    pub fn open_workflow_modal_with_existing(
        &mut self,
        workflow_id: SyncId,
        ctx: &mut ViewContext<Self>,
    ) {
        ctx.emit(DrivePanelEvent::OpenWorkflowModalWithCloudWorkflow(
            workflow_id,
        ));
    }

    pub fn open_existing_env_var_collection(
        &mut self,
        env_var_collection_id: SyncId,
        ctx: &mut ViewContext<Self>,
    ) {
        ctx.emit(DrivePanelEvent::OpenEnvVarCollection(
            EnvVarCollectionSource::Existing(env_var_collection_id),
        ));
    }

    pub fn open_cloud_object_dialog(
        &mut self,
        _cloud_object_type: DriveObjectType,
        _space: Space,
        _initial_folder_id: Option<SyncId>,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn create_workflow_with_content(
        &mut self,
        _space: Space,
        _initial_folder_id: Option<SyncId>,
        _content: String,
        _is_for_agent_mode: bool,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn open_ai_fact_collection_pane(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(DrivePanelEvent::OpenAIFactCollection);
    }

    pub fn open_mcp_server_collection_pane(&mut self, ctx: &mut ViewContext<Self>) {
        ctx.emit(DrivePanelEvent::OpenMCPServerCollection);
    }

    pub fn initialize_drive_section_states(&mut self, _ctx: &mut ViewContext<Self>) {}

    pub fn expand_section_for_drive_item_id(
        &mut self,
        _item_id: WarpDriveItemId,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn scroll_item_into_view(
        &mut self,
        _item_id: WarpDriveItemId,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn set_focused_index(
        &mut self,
        _focused_index: Option<usize>,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn set_focused_item(
        &mut self,
        _item_id: WarpDriveItemId,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn open_object_sharing_settings(
        &mut self,
        _object_id: CloudObjectTypeAndId,
        _invitee_email: Option<String>,
        _source: SharingDialogSource,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn has_warp_drive_initialized_sections(
        &self,
        _app: &AppContext,
    ) -> impl Future<Output = ()> + use<> {
        std::future::ready(())
    }

    pub fn reset_focused_index_in_warp_drive(
        &mut self,
        _should_scroll: bool,
        _ctx: &mut ViewContext<Self>,
    ) {
    }

    pub fn reset_and_open_to_main_index(&mut self, _ctx: &mut ViewContext<Self>) {}

    pub fn undo_trash(
        &mut self,
        _cloud_object_type_and_id: &CloudObjectTypeAndId,
        _ctx: &mut ViewContext<Self>,
    ) {
    }
}

impl View for DrivePanel {
    fn ui_name() -> &'static str {
        "DrivePanel"
    }

    fn render(&self, _app: &AppContext) -> Box<dyn Element> {
        Empty::new().finish()
    }
}

impl Entity for DrivePanel {
    type Event = DrivePanelEvent;
}

impl TypedActionView for DrivePanel {
    type Action = DrivePanelAction;

    fn handle_action(&mut self, action: &DrivePanelAction, ctx: &mut ViewContext<Self>) {
        match action {
            DrivePanelAction::OpenSearch => ctx.emit(DrivePanelEvent::OpenSearch),
            DrivePanelAction::FocusDriveIndex => {}
        }
    }
}

pub(crate) mod styles {
    pub const SEARCH_BUTTON_PADDING_RIGHT: f32 = 4.;
}
