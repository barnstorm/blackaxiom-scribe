# Conditional Narrative Graph Authoring Studio

## Authoring environment, content compiler, analysis tools, and runtime integration

Version 0.1 — Implementation specification

## 1. Purpose

Implement an engine-independent authoring environment for Conditional Narrative Graph (CNG) content. Enable authors to create, validate, compile, test, inspect, and distribute narrative and conditional progression definitions.

Support narrative arcs, quests, encounters, campaigns, technology trees, turn procedures, tutorials, achievements, and other conditional progression structures. Use the same CNG runtime semantics for each application. Do not require a fictional setting, physical world, game engine, or autonomous agent engine.

Use `shall` for mandatory requirements, `should` for recommended requirements, and `may` for permitted alternatives. Requirement IDs shall remain stable. Examples define reference test content.

## 2. Design objectives

- AUT-001: The editor shall operate without PWSE or A-Life installed.
- AUT-002: The editor shall use the public CNG validation and evaluation contracts as its semantic authority.
- AUT-003: Authors shall be able to edit every supported declarative definition without writing executable code.
- AUT-004: Authors shall be able to inspect and edit the canonical source outside the graphical editor.
- AUT-005: Compilation shall produce portable, versioned packages independent of editor layout and host engine.
- AUT-006: Validation shall identify the definition and source location of each diagnostic.
- AUT-007: The studio shall support deterministic standalone tests, replay, and isolated counterfactual execution.
- AUT-008: A live inspection session shall not mutate an engine unless an operator issues an authorized command.
- AUT-009: No editor dependency shall be required in a deployed CNG runtime.
- AUT-010: The editor shall support both small procedural graphs and large projects with concurrent graph instances.

## 3. Components and ownership

| Component | Responsibility |
|---|---|
| `cng-authoring-core` | Document model, edit transactions, references, undo, project management |
| `cng-schema-service` | Schema metadata, signatures, provider capability discovery |
| `cng-compiler` | Validation, lowering, dependency indexes, portable content artifacts |
| `cng-analysis` | Static analysis, bounded exploration, batch analysis, regression tests |
| `cng-studio` | Graphical editor and inspection interface |
| `cng-cli` | Headless project operations and build automation |
| `cng-debug-adapter` | Runtime inspection and authorized controls |
| `cng-runtime` | Existing CNG native library; authoritative evaluation and progression |

```mermaid
flowchart TD
 U[Studio UI] --> A[Authoring core]
 L[CLI] --> A
 A --> S[Schema service]
 A --> C[Content compiler]
 C --> V[CNG runtime validation]
 C --> P[Portable content package]
 P --> R[CNG runtime]
 A --> T[Analysis and test runner]
 T --> R
 T --> W[Reference or external world provider]
 U --> D[Debug adapter]
 D --> R
```

The studio shall own source documents, editor preferences, layout, edit history, and test definitions. The runtime shall own live graph instances, occurrences, bindings, obligations, requests, and narrative history. The world provider shall own authoritative world state. A live inspector shall not modify internal runtime records.

## 4. Project structure

```text
project/
  project.cng.json
  packs/
    base/
      manifest.json
      graphs/
      arcs/
      nodes/
      edges/
      roles/
      constraints/
      outcomes/
      obligations/
      assertions/
      presentation/
  providers/
    reference-world.json
    capabilities.json
  tests/
    fixtures/
    scenarios/
    regressions/
  editor/
    layouts/
  build/
  cng.lock
```

The project manifest shall declare project ID, format version, pack roots, dependency sources, provider profiles, target CNG versions, build profiles, and default test configuration. Use qualified IDs for definitions. Resolve dependencies before editing or compilation. Pin dependency versions and hashes in `cng.lock`.

Store semantic definitions separately from graphical layout, transient selection, and generated build files. Do not include absolute machine paths in portable packages. Use relative paths with normalized separators. Reject paths that escape the project root. Preserve stable definition IDs during file moves, renames, and layout changes.

## 5. Source documents and edit transactions

