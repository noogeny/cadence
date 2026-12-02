use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use anyhow::{Context, Result};
use futures::channel::oneshot::{self, Receiver};
use futures::stream::AbortHandle;
use warp_errors::{report_error, report_if_error};
use warpui::r#async::{Spawnable, Timer};
use warpui::{Entity, ModelContext, ModelHandle, RequestState, SingletonEntity};

use super::team_tester::{TeamTesterStatus, TeamTesterStatusEvent};
use super::user_workspaces::{
    UserWorkspaces, WorkspacesMetadataResponse, WorkspacesMetadataWithPricing,
};
use super::workspace::WorkspaceUid;

use crate::auth::AuthStateProvider;
use crate::network::{NetworkStatus, NetworkStatusEvent, NetworkStatusKind};
use crate::persistence::ModelEvent;
use crate::server::retry_strategies::{OUT_OF_BAND_REQUEST_RETRY_STRATEGY, with_retry};
use crate::server::server_api::team::TeamClient;

pub enum TeamUpdateManagerEvent {}

#[derive(Clone, Copy)]
pub(crate) enum WorkspaceMetadataRetryPolicy {
    OutOfBand,
}

/// TeamUpdateManager is a singleton model responsible for communicating with the server and local
/// database regarding teams' metadata.
/// It emits events that are later processed by UserWorkspaces model (which is an in-memory store for
/// the workspace metadata).
/// TeamUpdateManager is used when sending a team-related request to the server and processing the
/// response, but also controls the periodic polling from the server (also controlled by calling
/// `force_refresh` method).
pub struct TeamUpdateManager {
    team_client: Arc<dyn TeamClient>,
    model_event_sender: Option<SyncSender<ModelEvent>>,
    should_poll_for_workspace_metadata_updates: bool,

    /// The abort handle for the timer that waits a fixed duration
    /// before making an outbound request for workspace metadata, if any.
    next_poll_abort_handle: Option<AbortHandle>,

    /// The abort handle for the in flight request of workspace metadata,
    /// if any.
    in_flight_request_abort_handle: Option<AbortHandle>,
}

impl TeamUpdateManager {
    pub fn new(
        team_client: Arc<dyn TeamClient>,
        model_event_sender: Option<SyncSender<ModelEvent>>,
        ctx: &mut ModelContext<Self>,
    ) -> Self {
        let network_status = NetworkStatus::handle(ctx);
        ctx.subscribe_to_model(&network_status, Self::handle_network_status_changed);

        let team_tester_status = TeamTesterStatus::handle(ctx);
        ctx.subscribe_to_model(&team_tester_status, Self::handle_team_tester_status_changed);

        Self {
            team_client,
            model_event_sender,
            should_poll_for_workspace_metadata_updates: false,
            next_poll_abort_handle: None,
            in_flight_request_abort_handle: None,
        }
    }

    fn handle_network_status_changed(
        &mut self,
        _: ModelHandle<NetworkStatus>,
        network_status: &NetworkStatusEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        match network_status {
            NetworkStatusEvent::NetworkStatusChanged { new_status } => match new_status {
                NetworkStatusKind::Online => {
                    // TODO: this will cause us to reset our polling very frequently
                    // if the client's network conn is repeatedly flipping between on and off.
                    self.start_polling_for_workspace_metadata_updates(ctx);
                }
                NetworkStatusKind::Offline => self.stop_polling_for_workspace_metadata_updates(),
            },
        }
    }

    fn handle_team_tester_status_changed(
        &mut self,
        _: ModelHandle<TeamTesterStatus>,
        event: &TeamTesterStatusEvent,
        ctx: &mut ModelContext<Self>,
    ) {
        let TeamTesterStatusEvent::InitiateDataPollers { force_refresh } = event;
        if *force_refresh {
            std::mem::drop(self.refresh_workspace_metadata(ctx));
        }

        self.start_polling_for_workspace_metadata_updates(ctx);
    }

