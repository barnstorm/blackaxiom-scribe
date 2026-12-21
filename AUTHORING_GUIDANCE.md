# BlackAxiom — Authoring Architecture and Experience Guidance

> **Note added 2026-11-30 (not part of the original text).** One point below was superseded by a later decision:
> authoring is **one application, SCRIBE, with a view per engine over one project**, not a separate application
> per engine. A symbol created in one view is available in the others. "Standalone" means a project that uses
> one module needs no content from the others, and each module's exported package loads with that engine alone.
> Where this document says each engine has its own authoring application, read "its own view". The rest of the
> text is as written.

**Status:** Proposed cross-project implementation guidance  
**Scope:** EDICT, ANIMUS, OMEN/SCRIBE, ORACLE, NEXUS, and future authoring applications  
**Audience:** Product designers, developers, maintainers, and automated implementation agents

## 1. Purpose

BlackAxiom provides composable machinery for the definition, execution, and analysis of stateful systems, situated agency, decision procedures, and conditional developments. Games are an important application of this machinery. Games are not its exclusive application.

The authoring applications shall make the capabilities of each engine accessible through workflows specific to its mission. They shall remain independently useful. They shall exchange symbols, schemas, definitions, fixtures, and compatible content without requiring the other authoring applications to be installed.

This document supplements the engine and authoring specifications. It does not replace their runtime semantics. Where this document proposes a capability not supported by an existing runtime, implement the necessary versioned extension before enabling that capability in an editor.

Use **shall** for mandatory requirements, **should** for recommended practices, and **may** for permitted alternatives. The writing convention is inspired by ASD-STE100. Requirement identifiers are stable.

## 2. Fundamental design principles

- AA-001: Organize each application around the problem that its user needs to solve, not around the internal representation of the engine.
- AA-002: Give each application a complete standalone workflow from creation to verification and export.
- AA-003: Use shared semantic contracts. Do not impose one common domain model or one common editing workflow.
- AA-004: Permit content from one application to participate in another application through explicit, typed references.
- AA-005: Do not require a game engine, fictional setting, physical environment, or graphical representation.
- AA-006: Keep creation, analysis, testing, and runtime inspection within the scope of each editor. Do not reduce authoring to the entry of text or the construction of a diagram.
- AA-007: Use the target runtime as the semantic authority. Do not implement a second, incompatible version of its rules in the editor.
- AA-008: Permit developers to use the exported content through native libraries, external providers, or host-defined integrations without installing the editor.

## 3. Meaning of authoring

In BlackAxiom, authoring is the construction of executable, inspectable models. A model can describe a world, a participant, a decision procedure, or a conditional development. It can contain natural-language documentation, but its execution shall not depend on that documentation unless a declared provider implements such a dependency.

Do not interpret authoring as writing prose, creating dialogue, or arranging a predetermined sequence of events. Do not interpret a world as necessarily a map. Do not interpret an actor as necessarily a person. Do not interpret a narrative as necessarily fictional. Do not interpret a decision procedure as necessarily GOAP, a behavior tree, or a learned model.

A user shall be able to create useful models with no narrative text, no rendered objects, and no physical coordinates.

## 4. Application missions

| Target engine | Authoring mission | Primary user question |
|---|---|---|
| EDICT | Define worlds, state, relations, and rules | What can exist in this model, and how can it change? |
| ANIMUS | Define actors, capabilities, motivations, activities, and behavioral models | How can a participant act and adapt under these conditions? |
| OMEN (SCRIBE) | Define narratives, conditional developments, and progression | What can occur, under what conditions, and what establishes resolution? |
| ORACLE | Define, compose, and evaluate decision procedures | How shall a decision be made and evaluated? |
| NEXUS | Connect compatible definitions, providers, and runtimes | How can independently supplied models interoperate? |

The names DEMIURGE, EFFIGY, and AUGUR are possible names for the EDICT, ANIMUS, and ORACLE editors respectively. These names are not required. SCRIBE is the OMEN editor. NEXUS supplies common integration and semantic infrastructure; it need not provide a separate full authoring application.

### 4.1 EDICT — World and rule design

EDICT authoring shall prioritize the definition of state and the valid mechanisms of change. A world can be a physical environment, a social institution, a resource network, an abstract game state, or a modeled process.

A primary workflow shall permit the user to:

1. Define or import entity types, attributes, resources, units, relations, and operation signatures.
2. Construct entity templates and initial state instances. Define ownership and authority.
3. Define permitted operations, constraints, invariants, and applicable rule effects.
4. Define spatial or nonspatial connectivity when applicable.
5. Create a scenario with initial state, clock, inputs, and provider configuration.
6. Execute a transaction or advance the scenario. Inspect committed state, rejected operations, rule evaluations, and the event journal.
7. Verify invariants, save and replay the scenario, and export a versioned package.

Provide entity and schema browsers, template composition, property and relation tables, a resource and quantity editor, a rule and operation editor, and a state inspector. Provide topology views only where topology is relevant. Provide spatial views only where spatial data is available.

For rule-composition extensions, distinguish proposed operations, restrictions, replacements, derived state, stabilization, and committed effects. Show the actual ordering and applicable rule sources from the runtime. Do not represent rule precedence as graphical node position.

The most prominent testing surfaces should answer: Why was this operation accepted or rejected? What changed? Which rule caused that change? Was an invariant preserved?

A minimal nonspatial world shall be authorable without creating a terrain, settlement, population, actor profile, or narrative graph.

### 4.2 ANIMUS — Actor and behavior design

ANIMUS authoring shall prioritize the definition and evaluation of persistent participants. A participant can represent an individual, a collective, an automated process, or another decision subject supported by the runtime.

A primary workflow shall permit the user to:

1. Create an actor archetype and define its initial beliefs, motivations, preferences, and capabilities.
2. Define goals, activities, commitments, and relevant action signatures.
3. Select decision providers and define the conditions under which they participate.
4. For GOAP, define preconditions, predicted effects, cost, duration, and execution bindings. Associate these definitions with goals and actor capabilities.
5. Create an actor instance and a test environment. Set available observations, resources, and execution outcomes.
6. Run the actor. Inspect goal selection, planning alternatives, current commitments, active actions, and observed results.
7. Modify the profile, compare behavioral traces, test interruption and recovery, and export the archetype and behavior package.

Provide an actor composer, capability and action catalog, motivation editor, belief inspector, goal and activity editor, decision profile editor, and scenario runner. A GOAP action should be editable as a typed operation with preconditions and predicted effects. A planning dependency view may show how actions establish conditions for other actions. Do not require the author to draw the plan that the runtime is responsible for discovering.

Distinguish an actor archetype from an actor instance. Distinguish predicted effects from authoritative effects. Distinguish observations from beliefs. Distinguish a decision proposal from an execution result.

Support single-actor and multi-actor test scenarios. Where the runtime supports them, expose fidelity, delegation, collective agency, and persistent activity transitions. The user shall be able to test a GOAP actor against a small local environment without installing EDICT, ORACLE, or OMEN. A developer shall also be able to test an actor that delegates decisions to a game-native or external provider.

The most prominent testing surfaces should answer: Why did this participant select this goal? Why did it choose this action? What prevented the plan? How did the result change subsequent behavior?

### 4.3 SCRIBE — Narrative and conditional development design

SCRIBE shall prioritize the construction and analysis of narratives and conditional progression models for OMEN. Narrative is a first-class use case. Non-narrative progression is also a first-class use case.

A primary workflow shall permit the user to:

1. Describe the intended development or resolution. Create a graph and relevant arcs or contextual groupings.
2. Define participant roles, binding requirements, triggers, and conditions.
3. Define developments, relationships between developments, obligations, constraints, policies, and outcomes.
4. Specify what the runtime may observe, request, disclose, or direct through supported intervention contracts.
5. Supply an initial fixture, event sequence, reference provider, or compatible external model.
6. Execute the graph. Inspect eligibility, candidate bindings, selection, occurrences, unresolved obligations, and outcomes.
7. Investigate alternate trajectories, test reachability within declared limits, compare results, and compile the graph for OMEN.

Provide a graph canvas, an arc and role browser, a condition builder, an obligation and outcome editor, an occurrence timeline, a candidate explanation view, and a simulation and analysis workbench. A narrative outline may supplement the graph. Do not make an outline, sequence of scenes, or dialogue tree the required entry point for all projects.

The canvas shall show semantic edges, not merely visual connections. Distinguish definitions, eligible candidates, actual occurrences, and terminal outcomes. A role is a contextual participation requirement, not necessarily a named individual. A development can recognize a condition that arises independently of OMEN. A completed occurrence does not necessarily establish successful resolution of the graph.