Use the CNG content schemas as the canonical semantic source. Support JSON and YAML source import. Select JSON as the reference canonical output format. Preserve unknown optional extension fields. Reject duplicate keys and unsupported required fields. Do not silently discard imported content.

Each document shall contain a stable qualified ID and schema version. Build indexes for inbound and outbound references, owner pack, source range, and definition kind. Track file content hashes. Detect external changes before saving. Present a three-way merge for conflicting edits. Do not overwrite a changed source file without an explicit resolution.

Use commands for all semantic edits. Each command shall contain command ID, affected definitions, expected document revisions, before values, and after values. Validate command structure before application. Apply a multi-document edit atomically or restore its original state. Record undo and redo history. Group drag operations into one command. A graph node deletion shall identify references and permit cancellation, explicit replacement, or authorized removal of dependent references.

Write modified documents to temporary files and verify parse results before replacement. Use a recovery journal for multi-file edits. Retain unsaved changes across a studio crash. Separate draft validity from publish validity: allow incomplete drafts, but reject a build with fatal diagnostics.

## 6. Schema service and provider profiles

Import predicate signatures, action schemas, result schemas, entity types, resource types, observer policies, and capability declarations from provider descriptors or shared content packs. A schema descriptor shall include ID, version, parameter types, result type, permitted contexts, dependency metadata, and required capabilities.

For each project, configure at least one provider profile. Profiles may use an in-memory variable provider, a semantic world model, PWSE, an external service, or a recorded transcript. Associate each profile with a capability set and mock result policy. Do not require a live service to edit definitions. Cache schema descriptors with their hashes and versions. Display when the cached descriptor differs from the active provider.

Generate parameter editors from schemas. Use explicit entity references, numeric units, enumerations, sets, expressions, and typed result fields. An extension may supply a custom editor, but it shall preserve the canonical schema and support a generic fallback form.

## 7. Workspace and graphical interface

Provide a project browser, graph canvas, property inspector, diagnostic panel, runtime/test panel, and search interface. Support keyboard navigation, accessible names, scalable text, configurable colors, and non-color status indicators.

The graph canvas shall support pan, zoom, selection, multi-selection, grouping, arc boundaries, subgraph navigation, search, and layout commands. Use virtualized rendering for large graphs. Do not evaluate runtime predicates on every pointer event. Show a summary at reduced zoom and detailed ports at increased zoom.

```text
+----------------+------------------------------------+-------------------+
| Project        | Graph: investigation               | Node inspector    |
|  Packs         |                                    |  Identity         |
|  Graphs        | [Open inquiry]                     |  Roles            |
|  Roles         |       | requires                   |  Triggers         |
|  Predicates    | [Reveal report] --invalidates-->   |  Conditions       |
|  Tests         |       |                            |  Outcomes         |
|                | [Close inquiry]                    |  Obligations      |
+----------------+------------------------------------+-------------------+
| Diagnostics | Timeline | Candidate trace | Requests | Obligations       |
+-------------------------------------------------------------------------+
```

The UI shall distinguish a graph definition from a graph instance. Display the instance ID, content hash, and frontier when inspecting a running instance. Do not display runtime occurrence counts as editable source fields.

## 8. Graph and arc authoring

Create graph definitions with ID, version, arcs, roles, nodes, semantic edges, constraints, outcome groups, default policy, and completion condition. Expose all fields defined by the runtime schema. Support templates for an observational arc, conditional quest, repeating encounter, campaign, technology tree, and turn procedure.

An arc shall group related definitions without introducing an implicit prerequisite. Graph position and visual grouping shall not determine evaluation order. Display ordering only when a semantic dependency, explicit scheduler policy, or authored procedure defines it.

Allow authors to reuse definitions through qualified references and parameterized graph context. When a template is copied, allocate new IDs or preserve references according to an explicit copy policy. Show all changed references before confirmation. Do not create accidental duplicate IDs.

## 9. Node editor

Support the existing CNG node kinds `observe`, `world_action`, `host_task`, `disclose`, and `narrative`.

