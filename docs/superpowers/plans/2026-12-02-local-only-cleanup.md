# Cadence Local-only Cleanup Implementation Plan

> **For agentic workers:** Execute this plan task by task using executing-plans. Independent dependency and platform audits may run in parallel; edits and Cargo validation remain sequential.

**Goal:** Complete the six remaining cleanup and acceptance items authorized by the user on 2026-12-02.

**Architecture:** Preserve the local terminal, CLI agent cockpit, skills, Git review, local notebooks, configuration and SSH. Delete unused upstream execution and cloud infrastructure, replacing shared upstream types only where an existing local caller requires them. Preserve existing user data through verified compatibility paths.

**Tech Stack:** Rust 1.94, Cargo, nextest, WarpUI, SQLite, macOS, OpenSSH.

**Spec:** Repository `AGENTS.md` and the user's approved six-item remaining-work list in this task.

## Global constraints

- Work on the authorized master branch; commit and push independently verified stages.
- Preserve local CLI execution, terminal behavior, skills, code review, notebooks and SSH.
- Delete obsolete cloud implementations rather than leave disabled replacement shells.
- Use Cadence for product identity; do not mechanically rename reused terminal/UI libraries.
- Do not change or delete the user's existing configuration, terminal sessions or Git worktrees.
- Run relevant tests, then Clippy, then a scoped mutating formatter once per stage.
- Do not run the full presubmit unless explicitly requested.
- The goal remains active until every acceptance item below has current evidence.

## Completion and evidence ledger

| Item | Required end state | Authoritative evidence |
| ---- | ------------------ | ---------------------- |
| Telemetry and tracing | No collection queue, identity context, empty collector or tracing lifecycle shells; local diagnostics remain | Source/module search, relevant tests and Clippy |
| Cloud models and GraphQL | No compiled upstream cloud client/schema/model dependency retained solely for removed features | GUI dependency graph, local caller inspection and persistence/GUI tests |
| AI shared code and dependencies | Existing local skills, diff and project context work without unused builtin-agent runtime and computer-use infrastructure | Retained caller map, dependency graph and behavior tests |
| Upstream UI and obsolete branches | Cadence UI contains no upstream product community/download/login entrypoints; obsolete TUI/WASM/cloud switches are removed | Source/action inventory, CLI parse tests and rendered GUI |
| macOS storage identity | Production startup uses Cadence-owned storage without probing an inaccessible Warp App Group; existing Cadence state remains readable | Read-only storage inventory, compatibility tests and installed-app startup |
| Release and measurement | Final Release installed and exercised; real SSH exercised; upstream cloud connections checked; build time and binary size measured | Signed bundle/hash, GUI and SSH evidence, process/network observations and benchmark report |

## Stage 0: Baseline and review preparation

- [x] Record starting commit `9abe6811eb99520e0bea1f22f352f9a73954687e`, dependency graph and installed binary identity.
- [x] Build the baseline in a managed isolated checkout, preserving its timing log and stripped binary.
- [x] Record benchmark command, profile, jobs, Rust version and cache conditions for a comparable final build.

## Stage 1: Telemetry and tracing removal

Primary paths: `app/src/lib.rs`, `app/src/server/telemetry/`, `app/src/tracing.rs`, `app/src/tab_configs/telemetry.rs`, `app/src/skills/telemetry.rs`, `crates/warpui_core/src/telemetry/`, `crates/warpui_core/src/app_focus_telemetry.rs`, `crates/warp_core/src/telemetry.rs` and their callers.

- [x] Inventory every collector, tracing initialization, context provider and collection API caller before removing it.
- [x] Remove app startup/shutdown shells and test registrations.
- [x] Remove the framework queue, focus collection state and unused event registration framework.
- [x] Remove unused telemetry-only arguments; retain genuinely functional UI and local lifecycle diagnostics in their existing owning modules.
- [x] Verify the normal GUI path, affected tests, Clippy and scoped formatting; review and commit the stage.

## Stage 2: Cloud and builtin AI dependency removal

Primary paths: `app/Cargo.toml`, `Cargo.toml`, `crates/ai/`, `crates/ai_types/`, `crates/cloud_object_models/`, `crates/cloud_objects/`, `crates/graphql/`, `crates/warp_graphql_schema/`, `crates/computer_use/`, `crates/mcp/` and existing local consumers.

- [x] Use the actual GUI caller map to identify local skills, diff, workspace metadata and project-context requirements.
- [x] Retain those requirements while deleting builtin Agent runtime, cloud model/client/schema and computer-use code that has no required caller.
- [x] Remove obsolete manifest entries and lockfile packages; preserve generic user-selected external service support where a local caller needs it.
- [x] Validate skills, local review, notebooks, persistence and cockpit behavior and verify the resulting GUI dependency graph.
- [ ] Review and commit each independently verifiable slice.

## Stage 3: Product identity and obsolete surface cleanup