SCRIBE shall support observational, emergent, hybrid, directed, and scripted models according to the OMEN runtime contract. Do not make all developments scripted. Do not remove directed or scripted development capabilities in an attempt to make every model emergent.

The most prominent testing surfaces should answer: Why can this development occur? Why is it blocked? Who can fulfill this role? Which conditions remain unresolved? What alternative outcomes are possible under the stated model?

### 4.4 ORACLE — Decision design

ORACLE authoring shall prioritize the composition, configuration, and evaluation of decision procedures. Do not require an ANIMUS actor to use an ORACLE algorithm directly.

A primary workflow shall permit the user to define a decision context and result schema, select or register providers, configure algorithms and budgets, construct a pipeline when required, supply test problems and evaluation criteria, execute decisions, inspect available explanations, compare providers, and export the configuration.

Provide algorithm-specific interfaces. A utility evaluator needs criteria and curves. An adversarial search provider needs a legal-action model and evaluation function. A constraint solver needs variables, domains, and constraints. A custom provider needs a contract and capability configuration. Do not reduce these to identical generic graph nodes.

Distinguish provider-supplied explanations from measured outcomes. Do not invent internal reasoning for opaque external providers. Display unavailable explanations explicitly.

The most prominent testing surfaces should answer: What was the decision problem? What alternatives were considered? What budget was used? Which provider produced the result? How does the result compare with an alternative provider?

### 4.5 NEXUS — Integration and shared semantic contracts

NEXUS shall provide the contracts and services necessary for compatible definitions and providers to interoperate. It shall not become the owner of the domain semantics of the other engines.

Provide shared schema discovery, package manifests, dependency resolution, symbol indexing, compatibility checks, provider descriptors, and binding contracts. Expose these functions to each editor through a local interface and optional integration tooling. A project shall not require a central server or a running NEXUS service merely to open and edit its local content.

An optional integration workspace may assist the user with package composition, symbol mappings, provider selection, authority scopes, and cross-runtime inspection. It shall not replace the domain-specific editors.

## 5. Standalone operation and cross-pollination

- AA-010: Each editor shall support local definitions for the symbols and schemas needed by its standalone workflow.
- AA-011: Each editor shall support compatible external definitions through imports or bindings.
- AA-012: Importing a package shall not require installation of the application that created it.
- AA-013: Opening an existing project shall not require a live connection to an external provider when compatible pinned schemas and local fixtures are available.
- AA-014: The editor shall identify which runtime capabilities are required for compilation, testing, and deployment. Missing required capabilities shall produce an explicit diagnostic.
- AA-015: A local fixture or mock provider shall be identified as such. Results obtained against a mock shall not be reported as verification against a live provider.
- AA-016: Users shall be able to begin in any editor. Do not require a world-first, actor-first, or narrative-first project creation sequence.

An ANIMUS user can begin with a local action signature `trade:exchange`. An EDICT user can later define a compatible authoritative transaction. The ANIMUS project can bind its local contract to that operation. A SCRIBE user can reference the transaction's resulting event in a progression model. The content can be developed in a different order without changing this principle.

## 6. Shared symbols and semantic ownership

A symbol identifies a declared semantic definition. The same symbol can be used in several applications with different contextual purposes. For example, an EDICT resource definition can be referenced in an ANIMUS action precondition and an OMEN eligibility predicate.

Shared symbol kinds should include entity types, attributes, resources, units, relationships, predicates, action signatures, result types, event schemas, capabilities, authority scopes, and logical time types. Engine-specific symbols shall remain expressible through versioned extensions.

- AA-020: A symbol reference shall preserve its qualified identity, definition kind, source package, and resolved version.
- AA-021: A source definition shall have an identified owner. Use of a definition by another application shall not transfer ownership.
- AA-022: Imported definitions shall be distinguishable from locally owned definitions. Editing an imported definition shall require an explicit operation on its owner or an explicit fork.
- AA-023: Use a stable definition identifier independent of its display label or file path. Renaming a label shall not silently change reference identity.
- AA-024: Do not merge definitions solely because their display labels match. Use an explicit mapping or a verified compatible identity.
- AA-025: A mapping shall declare source and target identities, applicable version constraints, type compatibility, unit conversions where applicable, and required semantics. A matching type alone does not establish semantic equivalence.
- AA-026: Preserve unresolved references in drafts. Report them at the point of use. Reject publication when a required reference cannot be resolved.
- AA-027: Pin compatible imported definitions by version and integrity hash according to the package contract. Display changes before applying dependency upgrades.
- AA-028: Identify the dependent definitions affected by a source change. Permit navigation to the source when available. When unavailable, display cached metadata and source identity.