| Inspector section | Required fields |
|---|---|
| Identity | ID, version, arc, kind |
| Binding | Role references, scope, replacement requirements |
| Activation | Triggers, eligibility, invalidation, lifecycle applicability |
| Selection | Control policy, priority, cost, exclusion keys |
| Repetition | Scope, maximum count, cooldown, reset policy |
| Timing | Deadline, timeout, allowed disposition |
| Effects | Start effects, typed requests, result schemas |
| Outcomes | Named outcome conditions and effects |
| Recovery | Retry, suspension, substitution, failure, invalidation |
| Obligations | Creation and disposition rules |
| Access | Observer and audience visibility policies |

Display only context-valid fields by default. Make the complete definition available through a structured or source editor. Reject an unsupported effect or missing result schema at validation. Do not permit an observe node to request repetition of an observed world occurrence.

Show node lifecycle in an instance view. Distinguish a definition, candidate binding, selected occurrence, pending request, and terminal outcome. Display repeat counts by configured scope. Show the current deadline and its logical time unit.

## 10. Semantic edge editor

Support all existing CNG edge kinds: `requires`, `enables`, `excludes`, `invalidates`, `suspends`, `resumes`, `escalates`, `resolves`, and `recontextualizes`.

The edge inspector shall specify source node, source outcome filter, target, operation, instance scope, and occurrence correlation rule. Display an edge label and a distinct marker. Do not infer edge semantics from drawing direction alone. Show whether an edge is a dependency condition or an effect executed after a matching occurrence.

Provide correlation choices for same binding, latest matching occurrence, any matching occurrence, and explicit occurrence. Require an explicit choice when repeated nodes make the reference ambiguous. For suspension and resumption, show the named token. A resume edge shall not remove an unrelated token.

## 11. Condition and trigger builder

Use a typed expression tree, not unrestricted text execution. Support `all`, `any`, `not`, equality, ordered comparisons, membership, existence, bounded count, and registered predicates. Generate operand controls from signatures. Display argument types and return types. Validate references and type compatibility during editing.

Use the runtime three-valued truth semantics. Display `true`, `false`, and `unknown` separately. Show missing values, unavailable providers, redacted inputs, evaluation errors, and the source revision. Do not treat unknown as false in a negation. Do not authorize effects or disclosures from unknown conditions.

Separate triggers from conditions. A trigger requests evaluation; it does not establish eligibility. Display dependency subscriptions and time-based triggers. Require explicit selection of current-state or historical-event input for historical triggers. Show matched event identity and consumption scope.

Provide a condition preview against a selected immutable fixture or recorded frontier. Preview shall use the runtime evaluator and shall not consume random values or change live state.

## 12. Role and binding editor

Support fixed, context, dynamic, inherited, and collective binding modes. Expose entity type, cardinality, selection predicate, ranking expression, scope, distinctness constraints, availability requirements, and replacement policy.

Provide a role preview that queries candidate entities from the selected provider and uses the runtime binding procedure. Display candidate counts, rejected candidates, reason codes, ranked assignments, and search completeness. Display `BINDING_SEARCH_LIMIT` when the configured limit is reached. Do not classify a partial search as proof of no valid assignment.

For collective roles, display ordered members and cardinality bounds. For inherited roles, show the source occurrence and correlation. For replacement, show current binding, available replacements, and active requests that prevent reassignment. A binding shall not grant execution authority or guarantee participant cooperation.

## 13. Policies, arbitration, and constraints

Expose observational, emergent, hybrid, directed, and scripted control policies. Display the permitted intervention classes of the selected policy. Allow graph defaults and authorized per-node overrides.

Expose hard constraints, soft ranking terms, priority, cost, budgets, exclusions, repetition limits, deadlines, and escalation policies. Hard constraints shall not be converted into ranking penalties. Provide a scheduler preview using the runtime's candidate evaluation and selection contracts.

Show candidate score components, evaluated alternatives, tie-break outcome, budget consumption, reservation status, and deferred reasons. Distinguish blocked from deferred. Show diagnostic truncation. Do not invent a score for an unevaluated alternative.

