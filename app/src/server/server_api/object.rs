use std::collections::HashMap;

use anyhow::{Result, anyhow};
use async_channel::Sender;
use async_trait::async_trait;
use chrono::{DateTime, Utc};
use cloud_object_client::{
    BulkCreateCloudObjectResult, BulkCreateGenericStringObjectsRequest, CreateCloudObjectResult,
    CreateObjectRequest, GenericStringObjectFormat, GenericStringObjectUniqueKey,
    GetCloudObjectResponse, InitialLoadResponse, ObjectActionHistory, ObjectActionType,
    ObjectDeleteResult, ObjectMetadataUpdateResult, ObjectPermissionUpdateResult,
    ObjectPermissionsUpdateData, ObjectType, ObjectUpdateMessage, ObjectsToUpdate, Owner, Revision,
    SerializedModel, ServerFolder, ServerMetadata, ServerNotebook, ServerObject, ServerPermissions,
    ServerWorkflow, UpdateCloudObjectResult, WorkflowId,
};
pub use cloud_object_client::{GuestIdentifier, ObjectClient};
use cloud_objects::drive::sharing::SharingAccessLevel;
use cloud_objects::ids::{FolderId, GenericStringObjectId, ServerId};
use warp_graphql::object_permissions::AccessLevel;

use super::ServerApi;

const LOCAL_ONLY_ERR: &str = "Local-only mode: Cadence Drive cloud sync removed";

#[cfg_attr(not(target_family = "wasm"), async_trait)]
#[cfg_attr(target_family = "wasm", async_trait(?Send))]
impl ObjectClient for ServerApi {
    async fn create_workflow(
        &self,
        _request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_workflow(
        &self,
        _workflow_id: WorkflowId,
        _data: SerializedModel,
        _revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<ServerWorkflow>> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn bulk_create_generic_string_objects(
        &self,
        _owner: Owner,
        _objects: &[BulkCreateGenericStringObjectsRequest],
    ) -> Result<BulkCreateCloudObjectResult> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn create_generic_string_object(
        &self,
        _format: GenericStringObjectFormat,
        _uniqueness_key: Option<GenericStringObjectUniqueKey>,
        _request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn create_notebook(
        &self,
        _request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_notebook(
        &self,
        _notebook_id: cloud_object_models::NotebookId,
        _title: Option<String>,
        _data: Option<SerializedModel>,
        _revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<ServerNotebook>> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn create_folder(
        &self,
        _request: CreateObjectRequest,
    ) -> Result<CreateCloudObjectResult> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_folder(
        &self,
        _folder_id: FolderId,
        _name: SerializedModel,
    ) -> Result<UpdateCloudObjectResult<ServerFolder>> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_generic_string_object(
        &self,
        _object_id: GenericStringObjectId,
        _model: SerializedModel,
        _revision: Option<Revision>,
    ) -> Result<UpdateCloudObjectResult<Box<dyn ServerObject>>> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn grab_notebook_edit_access(
        &self,
        _notebook_id: cloud_object_models::NotebookId,
    ) -> Result<ServerMetadata> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn give_up_notebook_edit_access(
        &self,
        _notebook_id: cloud_object_models::NotebookId,
    ) -> Result<ServerMetadata> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn get_warp_drive_updates(
        &self,
        _message_sender: Sender<ObjectUpdateMessage>,
        _stream_ready_sender: Sender<()>,
    ) -> Result<()> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn fetch_changed_objects(
        &self,
        _objects_to_update: ObjectsToUpdate,
        _force_refresh: bool,
    ) -> Result<InitialLoadResponse> {
        Ok(InitialLoadResponse::default())
    }

    async fn fetch_single_cloud_object(&self, _id: ServerId) -> Result<GetCloudObjectResponse> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn transfer_notebook_owner(
        &self,
        _notebook_id: cloud_object_models::NotebookId,
        _owner: Owner,
    ) -> Result<bool> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn transfer_workflow_owner(
        &self,
        _workflow_id: WorkflowId,
        _owner: Owner,
    ) -> Result<bool> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn transfer_generic_string_object_owner(
        &self,
        _workflow_id: GenericStringObjectId,
        _owner: Owner,
    ) -> Result<bool> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn trash_object(&self, _id: ServerId) -> Result<bool> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn untrash_object(&self, _id: ServerId) -> Result<ObjectMetadataUpdateResult> {
        Ok(ObjectMetadataUpdateResult::Failure)
    }

    async fn delete_object(&self, _id: ServerId) -> Result<ObjectDeleteResult> {
        Ok(ObjectDeleteResult::Failure)
    }

    async fn empty_trash(&self, _owner: Owner) -> Result<ObjectDeleteResult> {
        Ok(ObjectDeleteResult::Failure)
    }

    async fn move_object(
        &self,
        _id: ServerId,
        _folder_id: Option<FolderId>,
        _owner: Owner,
        _object_type: ObjectType,
    ) -> Result<bool> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn record_object_action(
        &self,
        _id: ServerId,
        _action_type: ObjectActionType,
        _timestamp: DateTime<Utc>,
        _data: Option<String>,
    ) -> Result<ObjectActionHistory> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn leave_object(&self, _id: ServerId) -> Result<ObjectDeleteResult> {
        Ok(ObjectDeleteResult::Failure)
    }

    async fn set_object_link_permissions(
        &self,
        _object_id: ServerId,
        _access_level: SharingAccessLevel,
    ) -> Result<ObjectPermissionUpdateResult> {
        Ok(ObjectPermissionUpdateResult::Failure)
    }

    async fn remove_object_link_permissions(
        &self,
        _object_id: ServerId,
    ) -> Result<ObjectPermissionUpdateResult> {
        Ok(ObjectPermissionUpdateResult::Failure)
    }

    async fn add_object_guests(
        &self,
        _object_id: ServerId,
        _guest_emails: Vec<String>,
        _access_level: AccessLevel,
    ) -> Result<ObjectPermissionsUpdateData> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn update_object_guests(
        &self,
        _object_id: ServerId,
        _guest_emails: Vec<String>,
        _access_level: AccessLevel,
    ) -> Result<ServerPermissions> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn remove_object_guest(
        &self,
        _object_id: ServerId,
        _guest: GuestIdentifier,
    ) -> Result<ServerPermissions> {
        Err(anyhow!(LOCAL_ONLY_ERR))
    }

    async fn fetch_environment_last_task_run_timestamps(
        &self,
    ) -> Result<HashMap<String, DateTime<Utc>>> {
        Ok(HashMap::new())
    }
}
