# Headless SDK Boundary & Crate Layering

EAK separates its deterministic electronics engineering kernel from desktop UI, terminal hosting, and AI provider layers.

## Canonical Headless Entrypoints

All headless CLI and MCP functionality lives in `crates/eak-harness`:

- **`eak`** (`crates/eak-harness/src/bin/eak.rs`): Headless CLI for project inspection, typed command execution, ERC/DRC/release gates, and manufacturing export.
- **`eak-mcp`** (`crates/eak-harness/src/bin/eak-mcp.rs`): Model Context Protocol (MCP) stdio server exposing the identical typed tool registry over the shared `eak_runtime::Engine`.

There is no separate `apps/cli` crate; both desktop (`apps/desktop`) and headless (`eak`, `eak-mcp`) interfaces drive the exact same `eak_runtime::Engine::execute` path.

## Crate Layering Invariant

The core engineering kernel crates must remain 100% independent of UI, terminal, and AI agent crates:

- **Kernel crates**: `eak-core`, `eak-engineering`, `eak-validation`, `eak-manufacturing`, `eak-runtime`
- **Forbidden dependencies in kernel crates**: `tauri`, `eak-desktop`, `eak-terminal`, `eak-intelligence`, `eak-agents`
- **Harness crate (`eak-harness`)**: may depend on kernel crates and `eak-intelligence`, but must never depend on `tauri` or `eak-desktop`.

CI enforces this invariant on every pull request via `scripts/check-engine-boundary.sh`.

## Schema Migration Guarantee

`crates/eak-core/src/migrate.rs` upgrades `EAK-IR` documents sequentially from `v1` through `v11` (`SCHEMA_VERSION = 11`) with idempotent re-migration and byte-stable serialization round-trips.