## 14. Obligations, outcome groups, and assertions

Provide an obligation table with creation condition, responsible scope, deadline, escalation, authorized dispositions, and terminal policy. Link each disposition to the node or outcome that can establish it. Show open obligations and the condition that prevents closure.

Provide an outcome-group editor with minimum and maximum accepted outcome counts, eligible member outcomes, resolution scope, and terminal policy. Validate graph completion against required groups and obligations. A completed node shall not imply a resolved graph.

Support narrative assertions, interpretations, recontextualization, audience disclosures, and acknowledgment. Distinguish world facts, observer beliefs, narrative assertions, and disclosure records. Do not change world history through assertion editing. Render source and replacement interpretations as linked records. Enforce visibility in previews and exported diagnostic reports.

## 15. Requests and procedural progression

Edit world-action and host-task requests through registered action signatures. Expose issuer, actor, target, parameters, required authority, effective time, result schema, expiry, cancellation, and outcome mapping. Validate required provider capabilities. Map terminal receipts to named node outcomes. A queued receipt shall remain nonterminal.

Support conditional progression templates for non-narrative applications. The baseline template shall use explicit graph context, bounded repetition, event triggers, completion predicates, and named outcomes. More complex procedures may require nested instances, interruption, or dynamic schedule operations. Register such operations as versioned provider/runtime extensions; reject a package that requires an extension absent from its target. Do not implement new runtime semantics in the editor alone.

## 16. Compiler pipeline

```mermaid
flowchart LR
 A[Source] --> B[Parse]
 B --> C[Resolve references]
 C --> D[Type check]
 D --> E[Runtime validation]
 E --> F[Lower and index]
 F --> G[Encode package]
 G --> H[Verify and publish]
```

The compiler shall perform these steps in order:

1. Read the project manifest and dependency lockfile.
2. Parse sources into typed syntax trees. Preserve source ranges.
3. Resolve qualified IDs, extension signatures, dependency versions, and overrides.
4. Check types, capability requirements, and all required fields.
5. Invoke CNG content validation against the target schema and provider profile.
6. Build dependency indexes, stable symbol tables, and expression representations.
7. Generate a portable package and source map.
8. Load the package through the target runtime validator.
9. Compare the package's semantic hash against the expected canonical model.
10. Publish only after all mandatory checks pass.

Use stable symbol allocation independent of file enumeration order. Do not use timestamps, absolute paths, layout coordinates, or random values as semantic build inputs. Cache compilation units by source hash, dependency hash, compiler version, and target profile. Invalidate dependent units when signatures change. A clean build and an incremental build shall produce the same semantic package.

## 17. Portable package and intermediate representation

Provide a canonical declarative package as the baseline runtime input. An optimized binary package may contain typed expression instructions, interned symbols, dependency indexes, and compact immutable tables. The binary format is an additional CNG runtime loader capability. Negotiate support before using it. Keep a canonical source-based fallback.

| Package section | Contents |
|---|---|
| Header | Magic, format version, runtime compatibility, section directory |
| Manifest | Pack IDs, versions, hashes, dependencies, capability requirements |
| Symbols | Stable definition identifiers and typed references |
| Definitions | Graphs, nodes, roles, edges, constraints, outcomes, obligations |
| Expressions | Typed intermediate representation and predicate signatures |
| Dependencies | Event, fact, role, and time dependency indexes |
| Source map | Definition ID and instruction-to-source mapping |
| Integrity | Section lengths, hashes, package hash |

Specify byte order, integer widths, alignment, section bounds, and encoding for the binary format. Verify lengths before allocation. Reject malformed instructions, invalid references, unsupported opcodes, and incompatible versions. Do not execute arbitrary native code from a content package.

A typed expression program shall preserve CNG three-valued logic, evaluation errors, visibility, dependencies, and work accounting. Use side-effect-free operations. Bound stack depth, instruction count, and extension query cost. Short-circuit only when the runtime semantic and diagnostic contract permits it. Test expression results against the canonical interpreter for all truth combinations and missing data cases.

