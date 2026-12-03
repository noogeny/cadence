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
- [x] Review and commit each independently verifiable slice.

## Stage 3: Product identity and obsolete surface cleanup

Primary paths: `app/src/workspace/`, `app/src/uri/`, `app/src/features.rs`, `app/Cargo.toml`, `crates/warp_cli/`, `crates/warp_core/src/channel/`, `crates/warp_core/src/paths.rs`, application bundle metadata and documentation.

- [x] Remove obsolete Warp community, feedback, cloud/download/login actions and their bindings.
- [x] Remove orphaned WASM/TUI/remote-tty paths and feature switches while preserving native terminal and SSH entrypoints.
- [x] Update product-facing metadata and documentation to the resulting local-only behavior.
- [x] Validate CLI parsing, URI handling, window/tab behavior and the rendered GUI; review and commit.

## Stage 4: Production storage compatibility

Primary paths: `crates/warp_core/src/paths.rs`, app persistence/configuration initialization, bundle entitlements and `script/install-cadence-app`.

- [x] Inventory accessible existing Cadence configuration/state locations without probing protected upstream App Group paths.
- [x] Define the concrete supported old-to-new path mapping from that evidence.
- [x] Add behavior tests for preservation and collision handling before changing path selection or migration.
- [x] Remove the upstream production App Group probe and verify startup, settings and session restoration.
- [x] Review and commit; preserve existing user data and apply only the approved preference-marker reset.

## Stage 5: Release, runtime acceptance and measurement

- [x] Run the final relevant nextest suite and targeted Clippy; apply scoped formatting.
- [x] Build with `cargo build --profile release-cadence -p cadence --bin cadence --features gui` using the recorded benchmark conditions.
- [x] Install with `./script/install-cadence-app`; verify bundle ID, code signature, installed executable hash and running version.
- [x] Exercise the installed GUI: shell output/input, new tab/split, cockpit session tracking, local skill/code review, settings and restoration.
- [x] Exercise real OpenSSH and Cadence daemon handshakes using an isolated local SSH fixture.
- [x] Observe the application process and descendants for upstream cloud connections while exercising those workflows; distinguish intentional CLI/LSP traffic.
- [x] Write a benchmark and acceptance report with baseline/final commits, timings, byte sizes, cache conditions and exact evidence limits.
- [x] Refresh remote state after pushing the runtime evidence update and verify a clean worktree.
- [x] Audit every ledger requirement against final current evidence before marking the goal complete.

## Current acceptance evidence

Verified implementation commit: `3b4272b462d7771762fee745f851198165f47a53`.
Verified package version: `0.1.0+git.3b4272b462d7`.
The signed Release is installed at `/Applications/Cadence.app` and the scoped runtime acceptance
gates are complete. Cleanup evidence updates through `6f6730f5b` changed only this document;
application, crate, manifest and script sources at that delivery matched the verified implementation.

