use std::sync::Arc;

use anyhow::Result;
use warp_util::standardized_path::StandardizedPath;

use crate::server::server_api::ai::{AIClient, InitialSnapshotToken};

pub(crate) async fn gather_and_upload_handoff_snapshot(
    _paths: Vec<StandardizedPath>,
    _ai_client: Arc<dyn AIClient>,
    _http: &http_client::Client,
) -> Result<Option<InitialSnapshotToken>> {
    anyhow::bail!("Cloud handoff snapshot removed in local-only Cadence")
}
