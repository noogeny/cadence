use warpui::Element;
use warpui::elements::MouseStateHandle;

use super::CloudObjectTypeAndId;
use crate::appearance::Appearance;
use crate::cloud_object::Space;
use crate::themes::theme::Fill;

pub trait WarpDriveItem {
    fn display_name(&self) -> Option<String> {
        None
    }

    fn icon(&self, _appearance: &Appearance, _color: Option<Fill>) -> Option<Box<dyn Element>> {
        None
    }

    fn sync_status_icon(
        &self,
        _sync_queue_is_dequeueing: bool,
        _hover_state: MouseStateHandle,
        _appearance: &Appearance,
    ) -> Option<Box<dyn Element>> {
        None
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Copy)]
pub enum WarpDriveItemId {
    AIFactCollection,
    MCPServerCollection,
    Object(CloudObjectTypeAndId),
    Space(Space),
    Trash,
}

impl WarpDriveItemId {
    pub fn drive_row_position_id(&self) -> String {
        match self {
            Self::AIFactCollection => "AI_fact_collection".to_string(),
            Self::MCPServerCollection => "MCP_server_collection".to_string(),
            Self::Object(object_id) => object_id.drive_row_position_id(),
            Self::Space(space) => format!("Space_{space:?}"),
            Self::Trash => "Trash".to_string(),
        }
    }
}