    #[cfg(test)]
    pub fn mock(ctx: &mut ModelContext<Self>) -> Self {
        use crate::server::server_api::team::MockTeamClient;

        // This mock API is used in test contexts where we don't care which teams the user is on.
        // Since the mocked `TeamClient` is inaccessible to tests, stub the metadata polling to
        // avoid noisy `No matching expectation found` errors.
        let mut team_client = MockTeamClient::new();
        team_client.expect_workspaces_metadata().returning(|| {
            Ok(WorkspacesMetadataWithPricing {
                metadata: WorkspacesMetadataResponse {
                    workspaces: vec![],
                    joinable_teams: vec![],
                    experiments: None,
                    user_tier: Default::default(),
                },
                pricing_info: None,
            })
        });

        Self::new(Arc::new(team_client), Default::default(), ctx)
    }

    /// Starts a periodic poll for workspace metadata changes, if there isn't already
    /// an existing poll queued up.
    pub fn start_polling_for_workspace_metadata_updates(&mut self, _ctx: &mut ModelContext<Self>) {
        // Local-only mode: cloud workspace metadata polling is permanently disabled.
    }

    pub fn stop_polling_for_workspace_metadata_updates(&mut self) {
        self.should_poll_for_workspace_metadata_updates = false;
        self.abort_existing_poll();
    }

    /// Out-of-band (from the regular poll) refresh of workspace metadata.
    /// Returns a oneshot Receiver that resolves with the final refresh result.
    pub fn refresh_workspace_metadata(
        &mut self,
        ctx: &mut ModelContext<Self>,
    ) -> Receiver<Result<()>> {
        // Skip the refresh when logged out to avoid noisy auth errors.
        if !AuthStateProvider::as_ref(ctx).get().is_logged_in() {
            let (tx, rx) = oneshot::channel::<Result<()>>();
            let _ = tx.send(Ok(()));
            return rx;
        }

        let (tx, rx) = oneshot::channel::<Result<()>>();
        let refresh = self
            .refresh_workspace_metadata_with_retry(WorkspaceMetadataRetryPolicy::OutOfBand, ctx);
        ctx.spawn(refresh, move |_, result, _| {
            let _ = tx.send(result);
        });
        rx
    }

    pub(crate) fn refresh_workspace_metadata_with_retry(
        &mut self,
        retry_policy: WorkspaceMetadataRetryPolicy,
        ctx: &mut ModelContext<Self>,
    ) -> impl Spawnable<Output = Result<()>> + use<> {
        let team_client = AuthStateProvider::as_ref(ctx)
            .get()
            .is_logged_in()
            .then(|| self.team_client.clone());
        let foreground = ctx.spawner();

        async move {
            let Some(team_client) = team_client else {
                return Ok(());
            };
            let mut retry_option = OUT_OF_BAND_REQUEST_RETRY_STRATEGY;
            let refresh = with_retry(
                "Workspace metadata",
                || team_client.workspaces_metadata(),
                // The workload token may be rejected until the execution claim is committed.
                |_| true,
                |delay| async move {
                    match retry_policy {
                        WorkspaceMetadataRetryPolicy::OutOfBand => {
                            Timer::after(delay).await;
                        }
                    }
                },
                |_| match retry_policy {
                    WorkspaceMetadataRetryPolicy::OutOfBand => {
                        if retry_option.remaining_retries() == 0 {
                            return None;
                        }
                        let delay = retry_option.duration();
                        retry_option.advance();
                        Some(delay)
                    }
                },
            );
            let response = match retry_policy {
                WorkspaceMetadataRetryPolicy::OutOfBand => refresh.await,
            };

            foreground
                .spawn(move |manager, ctx| {
                    manager
                        .handle_workspace_metadata_with_request_state(
                            match response {
                                Ok(response) => RequestState::RequestSucceeded(response),
                                Err(error) => RequestState::RequestFailed(error),
                            },
                            ctx,
                        )
                        .expect("Metadata refresh has a terminal result")
                })
                .await
                .context("Team metadata refresh was canceled")?
        }
    }

