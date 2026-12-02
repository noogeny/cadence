pub(crate) mod core;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillManagerEvent {
    SkillsChanged { home_skills_changed: bool },
}

pub use self::core::SkillDescriptor;

mod skill_utils;

mod resolve_skill_spec;

mod skill_manager;
pub use skill_manager::SkillManager;
pub(crate) use skill_manager::{
    REMOTE_CONTEXT_MAX_BATCH_BYTES, REMOTE_CONTEXT_MAX_FILE_BYTES, read_remote_text_file_contents,
};
