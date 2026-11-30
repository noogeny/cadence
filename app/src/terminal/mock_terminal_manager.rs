use std::any::Any;
use std::sync::Arc;

use parking_lot::FairMutex;
use pathfinder_geometry::vector::Vector2F;
use warpui::{AppContext, ModelHandle, SingletonEntity, ViewHandle, WindowId};

use super::event_listener::ChannelEventListener;
use super::model::session::Sessions;
use super::model_events::ModelEventDispatcher;
use super::terminal_manager::BlockSpacing;
use super::{ShellLaunchState, TerminalManager, TerminalModel, TerminalView};


use crate::context_chips::prompt_type::PromptType;
use crate::pane_group::TerminalViewResources;


pub struct MockTerminalManager {
    model: Arc<FairMutex<TerminalModel>>,
    view: ViewHandle<TerminalView>,
}
pub struct MockTerminalManagerInit {
    pub(crate) manager: ModelHandle<Box<dyn TerminalManager>>,
    pub(crate) view: ViewHandle<TerminalView>,
}

impl MockTerminalManager {
}

impl TerminalManager for MockTerminalManager {
    fn model(&self) -> Arc<FairMutex<TerminalModel>> {
        self.model.clone()
    }

    fn on_view_detached(
        &self,
        _detach_type: crate::pane_group::pane::DetachType,
        app: &mut AppContext,
    ) {
        // If this is a conversation transcript viewer, unregister the ambient session.
        if self.model.lock().is_conversation_transcript_viewer() {
            let terminal_view_id = self.view.id();
        }
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

#[cfg(test)]
mod testing {
    use warpui::platform::WindowStyle;
    use warpui::{App, Element, SingletonEntity};

    use super::*;
    use crate::server::server_api::ServerApiProvider;
    use crate::terminal::ShellLaunchState;
    use crate::terminal::shell::{ShellName, ShellType};

    struct TerminalRootView {
        terminal_view: ViewHandle<TerminalView>,
    }

    impl warpui::Entity for TerminalRootView {
        type Event = ();
    }

    impl warpui::View for TerminalRootView {
        fn ui_name() -> &'static str {
            "TerminalRootView"
        }

        fn render(&self, _app: &warpui::AppContext) -> Box<dyn warpui::Element> {
            warpui::elements::ChildView::new(&self.terminal_view).finish()
        }
    }

    impl warpui::TypedActionView for TerminalRootView {
        type Action = ();
    }

    impl MockTerminalManager {
        pub fn create_new_terminal_view_window_for_test(
            app: &mut App,
            restored_blocks: Option<&[SerializedBlockListItem]>,
        ) -> ViewHandle<TerminalView> {
            let server_api = app.read(|ctx| ServerApiProvider::as_ref(ctx).get());
            let tips_model = app.add_model(|_| Default::default());

            let (window_id, _) = app.add_window(WindowStyle::NotStealFocus, |ctx| {
                let resources = TerminalViewResources {
                    tips_completed: tips_model,
                    server_api,
                    model_event_sender: None,
                };
                let terminal_init = MockTerminalManager::create_model(
                    ShellLaunchState::ShellSpawned {
                        available_shell: None,
                        display_name: ShellName::blank(),
                        shell_type: ShellType::Zsh,
                    },
                    resources,
                    restored_blocks.map(|blocks| blocks.to_vec()).as_ref(),
                    None,
                    Vector2F::new(7., 10.5),
                    ctx.window_id(),
                    ctx,
                );
                let terminal_view = terminal_init.view;

                TerminalRootView { terminal_view }
            });

            app.views_of_type::<TerminalView>(window_id)
                .expect("just created window")
                .first()
                .expect("window should have a TerminalView")
                .clone()
        }
    }
}
