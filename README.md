<p align="center">
  <img src="apps/desktop/src-tauri/icons/icon.png" alt="EAK logo" width="96" height="96">
</p>

<h1 align="center">EAK — Electronics Agent Kit</h1>

<p align="center"><strong>Intent in. Manufactured board out.</strong></p>

<p align="center">
A local-first, Rust-native electronics engineering workstation: schematic capture, PCB layout, deterministic verification, and manufacturing export on one canonical design model—shared by the desktop interface, the <code>eak</code> CLI, and AI agents through typed commands.
</p>

<p align="center">
  <a href="https://github.com/NijoP/electronics-agent-kit-new-prototype/actions/workflows/ci.yml"><img src="https://github.com/NijoP/electronics-agent-kit-new-prototype/actions/workflows/ci.yml/badge.svg?branch=main" alt="CI status on main"></a>
  <a href="https://github.com/NijoP/electronics-agent-kit-new-prototype/releases"><img src="https://img.shields.io/github/v/release/NijoP/electronics-agent-kit-new-prototype?include_prereleases&label=release" alt="Latest release"></a>
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-O'Saasy-blue" alt="License: O'Saasy"></a>
  <img src="https://img.shields.io/badge/platforms-Windows%20x64%20%7C%20Linux%20x64%20%7C%20macOS-lightgrey" alt="Platforms">
</p>

Execution roadmap (goals, owners, evidence, completion marks): [ROADMAP_EXECUTION.md](ROADMAP_EXECUTION.md).

## Contents