Keep source maps optional in production packages. Do not remove information required for deterministic execution. The editor shall not be required to load or execute a package.

## 18. Validation and diagnostics

Return machine-readable diagnostics with severity, code, definition ID, source URI, source range, related references, target profile, and suggested repair when available. The UI shall navigate to the relevant field or expression. The CLI shall return a nonzero result for fatal validation failures.

Validate schemas, identifiers, references, action parameters, result schemas, capability declarations, role cardinalities, visibility, repeat policies, outcome mappings, required obligation dispositions, and graph terminal conditions. Build strongly connected components for prerequisite analysis. Identify prerequisite cycles without a valid entry. Permit bounded repeating or delayed cycles. Do not reject every graph cycle.

Detect statically contradictory conditions when supported by the typed expression model. Identify disconnected definitions, impossible outcome groups, and orphan obligations. Distinguish fatal errors from warnings and informational findings. A quick fix shall be a proposed edit transaction. Do not automatically change authorial intent.

## 19. Reachability analysis

Use the existing CNG analysis classifications:

| Classification | Meaning |
|---|---|
| `structurally_unreachable` | Graph structure establishes a proof of no path |
| `proven_unreachable` | A declared bounded model establishes impossibility |
| `witnessed_reachable` | A valid trace reaches the target |
| `not_observed` | No sampled execution reaches the target |
| `unknown` | Model or budget is insufficient |

Display model assumptions, initial state, search horizon, work bounds, and proof or witness references. Treat opaque predicates as unknown unless a verified analysis contract is available. A search timeout shall not establish impossibility. Permit the author to inspect and replay a witness path. Do not conflate structural reachability with world feasibility.

## 20. Test scenario authoring

Each scenario shall define the content hash, provider profile, initial fixture or checkpoint, seed, graph instances, input sequence, simulated host policy, logical horizon, work limits, and assertions.

```yaml
id: tests:inquiry_witness_replacement
provider: reference_world
seed: 4401
fixture: fixtures/inquiry.json
instances:
  - graph: example:inquiry
    context: {region: region:1}
inputs:
  - {tick: 2, type: fixture.remove_entity, entity: individual:7}
  - {tick: 4, type: fixture.publish_report, entity: individual:9}
assertions:
  - {op: binding_is, role: example:witness, entity: individual:9}
  - {op: obligation_disposed, id: example:account_for_report}
  - {op: no_duplicate_request}
limits: {ticks: 100, work: 50000}
```

Fixture input types shall be declared by the selected test provider. Do not imply that the example input types are standard PWSE commands. Validate each scenario before execution. Execute through the same runtime and provider contracts as a deployed application. Distinguish assertion failure, runtime failure, and incomplete execution due to budget or missing responses.

Provide deterministic mocks for time, provider events, world actions, host tasks, presentation acknowledgments, and failures. Test refusal, delayed response, unavailable binding, duplicate receipt, invalidation, and save/restore. Do not allow mocks to alter live providers.

## 21. Debugger and inspector

Implement a read-only debug connection through the public CNG APIs. Expose graph, conditions, roles, timeline, scheduler, obligations, requests, and outcomes views. Support selecting an instance and a recorded frontier. Label current evaluations separately from historical traces.

The timeline shall align world events, narrative events, and disclosure events through logical time and causal references. Keep each journal's sequence separate. Permit filtering by entity, occurrence, graph, event type, operation, and correlation ID. Show missing history and redacted data without inventing causal links.

Expose runtime `explain_candidate` and `explain_selection` results in structured views. Display eligibility status, predicate tree, bindings, failed gates, score components, work budget, and reason codes. Generate explanation text from structured traces. Do not use generated text as semantic evidence.

Support authorized pause, step, resume, and administrative commands through the host or coordinator. Separate inspect-only permissions from control permissions. Do not advance the world when selecting a graph or changing a display filter. A breakpoint shall stop at a supported committed or resumable boundary. Do not suspend an external authority without its consent. Record all control commands.

## 22. Replay and counterfactual workbench

