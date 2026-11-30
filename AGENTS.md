# AGENTS.md

This file provides guidance when working with code in this repository.

## Development Commands

### Build and Run
- `./script/run-cadence` (or `cargo run -p warp --bin cadence --features gui`) - Build and run the GUI app (wgpu renderer)
- `./script/run-cadence --release` - Release build
- `./script/install-cadence-app [--clean]` - Build a Release `Cadence.app` and install it to `/Applications`

Cadence is local-only: there is no Warp server, login, or cloud backend to connect to.

### Testing
- `cargo nextest run -p local_agent_cockpit` - Cockpit core (registry, heuristics, worktrees, session store)
- `cargo nextest run -p <package>` - Run tests for an individual package
- `cargo nextest run --no-fail-fast --workspace` - Run all tests
- `cargo test --doc` - Run doc tests

### Linting and Formatting
- `./script/presubmit` - Run the full local presubmit only when explicitly requested
- `./script/format` - Format code
- `cargo clippy -p <package> --all-targets --tests -- -D warnings` - Run targeted Clippy
- `./script/run-clang-format.py -r --extensions 'c,h,cpp,m' ./crates/warpui/src/ ./app/src/` - Check C/C++/Obj-C formatting (`-i` to format in place)
- `find . -name "*.wgsl" -exec wgslfmt --check {} +` - Check WGSL shader formatting (drop `--check` to format)

### Implementation Validation Order
Optimize for fast delivery.

1. While editing, run only the smallest targeted `cargo check` or `cargo nextest` command that gives useful feedback.
2. Once the code and self-review are complete, run the relevant tests and fix the code until they pass.
3. Run the relevant Clippy and other lint checks and fix their findings.
4. Run every applicable mutating formatter once, after all other code changes are complete.

Run the full presubmit only when explicitly required.

### Platform Setup
- `./script/bootstrap` - Platform-specific setup (pass `--skip-common-skills` to skip shared agent skill install)
- `./script/install_cargo_build_deps` / `./script/install_cargo_test_deps` - Install Cargo build/test dependencies

## Architecture Overview

Cadence is a local-only fork of the Warp terminal: a GPU-rendered Rust terminal plus a multi-CLI
Agent Cockpit for running Claude Code, Codex, Gemini, Antigravity (agy) and other CLI agents
side-by-side in isolated Git worktrees. Warp's cloud features (auth, GraphQL server, Drive sync,
telemetry, crash reporting, autoupdate) are being removed; there is a single GUI front-end (no TUI).

### Key Components

**Agent Cockpit**:
- `crates/local_agent_cockpit` - UI-free core: CLI agent registry (built-ins plus
  `~/.config/cadence/cli_agents.toml`), PTY output status heuristics, git worktree management, and
  `CockpitStore` (session priority, filtering, project grouping, subagent trees).
- `app/src/cockpit` - `LocalCockpitModel` singleton that feeds CLI agent session events, custom-agent
  PTY output, and plain terminal tabs into `CockpitStore`.
- `app/src/terminal/cli_agent_sessions` - Agent session tracking: per-agent plugins
  (`plugin_manager/`), event listener, and sync from agents' local session files
  (`codex_subagent_sync.rs`, `claude_subagent_sync.rs`, `antigravity_sync.rs`).
- `app/src/workspace/view/left_panel.rs` - Unified sessions sidebar (agents + terminals) and vertical tabs.

**UI framework** (`crates/warpui`, `crates/warpui_core`):
- Entity-Component-Handle pattern: a global `App` object owns all views/models (entities); views hold `ViewHandle<T>` references to other views; `AppContext` provides temporary access to handles during render/events.
- Actions system for event handling.
- `Element`s describe visual layout (Flutter-inspired), rendered on the GPU (WGSL).
- Mouse input uses `MouseStateHandle`: create it once during construction and reference/clone it wherever mouse input is tracked. An inline `MouseStateHandle::default()` while rendering means no mouse interactions work.

**Main app** (`app/`, crate `warp`, binary `cadence`):
- Terminal emulation and shell management (`terminal/`)
- Workspace, tabs, and panes (`workspace/`, `pane_group/`)
- Settings and preferences (`settings/`, `settings_view/`)
- Legacy Warp surfaces still compiled but mostly disabled: `ai/`, `drive/`, `cloud_object/`, `server/`, `auth/`, `notebooks/`, `workflows/`

**Core Libraries**:
- `crates/warp_core/` - Core utilities and platform abstractions
- `crates/warp_terminal/` - Terminal model
- `crates/editor/` - Text editing functionality
- `crates/persistence/` - Diesel ORM with SQLite; migrations in `crates/persistence/migrations/`, schema in `crates/persistence/src/schema.rs`
- `crates/warp_features/` - Feature flags
- Legacy cloud crates pending removal (still depended on by `app/`): `cloud_object_*`, `cloud_objects`, `graphql` / `warp_graphql_schema`, `warp_server_auth`, `warp_server_client`, `websocket`, `warp_web_event_bus`, `warp_harness_usage`. Do not add new uses of them.

### Development Guidelines

**Workspace Structure**:
- Cargo workspace (`crates/*` + `app`); `default-members` lists the crates built by plain `cargo` commands
- Platform-specific code is conditionally compiled

**Coding Style Preferences**:
- Avoid unnecessary type annotations, especially in closure params.
- Avoid using too many Rust path qualifiers and use imports for concision. Place import statements at the top of the file as per convention.
  An exception to this is inside cfg-guarded code branches. In those cases, you can either embed the import into the relevant scope or just use an absolute path for one-offs.
- If a function takes a context parameter (`AppContext`, `ViewContext`, or `ModelContext`), it should be named `ctx` and go last. The one exception is for
  functions that take a closure parameter, in which case the closure should be last.
