//! Local-first multi-CLI Agent Cockpit core.
//!
//! Provides zero-cloud Git worktree isolation, extensible local CLI agent
//! registration (built-in + user TOML), universal PTY status heuristics,
//! and prioritized multi-agent session state management.

pub mod cockpit;
pub mod heuristics;
pub mod registry;
pub mod worktree;

pub use cockpit::{
    BlockedReason, CockpitFilter, CockpitProjectGroup, CockpitSession, CockpitSessionStatus,
    CockpitStore, CockpitSummary, SubagentInfo,
};
pub use heuristics::{DetectedOutputState, classify_output_lines};
pub use registry::{
    CliAgentRegistry, CliAgentSpec, default_cli_agents_config_path, ensure_sample_config_file,
};
pub use worktree::{
    WorktreeInfo, create_worktree, default_worktree_path, discover_common_repo_root,
    discover_repo_root, list_worktrees, parse_worktree_porcelain, remove_worktree,
    sanitize_branch_dir_name,
};