A symbol reference is not a grant of access, execution authority, or permission to change runtime state.

## 7. Shared infrastructure and distinct interfaces

Share infrastructure where the semantics and interaction requirements are equivalent. Do not share an interface solely because its underlying data can be represented by nodes and edges.

| Common infrastructure | Domain-specific experience |
|---|---|
| Project and document transactions | EDICT entity and rule composition |
| Symbol browser and reference picker | ANIMUS actor and GOAP composition |
| Typed expressions and schema-generated controls | SCRIBE narrative, role, and progression design |
| Package manifests and dependency management | ORACLE algorithm and decision configuration |
| Search, diagnostics, and semantic diffs | Domain-specific explanation and inspection |
| Graph rendering and canvas primitives | Distinct relationship, planning, and progression semantics |
| Test harness and runtime connection mechanisms | Domain-specific fixtures, metrics, and traces |

Common interaction conventions should include imported-definition markers, source navigation, validation severity, unresolved references, undo and redo, keyboard navigation, accessibility, and clear separation of source definitions from runtime instances.

A shared component shall permit a domain-specific view when a generic view would obscure the user's task. A generic property inspector may be a fallback. It shall not be the only mechanism for completing the primary workflow.

## 8. Authoring ergonomics

- UX-001: Define the primary user, task, required inputs, and successful output of each workspace before selecting its visual representation.
- UX-002: Make the primary creation workflow discoverable from a new project. Provide a minimal working example specific to the editor's mission.
- UX-003: Keep related operations together. Do not require repeated navigation between unrelated panels to complete a routine task.
- UX-004: Provide progressive disclosure of advanced configuration. Do not hide required conditions or authority restrictions.
- UX-005: Use domain terminology in primary controls. Expose underlying schema field names in advanced inspection and diagnostics.
- UX-006: Provide views appropriate to the model: tables for records and quantities, forms for structured definitions, graphs for meaningful relations, timelines for temporal traces, and curves for numerical evaluations.
- UX-007: Support both direct manipulation and precise textual or structured editing where applicable. Preserve semantic equivalence between views.
- UX-008: Do not allow layout operations to change runtime semantics unless the user explicitly performs a semantic edit.
- UX-009: Show validation errors at the relevant definition and field. Preserve incomplete drafts. Provide explicit repair operations.
- UX-010: Provide a direct path from an edited definition to a test of that definition and from a test result back to the responsible definition.
- UX-011: Keep runtime inspection distinct from editing source content. A live mutation shall require an authorized operation.
- UX-012: Evaluate ergonomics through completed user tasks, not the number of implemented panels, node types, or controls.

Do not prioritize visual uniformity over domain usability. Do not require all editors to share a frontend framework. A common toolkit may be used when it reduces duplication without constraining the application mission.

## 9. Domains beyond games

The same machinery can be used for models that have no player, level, quest, combatant, or victory condition. Support such models without requiring the user to disguise their problem as a game.

| Example application | EDICT | ANIMUS | OMEN / SCRIBE | ORACLE |
|---|---|---|---|---|
| Logistics model | Inventory, capacities, transfers | Participants and activities | Service milestones, exception resolution | Allocation and routing decisions |
| Institutional simulation | Membership, authority, policies | Individuals and organizations | Conditional institutional developments | Assignment and policy evaluation |
| Workflow simulation | Records, permissions, operations | Optional work agents | Dependencies, obligations, completion | Scheduling and prioritization |
| Artificial population research | Environment and resource rules | Persistent adaptive participants | Observed structural developments | Experimental decision strategies |
| Educational simulation | Scenario state and constraints | Simulated participants | Learning milestones and exercise outcomes | Hint or strategy selection |
| Abstract optimization | Variables, constraints, transitions | Optional decision subjects | Optional staged procedures | Search and optimization |