- Always remove unused parameters completely rather than prefixing them with `_`. Update the function signature and all call sites accordingly.
- Prefer inline format arguments in macros like `println!`, `eprintln!`, and `format!` (for example, `eprintln!("{message}")` instead of `eprintln!("{}", message)`) to satisfy Clippy's `uninlined_format_args` lint.
- Do not pass `Itertools::format` results directly to logging macros (`log::*`, `safe_*`, etc.). `Itertools::format` produces a single-use formatter, while logging implementations may format a message more than once. Use a reusable `String` such as `iter.join(", ")` for logging arguments instead. Direct use in `format!` or `write!` is fine.
- When adding a toggleable setting, also add the matching Command Palette enable/disable entry and any required context flags so the setting is discoverable outside Settings.

**Comments**:
Comments have a cost. They carry a maintenance burden, because they must be kept in sync
with the code they describe. It is tempting to assume that more comments is always better,
but be judicious about when a comment is actually necessary because the code cannot speak
for itself.
- **Minimalist Comments**: Assume the reader is a Senior Software Engineer. Never comment
  to explain WHAT or HOW code works if self-documenting names accomplish that.
- **Strictly "Why" Only**: Reserve inline comments strictly for non-obvious business
  rationale, workarounds for third-party bugs, complex algorithms, unidiomatic code, or
  unexpected edge cases.
- **No Line-by-Line Narrations**: Never add comments restating the syntax (e.g., omit
  `# Initialize array`, `# Loop over users`).
- **Clean Docstrings**: Keep doc comments concise. Document public APIs, arguments, types,
  and returns. Do not narrate the method's internal implementation steps.
- **Single-source of documentation**: For items/members that have a doc comment explaining
  their purpose, you do not need to repeat that explanation anywhere else. A good example
  is a float const specifying an amount of spacing. You may use a doc comment on the
  declaration if necessary, but do not repeat that where the const is *referenced*. Another
  example is function call sites. Function doc comments explain what they do. Do not repeat
  the explanation at the call site.
- **Container docs describe the whole, member docs describe the parts**: A field's, variant's,
  or parameter's own doc comment is where that member gets explained. A container's item-level
  doc comment (struct, enum, trait) describes the item as a whole and must not enumerate or
  re-explain its members. Do not name members in the container's doc comment just to describe
  them, and do not restate in a member's doc comment what the container's doc comment already
  said. Behavior genuinely shared by several members belongs in exactly one place, not both.
- **Don't enumerate function call sites in doc comments**: Function doc comments should
  document their behavior and NOT their callers, e.g. it should never say things like,
  "this is used by [certain callers]" or "this is used when...".
- **No "transformation comments"**: Do not add comments that explain *your edits*. Comments
  only need explain the *current state* of the code. Explanations of edits belong in pull
  request comments instead. You shouldn't add comments with phrases like, "this used to do
  so-and-so".
- Do not remove existing comments when making unrelated changes. Only remove or modify a
  comment if the logic it describes has changed.
- The formatter (`./script/format`) is configured with a `max_width` (max line length) of
  100. Flow (reflow) comment line-wrapping to fill that full width rather than wrapping
  early at a narrower column, so comments span as few lines as possible.

**Terminal Model Locking**:
- Be extremely careful when calling `model.lock()` on the terminal model (`TerminalModel`). Acquiring multiple locks on the same model from different call sites can cause a deadlock, resulting in a UI freeze (beach ball on macOS).
- Before adding a new `model.lock()` call, verify that no caller in the current call stack already holds the lock.
- Prefer passing already-locked model references down the call stack rather than acquiring new locks.
- If you must lock the model, keep the lock scope as short as possible and avoid calling other functions that might also attempt to lock.

**Testing**:
- Use `cargo nextest` for parallel test execution
- Unit tests should be placed in separate files using the naming convention `${filename}_tests.rs` or `mod_tests.rs`
- Test files should be included at the end of their corresponding module with:
  ```rust
  #[cfg(test)]
  #[path = "filename_tests.rs"]  // or "mod_tests.rs"
  mod tests;
  ```

### Feature Flags

Warp uses compile-time feature flags with a small runtime plumbing layer.

How to add a feature flag:
- Add a new variant to `crates/warp_features/src/lib.rs` in the `FeatureFlag` enum
- (Optional) Enable it by default for dogfood builds by listing it in `DOGFOOD_FLAGS`
- Gate code paths with `FeatureFlag::YourFlag.is_enabled()`
- For preview or release rollout, add to `PREVIEW_FLAGS` or `RELEASE_FLAGS` respectively (as appropriate)

Best practices:
- **Prefer runtime checks over cfg directives**: Prefer `FeatureFlag::YourFlag.is_enabled()` over `#[cfg(...)]` compile-time directives so flags can be toggled without recompilation and are easier to clean up later. Use `#[cfg(...)]` only when the code cannot compile without them (for example, platform-specific code or dependencies that do not exist when the feature is disabled).
- Keep flags high-level and product-focused rather than per-call-site
- Remove the flag and dead branches after launch has stabilized
- For UI sections that expose a new feature, hide the UI behind the same flag

Example:
```rust
#[derive(Sequence)]
pub enum FeatureFlag {
    YourNewFeature,
}

// Default-on for dogfood builds
pub const DOGFOOD_FLAGS: &[FeatureFlag] = &[
    FeatureFlag::YourNewFeature,
];

// Use in code
if FeatureFlag::YourNewFeature.is_enabled() {
    // gated behavior
}
```

### Exhaustive Matching

When adding/editing match statements, avoid using the wildcard _ when at all possible. Exhaustive matching is helpful for ensuring that all variants are handled, especially when adding new variants to enums in the future.