- [Why EAK exists](#why-eak-exists)
- [Core engineering principles](#core-engineering-principles)
- [Engineering workflow and current status](#engineering-workflow-and-current-status)
- [Architecture](#architecture)
- [Capabilities and boundaries](#capabilities-and-boundaries)
- [Install](#install)
- [Getting started](#getting-started)
- [Developer guide](#developer-guide)
- [Roadmap](#roadmap)
- [Documentation](#documentation)
- [Contributing and licence](#contributing-and-licence)

## Why EAK exists

Hardware engineering workflows fragment across disconnected tools: schematic editors, layout tools, spreadsheets, PDFs, simulation scripts, and external AI assistants that operate without access to the live design state. Design intent is repeatedly re-entered by hand, and discrepancies between schematic, layout, calculations, and review artifacts go undetected until fabrication.

EAK consolidates the design lifecycle onto one canonical representation (**EAK-IR**, `crates/eak-core`) and one deterministic execution engine (`eak_runtime::Engine::execute`):

- **Single source of truth.** The desktop UI, `eak` CLI, `eak-mcp` server, and native AI agents mutate the project exclusively through typed, revision-checked `Command` calls.
- **Deterministic verification.** ERC, DRC, footprint checks, and physical calculations run in Rust (`eak-validation`, `eak-engineering`). AI models never certify their own output.
- **Fail-closed semantics.** When a rule is unimplemented or required inputs are missing, checks return `UNKNOWN` or `BLOCKED`—never a silent `PASS`. Every check lists its `not_implemented` and `limitations` fields explicitly.
- **Local-first ownership.** Projects are plain folders on disk with no required cloud account, no telemetry lock-in, and no dependency on external EDA suites. API credentials remain in the operating system keyring.

## Core engineering principles

1. **One model, one command path.** End-to-end harness tests (`crates/eak-harness/tests/`) verify that UI, CLI, and agent sessions execute against the identical engine and revision history.
2. **Supervised design mutation.** In propose mode (`crates/eak-harness/tests/proposal.rs`, ui-evidence `g4-proposal.json`), agents validate changes on a sandbox copy and emit structured proposals with affected objects and check deltas for explicit engineer approval.
3. **Verifiable claims only.** Release gates, manufacturing exports, and status tables cite only implemented, CI-tested, and real-window-verified behavior.

## Engineering workflow and current status

Current pre-release baseline: **v0.2.0-rc.3** (unsigned). Per-feature release accounting: [docs/RELEASE_STATUS_v0.2.0.md](docs/RELEASE_STATUS_v0.2.0.md).

Status definitions: **Works** = merged and verified in CI (plus real-window Xvfb tests where documented); **Partial** = core engine or initial UI implemented with explicit scope limits; **In development** = active implementation; **Planned** = scoped, not yet implemented.

| Stage | Workflow | Current EAK state | Engineering guarantee |
|---|---|---|---|
| 1. Requirements & intent | Capture rails, interfaces, mechanical bounds, and project brief | **Partial.** Project Home brief, structured requirement records (value, unit, status, source), side-by-side conflict resolution, and deterministic domain classification | Agents cannot confirm unverified requirements on your behalf |
| 2. Component & library | Search parts, verify footprints and pin-to-pad mapping | **Partial.** Local SQLite library, symbol/footprint editors, KiCad folder import, footprint (`FP-001..FP-010`) and pin-to-pad (`PP-001..`) checks. No live distributor API connection yet | Unverified footprints block the release check |
| 3. Schematic capture | Multi-sheet schematics, power ports, buses, off-page connectors, annotation | **Works.** Full interactive capture and agent-accessible typed commands on the same sheet model | UI and agents operate on identical object IDs and revisions |
| 4. Connectivity (ERC) | Unconnected pins, driver conflicts, undriven inputs, power nets, capacitor ratings | **Works.** Configurable rule severities, object-linked findings, CSV/JSON export | ERC gate must pass before PCB synchronization |
| 5. Placement & routing | Interactive routing, push-and-shove, 2–16 layer stack-up, zones, planes | **Partial.** Interactive routing (width/via presets, push-and-shove, 45°/90°, layer switching with vias), auto-place, zone fills. Multilayer via-transition autorouter is in development | Shared geometry feeds DRC, connectivity, 2D, and 3D |
| 6. DRC & engineering checks | Clearance matrix, net-pair rules, mask/paste expansion, via current, DC voltage drop | **Partial.** Core DRC and IPC-2141A stack-up impedance estimates implemented; full thermal, high-voltage, RF, and mechanical suites are in development | Missing inputs yield `UNKNOWN` or `BLOCKED`, never `PASS` |
| 7. 2D / 3D inspection | Board inspection, measurement, cross-probing | **Works, with limits.** 2D canvas and 3D board viewer with presets and cross-probing (3D draws arc tracks straight; no STEP export yet) | Schematic, PCB, and 3D remain synchronized |
| 8. Manufacturing export | Gerber, drill, BOM (CSV/XLSX), CPL, IPC-D-356/JSON netlists, schematic PDF/SVG | **Works as DRAFT.** Revision-bound export packages with fail-closed release checks; Gerber/drill read-back verified in CI | No hardware has been fabricated from EAK output yet; treat all exports as drafts |
| 9. Agent orchestration | Natural-language engineering via native providers or external CLIs (`eak`, `eak-mcp`) | **Partial.** Persistent multi-turn Agents workspace, WEFT journal, propose-mode review, and CLI/MCP adapters (CLI adapters tested with mock binaries in CI) | Design files never change outside `Engine::execute` |

## Architecture

```mermaid
flowchart LR
  UI[Desktop UI: React + TypeScript in Tauri] --> CMD[Typed Commands: eak-runtime Engine]
  AGENT[Agents: Native Loop / eak CLI / eak-mcp] --> CMD
  CMD --> IR[(EAK-IR: eak-core)]
  IR --> ENG[eak-engineering: Calculations]
  IR --> VAL[eak-validation: ERC / DRC / Footprints]
  IR --> MFG[eak-manufacturing: Gerber / BOM / Netlists]
  IR --> SIM[eak-simulation: ngspice]
```

| Crate / App | Responsibility |
|---|---|
| `crates/eak-core` | Canonical `EAK-IR` design model and schema |
| `crates/eak-runtime` | Command engine, deltas, revisioning, project store |
| `crates/eak-engineering` | Deterministic physical and electrical engineering calculations |
| `crates/eak-validation` | ERC, DRC, footprint, and pin-to-pad verification engines |
| `crates/eak-manufacturing` | Gerber, drill, BOM, placement, and release-package integrity |
| `crates/eak-simulation` | ngspice netlist generation and simulation |
| `crates/eak-library` | Native part database, library editors, KiCad folder import |
| `crates/eak-terminal` | Embedded terminal spaces, PTY sessions, and control API |
| `crates/eak-harness` | `eak` CLI, `eak-mcp` stdio server, persistent conversations, WEFT orchestration |
| `crates/eak-agents` | External coding-agent runtime adapters and capability contracts |
| `crates/eak-intelligence` | Native LLM provider adapters, typed tool dispatch, approval gates |
| `apps/desktop` | Tauri v2 desktop application (`src-tauri` Rust backend, `src` React/TypeScript UI) |

Architectural invariants enforced in CI:
- **Engine boundary (`scripts/check-engine-boundary.sh`)**: Desktop IPC handlers cannot write project design files outside `Engine::execute`.
- **Python-free runtime (`scripts/check-no-python.sh`)**: Pure Rust + TypeScript stack with zero Python runtime dependencies.
- **Real-window UI evidence (`.github/workflows/ui-evidence.yml`)**: 39 scenarios drive the app in a real window under Xvfb ([docs/qa/UI_EVIDENCE.md](docs/qa/UI_EVIDENCE.md)).

## Capabilities and boundaries

Full implementation tables: [STATUS.md](STATUS.md), [FEATURE_MATRIX.md](FEATURE_MATRIX.md).

- **Supported platforms**: Linux x86_64 (`.deb`, `.AppImage`), Windows 10/11 x64 (NSIS per-user installer), macOS Apple Silicon (`.dmg`), macOS Intel (`.dmg`). Linux arm64 and Windows arm64 are not yet supported.
- **Security & credentials**: Provider API keys are stored in the OS credential store and never written to project folders, conversation journals, or logs.
- **Pre-release status**: Installers are currently unsigned; verify SHA-256 checksums before execution.

## Install

### Supported platforms and release artifacts

| Platform | Desktop package | CLI & MCP archive |
|---|---|---|
| Linux x86_64 (Debian/Ubuntu) | `eak-linux-x86_64.deb` | `eak-cli-linux-x86_64.tar.gz` |
| Linux x86_64 (AppImage) | `eak-linux-x86_64.AppImage` | `eak-cli-linux-x86_64.tar.gz` |
| Windows 10/11 x64 | `eak-windows-x86_64-setup.exe` | `eak-cli-windows-x86_64.zip` |
| macOS Apple Silicon | `eak-macos-aarch64.dmg` | `eak-cli-macos-aarch64.tar.gz` |
| macOS Intel | `eak-macos-x86_64.dmg` | `eak-cli-macos-x86_64.tar.gz` |

Current release referenced below: [`v0.2.0-rc.3`](https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/tag/v0.2.0-rc.3) (see [all releases](https://github.com/NijoP/electronics-agent-kit-new-prototype/releases)).

### Windows 10/11 x64 (PowerShell)

```powershell
cd $env:TEMP
Invoke-WebRequest https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/eak-windows-x86_64-setup.exe -OutFile eak-windows-x86_64-setup.exe
Invoke-WebRequest https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/SHA256SUMS -OutFile SHA256SUMS
$want = ((Select-String -Path SHA256SUMS -Pattern '[ *]eak-windows-x86_64-setup\.exe$').Line -split '\s+')[0]
if ((Get-FileHash .\eak-windows-x86_64-setup.exe -Algorithm SHA256).Hash -ne $want) { throw 'checksum mismatch: do not run this file' }
.\eak-windows-x86_64-setup.exe
```

Per-user installation into `%LOCALAPPDATA%\EAK` (no administrator privileges required). Requires Microsoft Edge WebView2 (fetched by the installer if absent). Uninstall via **Settings > Apps > EAK**.

### Linux x86_64 (Debian / Ubuntu `.deb`)

```bash
cd "$(mktemp -d)"
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/eak-linux-x86_64.deb
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/SHA256SUMS
grep ' eak-linux-x86_64.deb$' SHA256SUMS | sha256sum -c -
sudo apt install ./eak-linux-x86_64.deb
eak-desktop
```

### Linux x86_64 (AppImage)

```bash
mkdir -p ~/Applications && cd ~/Applications
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/eak-linux-x86_64.AppImage
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/SHA256SUMS
grep ' eak-linux-x86_64.AppImage$' SHA256SUMS | sha256sum -c -
chmod +x eak-linux-x86_64.AppImage
./eak-linux-x86_64.AppImage
```

### macOS (Apple Silicon or Intel)

```bash
cd "$(mktemp -d)"
ARCH=$(uname -m | sed 's/arm64/aarch64/')
curl -fLo eak.dmg "https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/eak-macos-$ARCH.dmg"
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/SHA256SUMS
echo "$(grep " eak-macos-$ARCH.dmg$" SHA256SUMS | cut -d' ' -f1)  eak.dmg" | shasum -a 256 -c -
mkdir mnt && hdiutil attach eak.dmg -nobrowse -readonly -mountpoint ./mnt
ditto ./mnt/EAK.app /Applications/EAK.app
hdiutil detach ./mnt
xattr -dr com.apple.quarantine /Applications/EAK.app 2>/dev/null || true
open -a EAK
```

### `eak` CLI and `eak-mcp` server

```bash
mkdir -p ~/.local/bin && cd "$(mktemp -d)"
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/eak-cli-linux-x86_64.tar.gz
curl -fLO https://github.com/NijoP/electronics-agent-kit-new-prototype/releases/download/v0.2.0-rc.3/SHA256SUMS
grep ' eak-cli-linux-x86_64.tar.gz$' SHA256SUMS | sha256sum -c -
tar -xzf eak-cli-linux-x86_64.tar.gz -C ~/.local/bin eak eak-mcp
eak --help
```

### Automated install scripts

Platform installer scripts are maintained in [docs/INSTALL.md](docs/INSTALL.md) (`scripts/install.ps1`, `scripts/install.sh`). Additional platform verification notes: [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md).

## Getting started

1. Launch EAK and create or open a project folder from **Home**.
2. Capture the schematic in **Schematic** (place components from **Library**, wire nets, add power ports and labels).
3. Open **Checks** and run **ERC**; resolve connectivity findings directly from linked objects.
4. Synchronize changes to layout via **Update PCB** after reviewing the ECO preview.
5. Define the board outline, place footprints, route tracks, and pour copper zones in **PCB**.
6. Run **DRC** and inspect any `FAIL` or `UNKNOWN` items.
7. Run the **Release check** in **Manufacturing** and export draft Gerber, drill, BOM, placement, and netlist packages.
8. To work conversationally or automate multi-step engineering workflows, open **Agents**, configure a provider in **Model settings**, and direct EAK through natural language in propose or scoped autonomous mode—or launch `eak` / `eak-mcp` from **Terminal**.

## Developer guide

Prerequisites: Rust stable (`1.80+`), Node.js (`20.19+` or `22.12+`).
- **Linux**: `libwebkit2gtk-4.1-dev`, `libgtk-3-dev`, `libayatana-appindicator3-dev`, `librsvg2-dev`, `libdbus-1-dev`, `libssl-dev`, `pkg-config`.
- **Windows**: MSVC Build Tools and WebView2.
- **macOS**: Xcode Command Line Tools.

```bash
git clone https://github.com/NijoP/electronics-agent-kit-new-prototype.git
cd electronics-agent-kit-new-prototype/apps/desktop
npm ci
npm run tauri dev
```

CI verification suite:

```bash
cargo fmt --all -- --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace --locked
(cd apps/desktop && npm run typecheck && npm test)
bash scripts/check-no-python.sh
bash scripts/check-engine-boundary.sh
```

See [CONTRIBUTING.md](CONTRIBUTING.md), [AGENTS.md](AGENTS.md), [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md), and [TESTING.md](TESTING.md).

## Roadmap

| State | Scope |
|---|---|
| **Implemented & CI-verified** | Canonical `EAK-IR` engine; schematic capture & ERC; schematic-to-PCB ECO sync; 2–16 layer PCB layout, interactive push-and-shove routing, zone fills, DRC; 2D/3D inspection; draft manufacturing exports & release gates; native library + KiCad import + footprint/pin-to-pad checks; `eak` CLI & `eak-mcp` server; Terminal spaces |
| **In development** | Multilayer autorouter (reference planes, split-plane routing, via/layer transitions); expanded electrical, thermal, PDN, and high-voltage verification suites; versioned rule registry; full-lifecycle conversational agent orchestration |
| **Planned** | Code-signed and notarized installers; external netlist import; live distributor integrations; Linux arm64 and Windows arm64 builds |
| **Not started** | Physical board fabrication and hardware bring-up validation from EAK outputs |

Detailed tracking: [ROADMAP_EXECUTION.md](ROADMAP_EXECUTION.md), [ROADMAP.md](ROADMAP.md), [CHANGELOG.md](CHANGELOG.md).

## Documentation

| Topic | Reference |
|---|---|
| Release status & matrices | [docs/RELEASE_STATUS_v0.2.0.md](docs/RELEASE_STATUS_v0.2.0.md), [STATUS.md](STATUS.md), [FEATURE_MATRIX.md](FEATURE_MATRIX.md) |
| Architecture & decisions | [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md), [docs/DEVELOPER_OVERVIEW.md](docs/DEVELOPER_OVERVIEW.md), [docs/decisions/](docs/decisions/) |
| Agent harness & APIs | [docs/AGENT_HARNESS.md](docs/AGENT_HARNESS.md), [docs/ENGINEERING_API.md](docs/ENGINEERING_API.md), [docs/terminal-api.md](docs/terminal-api.md) |
| Install & platforms | [docs/INSTALL.md](docs/INSTALL.md), [docs/PLATFORM_SUPPORT.md](docs/PLATFORM_SUPPORT.md) |
| Verification & security | [docs/qa/UI_EVIDENCE.md](docs/qa/UI_EVIDENCE.md), [TESTING.md](TESTING.md), [docs/SECURITY.md](docs/SECURITY.md) |

## Contributing and licence

Contributions, bug reports, and architecture discussions are welcome via [GitHub issues](https://github.com/NijoP/electronics-agent-kit-new-prototype/issues) and pull requests ([CONTRIBUTING.md](CONTRIBUTING.md)).

Licensed under the [O'Saasy License](LICENSE) (free to use, modify, and self-host; commercial SaaS resale of EAK itself is restricted). Third-party notices: [third_party/licenses/](third_party/licenses/), [LICENSING.md](LICENSING.md).