These examples identify possible application domains. They do not establish that BlackAxiom is validated for operational, scientific, safety-critical, or regulated deployment. Such applications require their own domain models, validation, and deployment controls. Simulation predictions depend on the supplied assumptions and providers.

Use neutral core terminology such as entity, participant, operation, condition, event, and outcome. Domain-specific templates may use character, quest, battlefield, customer, shipment, case, or other applicable terms. A template shall not make its domain terminology a mandatory engine requirement.

## 10. Verification, testing, and analysis

Each editor shall provide an executable test workflow through its target runtime or a compatible reference harness. Use a common test infrastructure when appropriate. Present the results according to the application mission.

| Editor | Primary verification surfaces |
|---|---|
| EDICT | State changes, invariant checks, rule evaluation, resource balances, transaction and event histories |
| ANIMUS | Belief changes, motivation scores, goal selection, plan traces, execution outcomes, adaptation and fidelity transitions |
| SCRIBE | Eligibility, bindings, occurrence selection, obligations, outcome groups, reachability and counterfactual traces |
| ORACLE | Candidate evaluation, provider outputs, algorithm-specific metrics, budget use, reproducibility and comparison |
| NEXUS | Compatibility, unresolved references, authority conflicts, message traces, integration and provider failures |

Preserve model version, input fixture, random seed when applicable, logical time, provider configuration, work limits, and runtime version in reproducible test manifests. Distinguish a failed assertion from incomplete execution. Distinguish a witnessed result from a proof of reachability or impossibility.

A counterfactual or experimental run shall use isolated state. It shall not dispatch operations to live services unless the user explicitly selects a separately authorized live execution mode.

## 11. Packaging and deployment

Each editor shall produce source definitions and compatible runtime artifacts through documented interfaces. Preserve stable identifiers and dependency manifests. Separate editor layout, preferences, temporary analysis data, and caches from semantic package contents.

Support headless validation and compilation. The graphical interface shall not be required in an automated build. A host shall be able to load a compatible package without an authoring application.

Keep runtime, authoring, and integration dependencies distinct. Shared authoring libraries shall not introduce mandatory dependencies between independently deployable engines. An external tool may produce conforming content without using any BlackAxiom editor.

## 12. Implementation guidance for automated contributors

Before implementing or changing an authoring feature:

1. Identify the target engine and the user task. Read the applicable runtime specification, addenda, and authoring specification.
2. Determine whether the feature belongs to domain-specific interaction, common authoring infrastructure, or runtime semantics.
3. Define the model inputs, expected output, validation conditions, and test workflow.
4. Use an existing shared symbol or schema contract when applicable. Do not create a parallel incompatible registry or expression language without an approved extension.
5. Preserve standalone operation. Treat external engines and authoring applications as optional dependencies unless the selected feature explicitly requires them.
6. Implement the user workflow from creation to verification. Do not stop at a visually complete editor that cannot produce executable content.
7. Verify the result against a real runtime or an identified compatible reference harness.
8. Record new runtime requirements and unresolved compatibility issues. Do not implement unsupported semantics solely in the user interface.

The following are unacceptable substitutes for a complete implementation:

- A generic graph editor with domain names applied to identical node and edge behaviors.
- A narrative text editor presented as the complete SCRIBE application.
- A visual flowchart of manually specified plans presented as a complete GOAP authoring workflow.
- A map editor presented as the complete EDICT world authoring workflow.
- A collection of schema forms without domain-specific testing, explanation, or inspection.
- A suite that requires every engine or every editor to run for a standalone authoring task.
- A game-specific template that prevents the creation of a valid non-game model.

## 13. Reference workflows and acceptance tests

Use the following scenarios to verify the architecture and ergonomics. The model content is illustrative. The requirements do not prescribe game rules, business rules, or a particular UI layout.