Load compatible CNG and provider checkpoints. Validate content hashes and history cursors. Restore an isolated analysis domain. Supply recorded inputs and host results. Verify hashes at specified boundaries. Report the first divergent event, state, revision, and input.

For counterfactual execution, clone the baseline checkpoint, record the changed content or input, use a branch-local provider and host, run within bounds, and compare terminal outcomes. Block live dispatch at the transport boundary. Do not reuse a recorded result for a different task or binding. Supply a declared analysis policy or mark the branch incomplete.

Show baseline and alternate timelines side by side. Highlight changes to bindings, occurrence selection, intervention requests, obligations, and outcomes. Keep each run's content version and model assumptions available. Export reproducible analysis manifests.

## 23. Batch simulation and coverage

Accept explicit seeds, initial fixtures, provider configurations, input policies, horizons, and work budgets. Run independent analysis domains in parallel. Aggregate results in stable seed order. Preserve each run's result classification.

Report completed, failed, and incomplete runs separately. Measure node occurrence counts, named outcomes, role binding failures, obligation dispositions, intervention counts, time to milestone, and coverage of reachable definitions. Provide distributions rather than only averages. Record sample size and seed ranges. Do not treat zero observations as proof of impossibility.

Allow a failed or unusual run to become a regression fixture. Export its initial state, input transcript, seed, content hashes, and result. Keep statistical reports distinct from formal reachability proofs.

## 24. Version control, migration, and collaboration

Store semantic definitions in diffable source files. Use stable IDs and canonical serialization. Provide semantic diffs for nodes, edges, predicates, roles, policies, and obligations. Separate layout-only changes. Support dependency upgrades with an impact report before applying them.

For schema migration, operate on a copy, apply registered migrations in version order, validate the result, and retain the original. Preserve stable IDs and historical event meanings. For runtime hot reload, require a compatible migration plan and an authorized synchronization barrier. Pin existing instances to their original content when migration is unavailable. Do not discard pending requests or unresolved obligations during an upgrade.

Support external version control through file-based workflows. A collaborative editing service may implement revision-aware transactions. Do not require a proprietary project database or network service for normal editing and builds.

## 25. CLI and automation

Provide the following commands with documented exit codes and JSON output. These commands are the reference CLI surface.

```text
cng project init <path>
cng validate <project> --profile <id>
cng compile <project> --target <version> --out <path>
cng analyze <project> --graph <id> --config <path>
cng test <project> --scenario <id>
cng batch <project> --config <path>
cng replay <checkpoint> --inputs <path>
cng diff <package-a> <package-b>
cng inspect <package>
cng migrate <project> --to <version>
```

Return exit code 0 for success, 1 for validation or assertion failure, 2 for invalid arguments or incompatible configuration, and 3 for incomplete or infrastructure failure. Include a structured result with diagnostic codes, hashes, and artifact paths. Support cancellation and finite work limits. Do not require the GUI to compile, validate, test, or replay content.

## 26. Performance and security

Use a native authoring core and compiler. The GUI may use a desktop or browser-based frontend connected to a local core. Keep GUI toolkit dependencies outside runtime packages. Use background worker jobs within the application for validation and analysis. Cancel obsolete jobs when source revisions change. Never publish a stale build as current.

Virtualize large lists and graph canvases. Index references and dependencies. Use incremental validation for edits and full validation before publication. Enforce limits on file size, definition count, expression depth, graph search, package size, and worker memory. Display progress and permit cancellation for long analysis jobs.

Treat source, imported packs, provider descriptors, and remote traces as untrusted data. Reject path traversal, malformed encodings, invalid package offsets, and executable content outside an approved trust boundary. Do not run extension code simply to open a project. Separate author credentials from runtime credentials. Redact restricted information in shared reports.

## 27. Reference projects

1. Conditional inquiry: dynamic witness and reviewer binding, disclosure, refusal, substitution, required disposition.
2. Metroidvania: generator state, access conditions, persistent encounters, alternate completion paths.
3. RTS campaign: territorial objectives, conditional milestones, multiple resolutions, concurrent arcs.
4. Abstract game: nonspatial state, turn and round progression, conditional victory. Use registered procedural extensions for interrupts or dynamic phase changes if required.
5. Standalone narrative: variable provider and mock host, no PWSE or A-Life.

