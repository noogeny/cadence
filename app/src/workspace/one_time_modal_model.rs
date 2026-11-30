use std::future::Future;

use warpui::{AppContext, Entity, ModelContext, SingletonEntity, WindowId};

use super::view::feature_intro_modal::FeatureIntroId;

/// Minimal local-only stub for `OneTimeModalModel`.
/// All cloud launch/migration/upsell modals have been physically removed.
pub struct OneTimeModalModel {
    active_feature_intro: Option<FeatureIntroId>,
    target_window_id: Option<WindowId>,
}

impl OneTimeModalModel {
    pub fn new(_ctx: &mut ModelContext<Self>) -> Self {
        Self {
            active_feature_intro: None,
            target_window_id: None,
        }
    }

    pub fn on_log_out(&mut self) {}

    pub fn is_oz_launch_modal_open(&self) -> bool {
        false
    }

    pub fn target_window_id(&self) -> Option<WindowId> {
        self.target_window_id
    }

    pub fn mark_oz_launch_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn is_openwarp_launch_modal_open(&self) -> bool {
        false
    }

    pub fn mark_openwarp_launch_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn is_orchestration_launch_modal_open(&self) -> bool {
        false
    }

    pub fn mark_orchestration_launch_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn is_agent_cli_launch_modal_open(&self) -> bool {
        false
    }

    pub fn mark_agent_cli_launch_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn active_feature_intro(&self) -> Option<FeatureIntroId> {
        self.active_feature_intro
    }

    pub fn mark_feature_intro_dismissed(&mut self, ctx: &mut ModelContext<Self>) {
        self.active_feature_intro = None;
        ctx.notify();
    }

    pub fn force_open_feature_intro(&mut self, id: FeatureIntroId, ctx: &mut ModelContext<Self>) {
        self.active_feature_intro = Some(id);
        ctx.notify();
    }

    pub fn is_auto_handoff_sleep_modal_open(&self) -> bool {
        false
    }

    pub fn mark_auto_handoff_sleep_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn check_and_trigger_auto_handoff_sleep_modal(
        &mut self,
        _window_id: Option<WindowId>,
        _ctx: &mut ModelContext<Self>,
    ) -> bool {
        false
    }

    pub fn wait_until_auto_handoff_sleep_modal_closed(&self) -> impl Future<Output = ()> + use<> {
        std::future::ready(())
    }

    pub fn is_hoa_onboarding_open(&self) -> bool {
        false
    }

    pub fn mark_hoa_onboarding_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn is_any_modal_open(&self) -> bool {
        false
    }

    pub fn is_chatgpt_plan_modal_open(&self) -> bool {
        false
    }

    pub fn mark_chatgpt_plan_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn force_open_chatgpt_plan_modal(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn set_onboarding_tutorial_active(&mut self, _active: bool, _ctx: &mut ModelContext<Self>) {
    }

    pub fn on_workspace_shown(&mut self, window_id: WindowId, _ctx: &mut ModelContext<Self>) {
        if self.target_window_id.is_none() {
            self.target_window_id = Some(window_id);
        }
    }

    pub fn force_open_oz_launch_modal(&mut self, _ctx: &mut ModelContext<Self>) {}
    pub fn force_open_openwarp_launch_modal(&mut self, _ctx: &mut ModelContext<Self>) {}
    pub fn force_open_orchestration_launch_modal(&mut self, _ctx: &mut ModelContext<Self>) {}
    pub fn force_open_agent_cli_launch_modal(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn update_target_window_id(&mut self, window_id: WindowId, _ctx: &mut ModelContext<Self>) {
        self.target_window_id = Some(window_id);
    }

    pub fn is_free_ai_removal_modal_open(&self) -> bool {
        false
    }

    pub fn mark_free_ai_removal_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}
    pub fn force_open_free_ai_removal_modal(&mut self, _ctx: &mut ModelContext<Self>) {}

    pub fn is_build_plan_migration_modal_open(&self) -> bool {
        false
    }

    pub fn mark_build_plan_migration_modal_dismissed(&mut self, _ctx: &mut ModelContext<Self>) {}
    pub fn force_open_build_plan_migration_modal(&mut self, _ctx: &mut ModelContext<Self>) {}
}

pub fn mark_free_ai_removal_notice_seen(_app: &mut AppContext) {}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OneTimeModalEvent {
    VisibilityChanged { is_open: bool },
}

impl Entity for OneTimeModalModel {
    type Event = OneTimeModalEvent;
}

impl SingletonEntity for OneTimeModalModel {}
