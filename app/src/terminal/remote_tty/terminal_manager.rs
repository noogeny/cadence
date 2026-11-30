use std::any::Any;
use std::sync::Arc;
use std::sync::mpsc::SyncSender;

use async_channel::{Receiver, Sender, TrySendError};
use parking_lot::FairMutex;
use pathfinder_geometry::vector::Vector2F;
use warpui::{AppContext, ModelHandle, ViewHandle, WindowId};


use crate::context_chips::prompt_type::PromptType;
use crate::pane_group::TerminalViewResources;
use crate::persistence::ModelEvent;
use crate::terminal::event_listener::ChannelEventListener;
use crate::terminal::model::session::Sessions;
use crate::terminal::model_events::ModelEventDispatcher;
use crate::terminal::remote_tty::event_loop::EventLoop;
use crate::terminal::shell::{ShellName, ShellType};
use crate::terminal::terminal_manager::BlockSpacing;
use crate::terminal::writeable_pty::pty_controller::{EventLoopSendError, EventLoopSender};
use crate::terminal::writeable_pty::terminal_manager_util::{
    init_pty_controller_model, wire_up_pty_controller_with_surface,
};
use crate::terminal::writeable_pty::{self, Message};
use crate::terminal::{
    ShellLaunchState, SizeInfo, TerminalManager as TerminalManagerTrait, TerminalModel,
    TerminalView, terminal_manager,
};

type PtyController = writeable_pty::PtyController<Sender<Message>>;

pub struct TerminalManager {
    model: Arc<FairMutex<TerminalModel>>,

    // Store a reference to the PTYController and EventLoop so the UI framework doesn't end up
    // deallocating them because there are no strong references to the models.
    _pty_controller: ModelHandle<PtyController>,

    _event_loop: ModelHandle<EventLoop>,

    _view: ViewHandle<TerminalView>,
}
#[cfg_attr(not(feature = "remote_tty"), allow(dead_code))]
pub struct TerminalManagerInit {
    pub(crate) manager: ModelHandle<Box<dyn TerminalManagerTrait>>,
    pub(crate) view: ViewHandle<TerminalView>,
}

impl TerminalManager {

    fn create_and_start_event_loop(
        terminal_model: Arc<FairMutex<TerminalModel>>,
        channel_event_listener: ChannelEventListener,
        message_receiver: Receiver<Message>,
        size_info: SizeInfo,
        ctx: &mut AppContext,
    ) -> ModelHandle<EventLoop> {
        ctx.add_model(|ctx| {
            EventLoop::start(
                terminal_model,
                message_receiver,
                channel_event_listener,
                size_info,
                ctx,
            )
        })
    }
}

impl super::super::TerminalManager for TerminalManager {
    fn model(&self) -> Arc<FairMutex<TerminalModel>> {
        self.model.clone()
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

impl EventLoopSender for Sender<Message> {
    fn send(&self, message: Message) -> Result<(), EventLoopSendError> {
        self.try_send(message).map_err(|err| match err {
            TrySendError::Closed(_) => EventLoopSendError::Disconnected,
            TrySendError::Full(_) => EventLoopSendError::Other(err.into()),
        })
    }
}