| Check | Result | Evidence |
| ----- | ------ | -------- |
| Native tests | 3,242 passed, 11 skipped | `/tmp/cadence-post-runtime-tests.log` |
| Strict targeted Clippy | Passed, GUI/all-targets/tests with `-D warnings` | `/tmp/cadence-post-runtime-clippy.log` |
| Formatting | Scoped Rust formatting after code and lint fixes; diff check passed | Git diff and formatter read-back |
| Cloud dependency removal | GUI graph excludes AI, GraphQL/schema, cloud models, computer-use and WebSocket packages | `/tmp/cadence-cleanup-benchmark/current-gui-deps.txt` |
| State backup import | 25 behavior tests passed; export helper preserves committed WAL contents and refuses collisions | Native test log and export fixture |
| Existing production state | Consistent 471,040-byte backup imported byte-identically; all initial table counts matched | `existing-state-backup-inventory.json`, `state-import-result.json` |
| Package integrity | Native/external plist, both CLI versions, strict codesign and hash checks passed | `final-package.json`, `final-package.log`; 12 packaging tests |
| Installed package | Version, strict codesign and signed executable SHA256 matched after install and GUI restart | `final-package.json`, `final-gui-restoration.json`; rendered About page |
| GUI terminal and workspace | Shell output, new tab, right split and command palette rendered | Computer Use observations; `post-launch-data-preservation.json` |
| Local Skill and Git review | Project skill found by selector, opened, edited and saved; README diff rendered with +2/-0 | `final-gui-acceptance.json`; fixture file read-back and Computer Use observations |
| Settings | Appearance and About rendered; About displayed the verified installed version | Computer Use observations; `final-gui-acceptance.json` |
| Cockpit CLI tracking | Actual Codex v0.173.0 launch rendered and sidebar acquired its icon/title; exit returned to terminal | Computer Use observations, process inventory and unchanged Codex config hash |
| Restart and preservation | GUI PID changed 39393 to 66349; prior output, skill and split restored; all 27 original command rows and original window/tab/pane IDs preserved | `final-gui-restoration.json`; rendered prior-session divider and acceptance output |
| Real SSH deployment | OpenSSH/SCP uploaded the exact signed package executable; native header/version and SHA256 read back | `ssh-deployment.json` |
| Daemon/proxy behavior | Initialize, stdout, nonzero exit, abort of running process group 63670, reconnect to the same host ID passed | `ssh-rpc-acceptance.json`, daemon log |
| Daemon preference isolation | All checked GUI config bytes unchanged during SSH acceptance; daemon did not create a GUI database | Runtime snapshots and `config_unchanged=true` |
| Daemon storage | quick_check OK, 141 migrations, data directory 0700, database 0600 | `ssh-runtime-storage-network.json` |
| Network observation | Idle daemon had no TCP/UDP sockets; 90 startup and 70 workflow samples showed Cadence only listening on loopback 9282; CLI outbound sockets belonged to Codex/Git subprocesses | `gui-network-observation.json`, `gui-final-workflows-network.json`, `ssh-runtime-storage-network.json` |
| Test cleanup | Owned daemons stopped; localhost SSH listener and private test key directories removed | `ssh-fixture-cleanup.json` |
| GUI test cleanup | Temporary terminal, Skill and Settings tabs closed; one original window/tab/terminal pane remains | `final-gui-restoration.json`; current SQLite and process inventory |

Runtime evidence files are under `/tmp/cadence-cleanup-benchmark/`.
Preserved signed cleanup package: `/private/tmp/cadence-cleanup-benchmark/cleanup-Cadence-3b4272b.app`.
Signed executable SHA256: `d99750a472be906dd88b41c61154c9f285c0f3e19ad86ae8f0580c7a292024ae`.

## Comparable build measurement

| Metric | Baseline | Verified implementation | Change |
| ------ | -------- | ----------------------- | ------ |
| Cold build | 533.818 s | 414.327 s | 22.4% less |
| Raw executable | 118,789,312 B | 115,945,936 B | 2.4% smaller |
| Signed executable | Not benchmarked | 115,964,064 B | Not compared |

Both builds used Rust 1.94, macOS 15.8.1 arm64, release-cadence, GUI, jobs=3, an empty
isolated Cargo target and cached registry sources. Each timing is one observation, with no repeated
run statistics. Baseline commit was `9abe6811eb99520e0bea1f22f352f9a73954687e` plus two pre-existing
Release-only Action cfg fixes; the exact compatibility patch and baseline binary hashes were
verified before reusing the managed checkout. Final metadata includes the new Git build identity.
Signing changes the executable signature and therefore its byte size/hash; raw and signed metrics
are recorded separately. Existing upstream Release warnings remain; the introduced redundant block
warning was removed in the final implementation.

## Data preservation incident and remediation

The first cleanup Release passed transport behavior but failed the preservation gate: daemon startup
used GUI preference backends, initialized default secret regexes, changed settings.toml and wrote the
native HasInitializedDefaultSecretRegexes marker. The owned test daemon was terminated. GUI SQLite
was not created and the old installation/database were not replaced.

