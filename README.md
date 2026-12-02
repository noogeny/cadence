# Cadence

A local CLI Agent Cockpit and GPU-accelerated developer terminal.

Run Claude Code, Codex, Gemini CLI, OpenCode, Aider, Goose, Cursor CLI, Copilot CLI, and custom coding agents side by side in isolated Git worktrees. Cadence has no hosted backend, login gate, or telemetry collection. CLI tools and language servers use their own service and network configuration.

---

## Core Capabilities

### 1. Local Multi-CLI Agent Cockpit (`crates/local_agent_cockpit/` + `app/src/cockpit/`)
- **Live Multi-Agent Sidebar (`Cmd+Shift+A`)**:
  - Tracks all running local CLI coding agents across every tab and pane in real time.
  - Automatically pins **Needs Attention** sessions (`APPROVAL`, `QUESTION`, `INPUT`, `FAILED`) to the top.
  - One-click **Jump to Next Blocked Agent** (`Cmd+Shift+J`) cycles round-robin across blocked/failed agents.
  - Per-session quick actions: **Focus** terminal tab/pane, **Diff** (built-in local Git code review panel), and **Stop** (sends `Ctrl-C` to PTY).
- **One-Click Isolated Git Worktree Launcher**:
  - Pick any installed CLI agent, type a branch name (e.g. `feat/fix-auth`), and press `Enter` or click **Launch in New Worktree**.
  - Creates a clean sibling Git worktree (`<repo>-worktrees/<branch>`), opens a new terminal tab rooted in that worktree, and launches the selected CLI agent automatically.
  - Lists all local worktrees with branch, short SHA, dirty file count, and `+added/-deleted` diff stats, with safe non-main worktree removal (blocks removal of dirty worktrees by default).
- **Extensible Custom CLI Agent Registry (`~/.config/cadence/cli_agents.toml`)**:
  - Ships with 12 built-in CLI coding agent definitions (`claude`, `codex`, `gemini`, `opencode`, `aider`, `amp`, `droid`, `copilot`, `goose`, `cursor-agent`, `kiro`, `auggie`) with automatic `$PATH` detection.
  - Add custom or internal company CLI agents (with custom flags and regex PTY status heuristics) via Command Palette → `Cockpit: Edit Custom CLI Agents Config`.
- **Native OS & In-App Agent Notifications**:
  - Local attention/completion notifications (`HOANotifications`) are enabled by default without any cloud account.

### 2. Local-Only Privacy & Decoupling Guarantee
- **Zero Login / Zero Onboarding**: Boots straight into your local terminal workspace and Agent Cockpit.
- **Local application services**:
  - Upstream authentication, GraphQL, cloud objects, telemetry collection, crash uploads and automatic updates are removed.
  - Native SSH remains available. Cadence can upload a matching local worker over SCP; cross-platform workers must be supplied locally. Ordinary SSH remains available when a compatible worker is absent.
- **Independent Identity & Storage**:
  - App ID: `dev.local.Cadence`
  - URL scheme: `cadence://`
  - Log file: `cadence.log`
  - Custom CLI agent registry: `~/.config/cadence/cli_agents.toml`
  - macOS state: `~/Library/Application Support/dev.local.Cadence/warp.sqlite`
  - Existing macOS settings and tab configurations remain under `~/.warp-oss`.

---

## Building & Running

### Prerequisites
- Rust from `rust-toolchain.toml` (`rustup`)
- `pkg-config` (`brew install pkgconf` on macOS)
- `git` and `git-lfs` (`git lfs pull`)

### Quick Start (macOS / Linux)
```bash
# Build and launch the GUI cockpit (uses wgpu Metal/Vulkan backend; no Xcode.app required on macOS)
chmod +x script/run-cadence
./script/run-cadence
```

Or directly via Cargo:
```bash
cargo run -p cadence --bin cadence --features "gui"
```

### Running Tests
```bash
# Core local cockpit crate (git worktree manager, CLI registry, PTY heuristics, priority store)
cargo nextest run -p local_agent_cockpit
cargo clippy -p local_agent_cockpit --all-targets -- -D warnings
```

### Preserving state from an older macOS installation

Older installations may keep `warp.sqlite` inside a Warp App Group. The new app uses its own
Application Support directory and does not inspect that protected container. Before replacing an
older installation, export the database from a terminal that already has access to it:

```bash
./script/export-cadence-state /path/to/old/warp.sqlite /path/to/export.sqlite
```

This produces a consistent standalone backup, including committed WAL data, and refuses to replace
an existing backup. Stop Cadence, then use the new executable to import it before its first launch:

```bash
/path/to/new/cadence import-state /path/to/export.sqlite
```

Import validates the backup and preserves its bytes. An existing destination database is never
replaced. Keep the old installation and database until import and restored sessions have been
verified. Settings and tab configuration files stay in their existing directories.

---

## Custom CLI Agents Configuration

Open via **Command Palette → `Cockpit: Edit Custom CLI Agents Config`** or create `~/.config/cadence/cli_agents.toml`:

```toml
[[agents]]
id = "my-internal-agent"
display_name = "Internal Coder"
command = "my-agent-cli"
default_args = ["--interactive"]
accent_hex = "#34D399"
blocked_patterns = ["(?i)approve\\s+command", "(?i)\\[y/n\\]"]
working_patterns = ["(?i)thinking\\.\\.\\.", "(?i)running tool"]
done_patterns = ["(?i)task completed"]
```

---

## License

This project is an independent local-only fork derived from the open-source Warp terminal codebase and remains licensed under the **GNU Affero General Public License v3.0** ([LICENSE-AGPL](LICENSE-AGPL)) and **MIT** ([LICENSE-MIT](LICENSE-MIT)) where applicable.
