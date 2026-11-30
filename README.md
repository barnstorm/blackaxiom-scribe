# BlackAxiom SCRIBE

Engine-independent Conditional Narrative Graph (CNG) Authoring Studio: authoring core, schema service, deterministic compiler (canonical JSON + verified binary `CNGB` format), static validator, reachability analyzer, scenario & batch runner, read-only debugger/counterfactual workbench, `cng` CLI, and multi-workspace local Web Studio (`cng studio`).

Depends only on `blackaxiom-nexus` and `blackaxiom-omen` (`AUT-001`, `AUT-009`). Never depends on Godot or any other game engine.

## Build, Test & Run

```powershell
# Run full acceptance suite (S-01..S-30 + Studio API)
cargo test

# Launch the multi-workspace SCRIBE Studio in your browser at http://127.0.0.1:7878
cargo run --bin cng -- studio --port 7878 --template settlement

# Headless CLI commands
cargo run --bin cng -- validate settlement
cargo run --bin cng -- compile settlement ..\blackaxiom-game\packs\settlement.cngb
cargo run --bin cng -- analyze inquiry example:inquiry example:reveal_report
cargo run --bin cng -- inspect ..\blackaxiom-game\packs\settlement.cngb
```

## Five Dedicated Studio Workspaces

Use the **Project Profile** selector (`Full BlackAxiom`, `OMEN + Symbols`, `OMEN Standalone`) to enable only the workspaces your project uses:

1. **`1. OMEN Graphs`** *(always active)* — Graph list, `+ Add Node` / `+ Link Edge` toolbar, interactive drag canvas (isolated to `LayoutDoc` so node moves never alter `semantic_hash` or `package_hash`), Node Inspector with atomic `apply_edit` + `Undo`/`Redo`, and Diagnostics / 3-Valued Explain / Reachability dock.
2. **`2. Shared Symbols`** *(optional)* — Cross-engine contract registry for Event Types, Resource Types, Provider Capabilities, and Entity Types.
3. **`3. EDICT World`** *(optional)* — Authoritative world definitions and EDICT domain profile view.
4. **`4. ORACLE / ANIMUS`** *(optional)* — Decision providers and persistent agent archetype view.
5. **`5. Testbench`** *(always active)* — Controllable world fixture inputs (injected event, trust score) with live 3-valued `explain_candidate` evaluation and bounded reachability checks.