Primary paths: `app/src/workspace/`, `app/src/uri/`, `app/src/features.rs`, `app/Cargo.toml`, `crates/warp_cli/`, `crates/warp_core/src/channel/`, `crates/warp_core/src/paths.rs`, application bundle metadata and documentation.

- [x] Remove obsolete Warp community, feedback, cloud/download/login actions and their bindings.
- [x] Remove orphaned WASM/TUI/remote-tty paths and feature switches while preserving native terminal and SSH entrypoints.
- [x] Update product-facing metadata and documentation to the resulting local-only behavior.
- [ ] Validate CLI parsing, URI handling, window/tab behavior and the rendered GUI; review and commit.

## Stage 4: Production storage compatibility

Primary paths: `crates/warp_core/src/paths.rs`, app persistence/configuration initialization, bundle entitlements and `script/install-cadence-app`.

- [x] Inventory accessible existing Cadence configuration/state locations without probing protected upstream App Group paths.
- [x] Define the concrete supported old-to-new path mapping from that evidence.
- [x] Add behavior tests for preservation and collision handling before changing path selection or migration.
- [ ] Remove the upstream production App Group probe and verify startup, settings and session restoration.
- [ ] Review and commit; do not alter existing user files merely to make a test pass.

## Stage 5: Release, runtime acceptance and measurement

- [x] Run the final relevant nextest suite and targeted Clippy; apply scoped formatting.
- [ ] Build with `cargo build --profile release-cadence -p cadence --bin cadence --features gui` using the recorded benchmark conditions.
- [ ] Install with `./script/install-cadence-app`; verify bundle ID, code signature, installed executable hash and running version.
- [ ] Exercise the installed GUI: shell output/input, new tab/split, cockpit session tracking, local skill/code review, settings and restoration.
- [ ] Exercise real OpenSSH and Cadence daemon handshakes using an isolated local SSH fixture or an existing explicitly authorized endpoint.
- [ ] Observe the application process and descendants for upstream cloud connections while exercising those workflows; distinguish intentional CLI/LSP traffic.
- [ ] Write a benchmark and acceptance report with baseline/final commits, timings, byte sizes, cache conditions and exact evidence limits.
- [ ] Refresh remote state after pushing and verify a clean worktree.
- [ ] Audit every ledger requirement against final current evidence before marking the goal complete.

## Evidence recorded during execution

- Baseline original Release failed on two pre-existing debug-only Action guards. The isolated baseline carries only those guard fixes; its exact patch and SHA256 are retained with the measurement.
- Baseline valid cold build: Rust 1.94, release-cadence, GUI, jobs=3, 533.818 seconds; stripped executable 118,789,312 bytes. Evidence: `/tmp/cadence-cleanup-benchmark/baseline.json`.
- Existing installed Cadence process 83506 has the database open under the old Warp App Group; ordinary Cadence/AgentCockpit state paths did not exist at inventory time. This requires a trusted consistent export before changing storage selection. Evidence: `/tmp/cadence-storage-before.json` and process file-descriptor inspection.
- Stage 1 expanded suite: 2,403 passed, 9 skipped; targeted Clippy passed for cadence, warp_core, warpui_core and warp_search_core. One earlier run failed the existing real-shell pane bootstrap timeout under parallel build load; the isolated rerun passed and the subsequent full run with four test workers passed.

- Final native suite: 3,214 passed, 11 skipped across cadence, warp_core, warpui_core, warp_search_core, mcp, http_client, remote_server, local_agent_cockpit, persistence, warp_cli, simple_logger, isolation_platform and warp_terminal. Evidence: `/tmp/cadence-final-tests.log`.
- Strict targeted Clippy passed for the same packages with GUI, all-targets/tests and `-D warnings`. Applied the scoped Rust formatter once to 284 changed Rust files after code/lint fixes. Evidence: `/tmp/cadence-final-clippy.log`, `/tmp/cadence-cleanup-benchmark/formatted-rust-files.txt` and `git diff --check`.
- Standalone state importer: 25 behavior tests passed. Explicit export helper preserved committed WAL contents and original database bytes, rejected backup collisions and cleaned its staging files. Actual protected old database export remains unavailable; the installed app and its database have not been replaced.
- Packaging: 12 script tests passed, including real codesign tamper rejection, embedded/external plist alignment, wrapper arguments and atomic replacement/rollback. Existing wrapper test and Bash/Python syntax checks passed. A compiled final Release package has not yet been built.
- OpenSSH fixture: actual key-authenticated localhost command returned `cadence-ssh-ready` with StrictModes and host-key verification retained. Fixture-owned authorization files use a private directory under the current user's home; no existing SSH configuration changed. Daemon/proxy acceptance awaits the final binary.
- Restored three terminal regex fixtures from the pre-branding source: commit `f4e1624a14` had changed Warp sample text to Cadence without changing regexes or cell coordinates. Only the fixture text was restored; original matcher behavior and assertions remain.
