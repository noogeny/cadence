use futures::FutureExt;
use futures::future::BoxFuture;
use warpui::{Entity, EntityId, ModelContext, ModelHandle};

use super::{ActionExecution, AnyActionExecution, ExecuteActionInput, PreprocessActionInput};
use crate::terminal::model::session::active_session::ActiveSession;
use crate::workspaces::user_workspaces::TeamContext;

pub struct UploadArtifactExecutor {
    _active_session: ModelHandle<ActiveSession>,
    _terminal_view_id: EntityId,
}

impl UploadArtifactExecutor {
    pub fn new(active_session: ModelHandle<ActiveSession>, terminal_view_id: EntityId) -> Self {
        Self {
            _active_session: active_session,
            _terminal_view_id: terminal_view_id,
        }
    }

    pub(super) fn should_autoexecute(
        &self,
        _input: ExecuteActionInput,
        _scope: &TeamContext<'_>,
        _ctx: &ModelContext<Self>,
    ) -> bool {
        false
    }

    pub(super) fn execute(
        &mut self,
        _input: ExecuteActionInput,
        _ctx: &mut ModelContext<Self>,
    ) -> AnyActionExecution {
        ActionExecution::<()>::InvalidAction.into()
    }

    pub(super) fn preprocess_action(
        &mut self,
        _input: PreprocessActionInput,
        _ctx: &mut ModelContext<Self>,
    ) -> BoxFuture<'static, ()> {
        async {}.boxed()
    }
}

impl Entity for UploadArtifactExecutor {
    type Event = ();
}
