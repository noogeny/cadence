use tracing::subscriber;

pub fn init() -> anyhow::Result<Initialization> {
    let _ = subscriber::set_global_default(subscriber::NoSubscriber::new());
    Ok(Initialization::default())
}

#[derive(Default)]
pub struct Initialization;

impl Initialization {
    pub fn log_initialization_warning(&mut self) {}
    pub fn shutdown(&mut self) {}
}
