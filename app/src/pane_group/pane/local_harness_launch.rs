use std::collections::HashMap;
use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::Arc;

use crate::ai::ambient_agents::AmbientAgentTaskId;
use crate::server::server_api::ai::AIClient;
use crate::server::team_scope::RequestTeamScope;
use crate::terminal::shell::ShellType;

#[derive(Clone)]
pub(super) struct PreparedLocalHarnessLaunch {
    pub command: String,
    pub env_vars: HashMap<OsString, OsString>,
    pub run_id: String,
    pub task_id: AmbientAgentTaskId,
}

#[allow(clippy::too_many_arguments)]
pub(super) async fn prepare_local_harness_child_launch(
    _prompt: String,
    _harness_type: String,
    _model_id: Option<String>,
    _parent_run_id: Option<String>,
    _agent_name: Option<String>,
    _metadata: HashMap<String, String>,
    _shell_type: Option<ShellType>,
    _startup_directory: Option<PathBuf>,
    _ai_client: Arc<dyn AIClient>,
    _team_scope: RequestTeamScope,
) -> Result<PreparedLocalHarnessLaunch, String> {
    Err("Cloud harness orchestration removed in local-only Cadence.".to_string())
}
