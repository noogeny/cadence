//! Local data models (execution profiles, MCP servers, preferences, etc.) shared across crates.

pub mod ai_execution_profile;
pub mod ai_fact;
pub mod cloud_agent_config;
pub mod cloud_environment;
pub mod json_model;
pub mod mcp;
pub mod preference;
pub mod scheduled_ambient_agent;
pub mod user_profile;

pub use ai_execution_profile::*;
pub use ai_fact::*;
pub use cloud_agent_config::*;
pub use cloud_environment::*;
pub use json_model::*;
pub use mcp::*;
pub use preference::*;
pub use scheduled_ambient_agent::*;
pub use user_profile::*;
