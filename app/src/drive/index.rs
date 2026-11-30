use warpui::AppContext;

pub fn init(_app: &mut AppContext) {}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveIndexVariant {
    MainIndex,
    Trash,
}
