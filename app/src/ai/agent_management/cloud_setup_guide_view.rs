#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub enum SetupGuideDocs {
    Main,
    Environment,
    Integration,
}
