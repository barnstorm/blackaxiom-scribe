# BlackAxiom SCRIBE

Conditional Narrative Graph (CNG) Authoring Studio: authoring core, schema service, deterministic compiler (canonical JSON + verified binary `CNGB` format), static validator, reachability analyzer, scenario & batch runner, read-only debugger/counterfactual workbench, `cng` CLI, and local Web Studio UI (`cng studio`).

Depends only on `blackaxiom-nexus` and `blackaxiom-omen` (`AUT-001`, `AUT-009`). Never depends on Godot or any other game engine.

## Studio Architecture Plan

SCRIBE uses a **local Web UI served directly by the Rust `scribe` core** (`cng studio`, zero Node build step, Tauri-ready for native desktop packaging) with **three clearly delineated tiers** so standalone OMEN users never have to enable world/agency tooling:

1. **OMEN Graph Studio (Core — always enabled)**:
   - Interactive SVG node-graph canvas with pan/drag updating `LayoutDoc` only (never altering `semantic_hash` or compiled `package_hash`).
   - Node, Edge, Role, Obligation, and Typed 3-Valued Condition inspector with atomic `apply_edit` + exact-hash `undo`/`redo`.
   - Live **"Why Didn't It Fire?"** (`explain_candidate`) 3-valued leaf traces (`true` / `false` / `unknown`) and bounded **Reachability Analysis**.
   - One-click **`Compile .cngb`** exporting verified binary packages for hot-reload into any host engine (including `blackaxiom-game`).
2. **Shared Symbol Table (Optional toggleable module)**:
   - Cross-engine symbol registry (event types, resources, entity types, capabilities, extensions) to catch cross-engine ID drift at compile time.
3. **EDICT / ORACLE / ANIMUS Module Panel (Optional toggleable module)**:
   - Cleanly separated view for world rules and agency profiles; toggled off for standalone OMEN-only packs (`AUT-001`).

## Usage

```powershell
# Launch the interactive SCRIBE Studio in your browser at http://127.0.0.1:7878
cargo run --manifest-path blackaxiom-scribe/Cargo.toml --bin cng -- studio --port 7878 --template settlement

# Headless CLI automation
cargo run --manifest-path blackaxiom-scribe/Cargo.toml --bin cng -- validate settlement
cargo run --manifest-path blackaxiom-scribe/Cargo.toml --bin cng -- compile settlement ../blackaxiom-game/packs/settlement.cngb
cargo run --manifest-path blackaxiom-scribe/Cargo.toml --bin cng -- analyze inquiry example:inquiry example:reveal_report

# Run full acceptance suite (S-01..S-30 + Studio API)
cargo test --manifest-path blackaxiom-scribe/Cargo.toml
```

## Implemented Modules

- **Authoring Core (`scribe::project`)**: `AuthoringProject`, `LayoutDoc` isolation (`S-04`), atomic multi-document edits (`S-05`), undo/redo (`S-06`), external conflict detection (`S-07`), safe `rename_definition` (`S-08`), crash-recovery journal (`S-30`), semantic diff, and copy-based migration (`S-28`).
- **Compiler & Binary IR (`scribe::compiler`)**: `SchemaRegistry` (`S-29`), deterministic `Compiler::compile` validated via `omen::OmenDomain::validate_content` (`AUT-002`), impossible prerequisite cycle detection (`S-15`), `PortablePackage` JSON + verified `CNGB` binary codec (`S-16`–`S-19`).
- **Analysis, Scenarios, Batch & Debugger (`scribe::analysis`)**: `run_scenario`, `run_batch` (`S-24`), `DebugAdapter` (read-only explanations `S-20`/`S-21`, observer-redacted timeline `S-26`, counterfactual compare `S-23`, reachability `S-25`).
- **Studio Server & UI (`scribe::studio`, `src/studio_ui.html`)**: Local HTTP/JSON API (`/api/state`, `/api/load_template`, `/api/layout`, `/api/edit_node`, `/api/undo`, `/api/redo`, `/api/symbols`, `/api/compile`, `/api/explain`, `/api/analyze`) + embedded single-page studio frontend.