The original 352-byte settings.toml was recovered exactly and verified against its pre-test SHA256:
`1ba1961061106e7208e514447db9526ba13670430b2c831cc1b4f25fd245db3a`.
The test initially saved configuration hashes without original file copies. Original native plist
bytes were not recovered. The user authorized the recommended single-key reset, which removed only
`HasInitializedDefaultSecretRegexes` from `dev.local.Cadence`; exported preferences confirmed all
other current values were preserved. The pre-reset plist and receipt are retained as
`approved-marker-reset-20261203-110515.plist` and `approved-marker-reset.json`. This is the approved
remediation, not a claim that the original plist bytes were recovered. Normal subsequent GUI startup
may initialize the internal marker again.

The daemon now creates existing in-memory public/private preferences without addressing GUI backend
factories. Four new tests use real temporary JSON/TOML files, execute the actual PrivacySettings
migration and check source bytes, with GUI/Test positive controls and parse-error forwarding.
Final SSH verification uses fresh per-run directories and saves all original configuration copies;
it passed without further GUI configuration changes.

The pre-fix 421.196-second build and failed preservation evidence are retained separately under
`pre-preference-isolation/`; they are not final acceptance evidence. Three unrelated regex fixtures
were restored from their pre-branding text after commit f4e1624a14 had changed Warp samples to
Cadence without adjusting regexes or cell coordinates. Matcher behavior and original assertions
were retained.

## Final runtime acceptance and evidence limits

The old Cadence database under the Warp App Group became readable after the inspection app exited.
Its consistent exported backup passed integrity and foreign-key checks with 141 migrations. The
approved import preserved every table count and matched SHA256
`280309a989d2f88f2eb4642939c00cc01440ce5387d25bf0d220647307333254` before GUI startup. The original
Group database, exported backup and pre-install application are retained. Current `lsof` confirms
the installed GUI opens only `~/Library/Application Support/dev.local.Cadence/warp.sqlite`.
After restart and test-tab cleanup, SQLite has 32 command rows, including all 27 original rows,
54 blocks, one window, one tab and one terminal pane; integrity is OK and no foreign-key violations
were found. Original window, tab and terminal-pane IDs remain present.

The local Skill fixture was discovered through `/open-skill`, searched by `cadence-acceptance`,
opened in the built-in editor and saved with `CADENCE_SKILL_EDIT_SAVED_OK`; filesystem read-back
confirmed the saved content. Git review rendered the fixture README change and preserved its original
line. Restart restored the terminal output `CADENCE_RESTART_ACCEPTANCE_OK`, prior-session divider,
split and saved Skill. Temporary GUI tabs were then closed without closing the original terminal.
The isolated fixture is retained under `/private/tmp/cadence-gui-acceptance-mziojh8p` as evidence.

Codex was launched with a command-line-only model provider pointing to loopback port 1. The CLI and
folder-access screen rendered, and Cadence's sidebar identified Codex. No folder trust decision or
model prompt was submitted; the CLI exited and `~/.codex/config.toml` remained byte-identical. This
proves CLI launch/detection, not a paid model turn or every third-party notification plugin. Existing
plugin/status tests cover the structured event paths.

Network checks are bounded `lsof` samples, not a proof about every future connection. Cadence itself
only listened on `127.0.0.1:9282`; Codex startup and its Git subprocesses opened outbound HTTPS sockets
in the workflow observation. Those belong to the explicitly launched external CLI. The standalone
startup observation and daemon observation found no outbound sockets. Private configuration copies,
database contents and detailed process observations remain local in the evidence directory.

All six cleanup and runtime acceptance requirements have evidence above. Runtime evidence commit
`fad11a296` was pushed to `origin/master`; live `ls-remote` matched local HEAD and the worktree was
clean. Publication verification is retained in `runtime-evidence-published.json`; final delivery
verification is retained in `final-delivery.json` alongside the runtime receipts.