Each reference project shall include editable source, provider schemas, automated tests, expected outcomes, and a portable compiled package. Run the same compiled package in the headless harness and an independent host adapter.

## 28. Acceptance tests

| ID | Test | Acceptance condition |
|---|---|---|
| S-01 | Standalone authoring | Create and compile a graph without PWSE or A-Life |
| S-02 | Schema coverage | All baseline node, role, edge, obligation and outcome fields are editable |
| S-03 | Round trip | Import and export preserve canonical semantic hash |
| S-04 | Layout isolation | Move nodes without changing runtime package semantics |
| S-05 | Atomic edit | Failed multi-file edit preserves original documents |
| S-06 | Undo | Undo and redo restore expected document hashes |
| S-07 | External conflict | External file changes are detected before save |
| S-08 | Reference repair | Rename updates authorized references without ID duplication |
| S-09 | Typed expressions | Invalid operands fail validation at their source range |
| S-10 | Truth semantics | Preview and runtime agree for true, false and unknown |
| S-11 | Edge semantics | Each semantic edge maps to the correct runtime definition |
| S-12 | Role search | Partial search reports a limit rather than impossibility |
| S-13 | Constraints | Hard constraints cannot be bypassed by ranking |
| S-14 | Obligations | Graph cannot resolve with an undisposed required obligation |
| S-15 | Cycles | Valid bounded cycles pass; impossible prerequisite cycles are identified |
| S-16 | Deterministic build | Clean and incremental builds produce equal semantic hashes |
| S-17 | Package portability | Same package loads into two independent host adapters |
| S-18 | Binary parity | Optimized and canonical packages produce equal traces when binary loading is enabled |
| S-19 | Malformed package | Invalid sections and opcodes are rejected |
| S-20 | Debug isolation | Inspection does not change runtime hash or random state |
| S-21 | Historical trace | Candidate explanation identifies the recorded frontier |
| S-22 | Replay | Same checkpoint and input transcript reproduce hashes |
| S-23 | Counterfactual | Alternate branch cannot mutate the baseline or dispatch live requests |
| S-24 | Batch classification | Incomplete runs remain distinct from failures and successes |
| S-25 | Reachability | Exhausted search reports unknown or not observed, not proven unreachable |
| S-26 | Visibility | Unauthorized trace values remain redacted in UI and export |
| S-27 | CLI parity | GUI and CLI use the same compiler and validator |
| S-28 | Migration | Incompatible migration preserves original source and checkpoint |
| S-29 | Optional extensions | Unsupported required extension prevents build or activation |
| S-30 | Recovery | Crash recovery restores uncommitted edits without corrupting sources |

## 29. Implementation sequence

1. Implement project model, schemas, stable IDs, document commands, and reference indexes.
2. Implement CLI validation and canonical package compilation against the native CNG runtime.
3. Implement graph canvas, property inspector, condition builder, role editor, and semantic edges.
4. Implement obligation, outcome, policy, request, and provider-profile editors.
5. Implement standalone test runner and deterministic fixtures.
6. Implement runtime debugger, timeline, explanations, and authorized controls.
7. Implement reachability analysis, replay, counterfactual execution, and batch reports.
8. Implement optional binary package format and runtime loader. Verify semantic parity before enabling deployment.
9. Implement migration, semantic diffs, recovery, packaging, and reference projects.
10. Profile large graphs and analysis workloads. Optimize measured bottlenecks.

## 30. Definition of completion

All applicable acceptance tests shall pass. Publish the source schemas, CLI reference, runtime compatibility matrix, package format, extension contracts, and reference projects. Demonstrate complete authoring and deployment of a narrative graph and a non-narrative progression graph without a game engine. Demonstrate inspection of an integrated PWSE/A-Life/CNG session through the shared SDK. The CNG runtime shall remain independently distributable without the studio.
