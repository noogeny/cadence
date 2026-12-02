use warpui::{Entity, SingletonEntity};

/// The process environment at the start of application initialization.
pub struct InitialProcessEnvironment {}

impl InitialProcessEnvironment {
    pub fn capture() -> Self {
        Self {}
    }
}

impl Entity for InitialProcessEnvironment {
    type Event = ();
}

impl SingletonEntity for InitialProcessEnvironment {}
