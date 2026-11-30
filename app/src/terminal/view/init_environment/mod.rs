pub mod mode_selector;

use warpui::elements::{
    ChildView, Container, CornerRadius, CrossAxisAlignment, Flex, MouseStateHandle, ParentElement,
    Radius, Text,
};
use warpui::{
    AppContext, Element, Entity, SingletonEntity, TypedActionView, View, ViewContext, ViewHandle,
};






use crate::appearance::Appearance;

const EXPLANATION_TEXT: &str = "Would you like to create an environment for this project so you can run cloud agents in it? The agent will guide you through choosing GitHub repos, configuring a Docker image, and specifying startup commands.";
const NO_REPOS_HELP_TEXT: &str = "If you want to create an environment with repos, rerun this command and pass in file paths or GitHub links as arguments, e.g. \"/create-environment <filepath> <GitHub URL>\".";

#[derive(Debug, Clone)]
pub enum InitEnvironmentBlockAction {
    StartSetup,
    Skip,
}

#[derive(Debug)]
pub enum InitEnvironmentBlockEvent {
    StartSetup(Vec<String>, bool),
}

enum SetupState {
    Pending {
        
    },
    Skipped,
}

pub struct InitEnvironmentBlock {
    setup_state: SetupState,
    repos: Vec<String>,
    use_current_dir: bool,
}

impl InitEnvironmentBlock {
    pub fn try_steal_focus(&self, ctx: &mut ViewContext<Self>) {
        if let SetupState::Pending { action_view } = &self.setup_state {
            ctx.focus(action_view);
        }
    }

    pub fn completed(&self) -> bool {
        matches!(self.setup_state, SetupState::Skipped)
    }

    pub fn handle_ctrl_c(&mut self, ctx: &mut ViewContext<Self>) {
        if self.completed() {
            return;
        }

        // Cancel the active action by transitioning to Skipped state
        if matches!(self.setup_state, SetupState::Pending { .. }) {
            self.setup_state = SetupState::Skipped;
            ctx.notify();
        }
    }

    pub fn new(
        label: String,
        repos: Vec<String>,
        use_current_dir: bool,
        ctx: &mut ViewContext<Self>,
    ) -> Self {


        Self {
            setup_state: SetupState::Pending { action_view },
            repos,
            use_current_dir,
        }
    }

}

impl Entity for InitEnvironmentBlock {
    type Event = InitEnvironmentBlockEvent;
}

impl View for InitEnvironmentBlock {
    fn ui_name() -> &'static str {
        "InitEnvironmentBlock"
    }

    fn render(&self, app: &AppContext) -> Box<dyn Element> {
        let appearance = Appearance::as_ref(app);

        let rendered_step = match &self.setup_state {
            SetupState::Pending { action_view } => self.render_pending_step(action_view, app),
            SetupState::Skipped => RenderableAction::new("Environment setup cancelled", app)
                .with_icon(cancelled_icon(appearance).finish())
                .with_content_item_spacing()
                .render(app)
                .finish(),
        };
        Container::new(rendered_step).with_padding_top(16.).finish()
    }
}

impl TypedActionView for InitEnvironmentBlock {
    type Action = InitEnvironmentBlockAction;

    fn handle_action(&mut self, action: &Self::Action, ctx: &mut ViewContext<Self>) {
        match action {
            InitEnvironmentBlockAction::StartSetup => {
                ctx.emit(InitEnvironmentBlockEvent::StartSetup(
                    self.repos.clone(),
                    self.use_current_dir,
                ));
                ctx.notify();
            }
            InitEnvironmentBlockAction::Skip => {
                self.setup_state = SetupState::Skipped;
                ctx.notify();
            }
        }
    }
}