| ID | Scenario | Acceptance condition |
|---|---|---|
| AA-T01 | EDICT standalone | Define a nonspatial resource model, commit a valid transfer, reject an invalid transfer, inspect the journal, and export the package without another editor. |
| AA-T02 | ANIMUS standalone | Create an actor, define GOAP actions and goals, run against a local fixture, inspect a generated plan and its failure recovery, and export the profile. |
| AA-T03 | SCRIBE narrative | Define a narrative with contextual roles and alternative resolutions. Execute and inspect at least two valid trajectories. |
| AA-T04 | SCRIBE non-narrative | Define a conditional procedure with no characters or narrative text. Test completion and failure through the same runtime interfaces. |
| AA-T05 | ORACLE standalone | Configure two compatible decision providers, execute the same test problem, compare results, and export the configuration without ANIMUS. |
| AA-T06 | Cross-pollination | Export a resource and operation schema from EDICT, reference it in ANIMUS, and reference its result event in SCRIBE. Preserve symbol identity. |
| AA-T07 | Reverse authoring order | Create an ANIMUS or SCRIBE model against local contracts, then bind it to a compatible external world definition without rebuilding the model. |
| AA-T08 | Missing source application | Open and validate a project with pinned imported schemas when the originating editor is absent. |
| AA-T09 | Incompatible upgrade | Change an imported signature or unit incompatibly. Identify all affected references and prevent an invalid build. |
| AA-T10 | Distinct semantics | Demonstrate that relationship, GOAP dependency, and progression graph connections retain their respective runtime meanings. |
| AA-T11 | Layout independence | Change visual layout without changing the semantic package hash. |
| AA-T12 | Host independence | Compile and load content through the target runtime without the graphical editor or a game engine. |
| AA-T13 | External provider | Bind a model to a compatible host-defined provider instead of a BlackAxiom world or decision engine. |
| AA-T14 | Non-game composition | Build a small logistics or workflow simulation using shared definitions and independently authored models. No game-specific fields shall be required. |
| AA-T15 | Test isolation | Run an alternate scenario without modifying source definitions, baseline state, or live external services. |
| AA-T16 | Task-based usability | Complete each primary authoring workflow using its domain-specific tools. Identify unnecessary navigation, repeated entry, and unclear semantic states; record findings and corrections. |

For usability verification, define representative tasks and expected artifacts before testing. Record completion, errors, assistance required, and workflow friction. Establish quantitative targets after measuring representative workflows. Do not report unmeasured usability targets as achieved.

## 14. Scope and implementation sequence

Implement the smallest complete domain-specific workflow for each editor before generalizing its interface. Build common authoring infrastructure from demonstrated shared requirements. A shared symbol registry, package format, and typed reference contract should be established early; a universal visual editor should not.

Recommended sequence:

1. Establish common semantic contracts and local package handling through NEXUS-compatible interfaces.
2. Implement standalone creation, validation, and testing for a minimal world, actor, and progression model. Advance ORACLE authoring against its independent decision contracts.
3. Demonstrate typed cross-package references and reverse-order authoring.
4. Add domain-specific analysis and debugging against working runtimes.
5. Expand templates and supported domains. Add optimized views where measured workflows require them.

These stages are not mandatory repository dependencies. Each application may progress independently against compatible schemas and reference providers.

## 15. Governing principle

BlackAxiom shall provide composable authoring environments that correspond to composable computational mechanisms.

EDICT is concerned with state and consequence. ANIMUS is concerned with persistent agency. OMEN is concerned with conditional development. ORACLE is concerned with decision computation. NEXUS is concerned with interoperability.

Each application shall preserve the ergonomics of its mission. Each application shall permit its work to participate in the others. Neither shared symbols nor shared infrastructure shall erase the distinction between the problems these applications solve.

## Authoring an optional catalog

The existing twelve authoring kinds remain available. A mark is an additional plain classification in the shared vocabulary. Reuse existing typed symbols for resources, events or actions. Use a mark when a name needs no definition beyond its identity. Use the Catalog tab in Studio to inspect which source owns a mark, register a stable reference, attach a symbol and inspect matches. Save filenames and transforms in the source tool. Supply each placement's labels explicitly.

For an existing project in `coast`, these commands declare and use a mark.

```text
scribe sigil mark coast coast:net_repair --label "Net repair"
scribe sigil register coast port placement p1 --scope coast:scene
scribe sigil attach coast port placement p1 mark coast:net_repair --scope coast:scene
scribe sigil labels coast port placement p1
scribe sigil find coast mark coast:net_repair
scribe sigil validate coast
scribe export coast
```

Use `scribe sigil read` with the exported `dist/<world>.sigil.json` file. Keep the authoring project private. Withhold a registration scope to omit its references or an annotation scope to omit only its contributions. A mark's name remains public. Retiring a reference reserves its ID in the project and removes it from publication. Use `reinstate` only for the same source object. Remove uses before deleting a mark.