    fn abort_existing_poll(&mut self) {
        if let Some(abort_handle) = self.in_flight_request_abort_handle.take() {
            abort_handle.abort();
        }

        if let Some(abort_handle) = self.next_poll_abort_handle.take() {
            abort_handle.abort();
        }
    }

    fn save_to_db(&self, events: impl IntoIterator<Item = ModelEvent>) {
        let model_event_sender = self.model_event_sender.clone();
        if let Some(model_event_sender) = &model_event_sender {
            for event in events {
                report_if_error!(
                    model_event_sender
                        .send(event)
                        .context("Unable to save teams metadata to sqlite")
                );
            }
        }
    }

    fn handle_workspace_metadata_with_request_state(
        &mut self,
        request_state: RequestState<WorkspacesMetadataWithPricing>,
        ctx: &mut ModelContext<Self>,
    ) -> Option<Result<()>> {
        match request_state {
            RequestState::RequestSucceeded(response) => {
                let _ = &response.pricing_info;

                // Right now, this function is coupled with how we handle leaving a team.
                // TODO(zheng) refactor so we can separate these two cases and have clearer logic.
                self.on_workspaces_updated(Ok(response.metadata), ctx);
                Some(Ok(()))
            }
            RequestState::RequestFailedRetryPending(err) => {
                log::info!(
                    "get_workspaces_metadata_for_user: request failed with error {err:#}. Trying again."
                );
                None
            }
            RequestState::RequestFailed(err) => {
                log::info!(
                    "get_workspaces_metadata_for_user: request failed with error {err:#}. Retries exhausted."
                );
                Some(Err(err))
            }
        }
    }

    fn on_workspaces_updated(
        &mut self,
        result: Result<WorkspacesMetadataResponse>,
        ctx: &mut ModelContext<Self>,
    ) {
        match result {
            Ok(user_workspaces_access) => {
                let workspaces = user_workspaces_access.workspaces;
                let joinable_teams = user_workspaces_access.joinable_teams;
                let user_tier = user_workspaces_access.user_tier;

                UserWorkspaces::handle(ctx).update(ctx, |user_workspaces, ctx| {
                    user_workspaces.set_user_tier(user_tier);
                    user_workspaces.update_workspaces(workspaces.clone(), ctx);
                    user_workspaces.update_joinable_teams(joinable_teams.clone(), ctx);
                });

                // Check if the current workspace is still in the list of workspaces.
                // If it's not, then set the current workspace to the first workspace in the list.
                if let Some(current_workspace) = UserWorkspaces::as_ref(ctx).current_workspace() {
                    if !workspaces.iter().any(|w| w.uid == current_workspace.uid)
                        && let Some(workspace_uid) = workspaces.first().map(|w| w.uid)
                    {
                        self.set_current_workspace_uid(workspace_uid, ctx);
                    };
                } else if let Some(workspace_uid) = workspaces.first().map(|w| w.uid) {
                    self.set_current_workspace_uid(workspace_uid, ctx);
                }

                // Update sqlite
                self.save_to_db([ModelEvent::UpsertWorkspaces { workspaces }]);
            }
            Err(e) => {
                report_error!(e);
            }
        }
    }

    pub fn set_current_workspace_uid(
        &mut self,
        workspace_uid: WorkspaceUid,
        ctx: &mut ModelContext<Self>,
    ) {
        UserWorkspaces::handle(ctx).update(ctx, |user_workspaces, ctx| {
            user_workspaces.set_current_workspace_uid(workspace_uid, ctx);
        });

        // Update sqlite
        self.save_to_db([ModelEvent::SetCurrentWorkspace { workspace_uid }]);
    }
}

impl Entity for TeamUpdateManager {
    type Event = TeamUpdateManagerEvent;
}

impl SingletonEntity for TeamUpdateManager {}

#[cfg(test)]
#[path = "update_manager_tests.rs"]
mod tests;
