# BlackAxiom SCRIBE

One authoring studio for BlackAxiom content. A project is a single document; each engine has its own view
onto it, shaped by what that engine is for. Anything defined in one view is available in the others.

| View | Engine | What you author | How you test it |
|---|---|---|---|
| World · Structure | EDICT | entity types, resources, event types, relationships, instances, the society (places, individuals, institutions, offices, facts, beliefs, goals, commitments, grants, channels, tasks, collection instances, active rule instances, procedure windows, setup commands), collection definitions, the shared kinds (attributes, units, predicates, capabilities, result types, time types, authority scopes, observer policies, transitions, host actions) | compiled to a real initial state on every edit |
| World · Behaviour | EDICT | rules (when / if / then), world actions, projections, end conditions, procedures, stabilization rules, invariants, test steps, checks | scenario run: accepted or refused, what changed, which rule caused it |
| Narrative · Progressions | OMEN | progressions (version, arcs, completion condition, activation triggers), beats (selection, repetition, timing, failure, invalidation, visibility), outcomes and their order, connections and their tokens, obligations (escalation, deadline disposition, priority), roles, constraints, outcome groups, the execution authority a progression holds over what it asks of the world for an actor, the capabilities the pack needs | trial run: which beats happened, which did not and why, and whether each expectation held |
| Actors · Goals & actions | ANIMUS | needs, goals, actions (what an actor must believe, what it expects), and actors with starting beliefs | actors run: what each actor wanted, planned and did, and why it had no plan |

**Library and roster.** The left panel lists everything the current view is made of, grouped and searchable: click to select, right-click for actions, "+" to add, and drag an item onto the canvas to place it or onto a box to connect it (an event type onto a rule makes it the trigger; an action onto a goal makes the goal want what it produces). In the actors view its first group is the roster (archetypes and their actors). Shared symbols are listed in every view.

**Shared symbols.** Entity types, resources, event types and relationship kinds are defined once per project.
The "Shared symbols" panel lists each one with every place it is used in each view. Renaming one updates every
reference. A reference with no definition is reported where it is used. The other kinds NEXUS's vocabulary holds
(attributes of an engine's type, units, predicates, capabilities, result types, time types, authority scopes,
observer policies, transitions, host actions) have a form each in the World · Structure library; a name one of
their definitions uses and nobody defines is reported in that definition's form.

**Cross-pollination.** An action can perform a world command: in an actors run it executes on a real EDICT world, and a refusal makes the action fail and the actor replan. A world action has its own identifier, and an actor action the world carries out names it in its `performs`, which is the mapping from the actor's action to the world's (`examples/alife`: `action:trade` performs `example:trade`); one name used for both is reported as a conflict at both places. An actor can stand for a world instance. A narrative trial can take its events from a world scenario: the scenario runs on the
EDICT runtime and every event it commits reaches the OMEN progression at the same tick.

**Standalone.** A project turns on only the modules it uses (Project settings → Modules). A world-only or
narrative-only project needs no content for the other. Each module exports its own package, which loads with
that engine alone; no editor code is needed at run time. Nothing here is specific to games.

**World forms from the engine's own schemas.** The world view's forms for world actions, projections, end conditions, a
resource's expiry and conservation, the intent order, the society entries and the shared kinds above are rendered from
a catalogue (`src/forms.rs`, sent to the page as `forms` in `GET /api/state`). A society entry's form is EDICT's own
signature of its command (`edict::schema`), one field per parameter, under a library group per record collection the
command writes; any other command is a setup command. A form writes back only the field it changed, so a field it does
not show is kept as it was. The page is tested as it runs: `tests/page/harness.js` runs its script under Node with a
stand-in document, and `tests/authoring_edict.rs` makes and edits each definition through the controls it renders,
then validates, exports and runs the package on EDICT alone. Those tests need Node.js on the PATH.

**Narrative forms.** The narrative view's inspectors have a control for every part of an OMEN graph that `omen::load`
reads (`tests/authoring_omen_ext.rs`, `the_narrative_forms_write_every_key_omens_loader_reads`, holds each form to the
keys OMEN's loader source reads for it): a progression's version, arcs, completion condition and activation triggers (event, condition, start context,
instance limit, cooldown, deduplication key, priority); a role's cardinality, distinctness, availability, replacement,
required fact and inheritance; a beat's arc, control policy, cost, exclusion keys, visibility policy, repetition (per run
or per binding of roles), timeout, failure policy and invalidation, and each outcome's order; a connection's ends and
token, and the status a resolving one sets; an obligation's escalation, deadline disposition and priority; constraints (hard, or a
rank penalty) and outcome groups; every condition operator and every effect type. The project settings declare the
capabilities the content pack requires of its world. A trial's drawer holds what each participant knows, the
relationships between them and the expectations the run is held to (a beat happened, by a tick, with an outcome; it did
not; a role's binding; an assertion; an obligation's state; the progression's): one that does not hold fails the trial
in the studio and makes `scribe run` exit non-zero. What OMEN's loader refuses is reported at the part, and at the
condition or effect, it refuses; what OMEN would read differently without a word (an unknown control policy, a closing
status that is not terminal, a repeat of 0, an outcome group no count satisfies, a condition, an escalation or a
constraint naming a beat the progression lacks) is reported by the editor at the field. The world view's forms do the
same for EDICT Addendum 01: collection definitions, procedures (steps, permitted operations, their costs, whether a
cost is paid or reserved at acceptance, and what a cancellation does to a paid one), stabilization rules (with their
round limit and what happens at it) and content invariants are made in its forms, checked by EDICT's own parser of
each section (a refusal of an operation class is reported at the field it names) and by `edict::general::validate`,
and exported in the world package, which EDICT loads and runs alone. Each of these forms holds exactly the keys
EDICT's parser accepts (`tests/authoring_edict.rs`, `the_form_catalogue_covers_every_field_edict_reads`); the instances of them (collection instances, active rule instances, procedure windows) are society
entries. Tests: `tests/authoring_omen_ext.rs`, through the page and then on OMEN or EDICT alone.

**Execution authority: what a progression carries out itself (NEXUS 14).** A beat's request that asks the world to act
in an actor's name (`request_world_action` with `parameters.actor_id`, or with `actor`, a role) is the narrative
asking, not deciding: the composition puts it to the actor's decision authority, and the world sees it only if that
authority accepts. A progression that must have it happen whatever the actor decides holds the execution authority over
that operation for that actor. It is made in the progression's form, under **Execution authority**, which lists each of
the progression's requests that names an actor, whether it is covered, and an **Assign** button for one that is not; the
assignment is also the authority scope's own form (operations, actors, holder, "Assigns: execution authority"). Both
write one shape, NEXUS's: an `authority_scopes` entry `{"authority": "execution", "holder": <progression id>,
"operations": [<action>...], "actors": [<actor>...]}`, `actors` left out for any actor (a request whose actor is a role
needs that), an actor named by its agent id or its world entity. It is exported in the symbol file as it stands, and the
host library's `Session::open` gives that file to NEXUS's `Composition::declare_operations`, so `scribe run` honours it
(tested). At the world, an assigned progression's request for a leased actor takes a disjoint operation partition
(`core:register_decision_provider` with `operations`, ED-A020; nexus `9170fdf`, edict `727abad`) and carries that
partition's fencing epoch on the intent (NEXUS 9, I-14): both built-in commands and authored world actions (registered
by EDICT in `World::describe().schemas` since edict `9470558`, and offered directly in a beat's `request_world_action`
control) commit past the actor's whole-actor decision lease across save and load, while the actor's decision authority
still governs its other operations and is fenced (`NOT_AUTHORISED`) from committing the assigned one; releasing the
authority revokes the partition (`core:revoke_decision_provider`) before the next commit. The bundle carries the same
symbol file; another host honours the assignment when it gives the vocabulary to `declare_operations` in the same way,
and a GDScript host reads the same entry as data. `scribe validate` (and the studio) ask NEXUS itself, with the
project's actor-entity identities registered: every assigning scope is declared through `declare_operations`, so what
NEXUS would refuse at session open is an error at the scope in NEXUS's code (`INVALID_SCHEMA`, `UNKNOWN_REFERENCE`,
`DUPLICATE_CONFLICT` for a second holder, including across an actor's world entity and agent id), and the export is
refused with it. Two warnings at the beat: `NO_EXECUTION_AUTHORITY`, a request that names an actor, is not covered and
that nothing in the project decides (only a decision point the host gives the agency takes up a narrative request, and
a `scribe run` has none), naming the request, the actor and the two ways to resolve it; and `UNREGISTERED_ACTION`, a
request for an action the world does not register among the action schemas it declares (asked of EDICT's own
descriptor, for example a `host_action` or an action meant for another world provider), which the composition refuses
`UNKNOWN_REFERENCE` before anyone is asked. A living run's report gives each request's routing outcome
(`narrative_results[].outcome`, for example `refused:NO_DECISION_HANDLER`). Tests: `tests/execution_authority.rs`.

**Migration (GEN-06): content written before requests named their actor.** Before omen `dd0c9d9` (2026-12-06) a
request's `actor_id` stayed inside its parameters, and the composition sent the request to the world as an opportunity.
Now it is put to the named actor's decision authority, and with nothing to decide it the request is refused
`NO_DECISION_HANDLER` and its beat ends without the world acting (the Corvasse weekly gallows). For each request
`scribe validate` reports as `NO_EXECUTION_AUTHORITY`, choose: if it must happen whatever the actor decides, assign its
progression the execution authority (the **Assign** button, or an authority scope as above); if it is the actor's to
decide, the game's host gives the agency a decision point that accepts or declines it. Since edict `9470558`, nexus
`9170fdf` and edict `727abad`, EDICT registers every authored world action among its action schemas and partitioned
execution leases let an assigned progression commit those world actions for leased actors; `UNREGISTERED_ACTION` now
fires only for requests naming an action the world does not register (such as a `host_action`).

**Actor forms from the same catalogue.** The actors view's forms for sensor rules, inference rules, activities,
routines and decision profiles (with their goal and plan stages), the fields the goal, action, actor and archetype
inspectors add (a goal's interruption, eligibility and weighted terms; an action's interruption, retry and
reservations; an actor's location, own needs and preferences, groups, profile and visibility policies; an archetype's
goals, actions and preferences), and the kernel settings under Life, Deciding, come from `src/forms.rs` too
(`kinds` with `module: "actors"`, `actor_fields`, `actor_settings`). ANIMUS's loader and `AgentPackage::validate` judge
what they write; a problem is shown in the definition's form, at the field where one is wrong.
`tests/authoring_animus.rs` makes and edits each through the page and runs the exported package on ANIMUS alone.

**The engines are the authority.** Every edit is compiled and checked by the EDICT, OMEN and ANIMUS runtimes, not by
a copy of their logic. Problems say whether the engine or an editor check reported them.

**The world as data.** The world package (`dist\<name>.edictpack.json`) says what exists and what is true at the start
as records (`initial_records`: entities and what they hold, relationships, places, individuals, institutions,
memberships, offices, facts, channels, commitments, offers, holds), each saying what it is and naming no command, so
a host that fills the world slot with its own code can read them (AGENTS.md rule 1). EDICT lowers the records to the
commands a setup list would hold and runs them at tick 1, so the world is the one the setup-only export made
(`tests/initial_records.rs`). `setup` keeps only what only a command can say: a change made to a record after it is
created, an event before the first tick, a record nobody gave an id.

**The actor's side, as data.** The project's symbol file (`dist\<name>.symbols.json`) also carries what a host needs to carry an
actor's action out without blackaxiom-link's frozen template and bindings file: each action definition's `performs` is
`{command, params}`, the authored parameter mapping verbatim, with a `placeholders` legend of each `{target}`-style or
`$actor` / `$account` reference it uses; and the file's `bindings` is the identity map, agent id -> world entity id, for
every actor that stands for a world entity (`tests/export_bindings.rs`).

**Imports, the manifest and the lock.** A project can use the shared definitions of other packages without owning
them (`src/imports.rs`; NEXUS 15; guidance AA-011, AA-022, AA-027). It names them in `imports`:

```json
"imports": [{"package": "shared:base", "version": "1.0.0", "path": "packages/base"}]
```

- `package` is the package's id, `version` the exact version the project requires, and `path` the folder inside the
  project that holds the package's export (what `scribe export` wrote for it). The path is relative, with `/`
  separators, and does not leave the project.
- NEXUS decides everything about the set: `ContentRegistry` resolves it (a missing dependency, another version and a
  cycle are refused) and gives the lock hash, holds each folder to the definition hashes its manifest pins, and
  `Vocabulary::add_file` merges each symbol file whole or not at all. SCRIBE reads the folders and reports each
  refusal with both sides named (`MISSING_PACKAGE`, `MISSING_DEPENDENCY`, `INCOMPATIBLE_VERSION`,
  `CONFLICTING_PACKAGE`, `CONFLICTING_DEFINITION`, `CONTENT_MISMATCH`, `LOCK_MISMATCH`): as diagnostics at
  `imports/<package>` or at the local definition, and as data in the build's `imports.findings` and the studio's
  state. Nothing is replaced, and nothing is exported while one stands.
- Namespace, compatibility and conflict: a definition's identity is its kind and its qualified name, and its owner is
  the package that defines it; a dependency is compatible when it is the exact version required and its content is
  the content pinned; one name has one definition, so a second definition under a known name is a conflict whoever
  offers it.
- What an import brings is its package's shared vocabulary. An imported definition of what exists (an entity type and
  its attributes, a resource, a unit, a relationship kind, an event type, a predicate, a capability and the other
  kinds) keeps its owner, version and hash, is listed as imported, and is compiled by the engines as a local one is:
  a project can hold an imported resource or instantiate an imported entity type. An imported action is a signature:
  what carries it out stays in its owner's packages. Rules, graphs and actors are not imported.
- `scribe export` writes a locked package set: the packages, one symbol file (what the project owns and, pinned,
  what it imports), `blackaxiom.manifest.json` (a `nexus::ContentManifest`: id, version, the imports as pinned
  dependencies, the hash of every definition file, a section per engine) and `cng.lock` (JSON: the manifests
  of its dependencies in resolved order, under NEXUS's lock hash). `scribe bundle` carries the same manifest and
  lock. Another project imports the folder as it stands; NEXUS alone validates it; each engine loads its package
  without SCRIBE (`tests/imports.rs`).
- The first export of a project that imports writes `cng.lock` beside `project.json`, and every later
  build is held to it: a dependency that changed is reported with the locked and the found version and hash.
  `scribe lock <dir>` (the studio's `POST /api/lock`) accepts the change and lists it.

The design rules this studio follows are in [AUTHORING_GUIDANCE.md](AUTHORING_GUIDANCE.md). How the packages divide the work: [BlackAxiom architecture](https://github.com/barnstorm/blackaxiom-nexus/blob/main/ARCHITECTURE.md).

## Run

```powershell
cargo test

# Open the studio on a project directory (created from a template if it does not exist)
cargo run --bin scribe -- studio examples\stock            # http://127.0.0.1:7879
cargo run --bin scribe -- studio my-project --template blank

# Headless
cargo run --bin scribe -- new my-project --template stock
cargo run --bin scribe -- validate my-project
cargo run --bin scribe -- run my-project                   # world scenarios, living runs, calibrations, narrative trials, actors runs
cargo run --bin scribe -- export my-project                # dist\<name>.edictpack.json, .symbols.json, .cngpack.json, .cngb, .animuspack.json, blackaxiom.manifest.json, cng.lock
cargo run --bin scribe -- lock my-project                  # pin the project to its imports as they resolve now
cargo run --bin scribe -- bundle my-project out.json      # one runnable bundle of data (world, actors, narrative, promotions) for a host: NEXUS's format and hash

# Keep the record of a living run, then look into it (see "Recorded runs and the inspector")
cargo run --bin scribe -- run my-project run:market --record market.record.json
cargo run --bin scribe -- inspect market.record.json history --component world --type "resource.*" --from 2 --to 5
cargo run --bin scribe -- inspect market.record.json state --tick 4 --balance store:1=resource:grain
cargo run --bin scribe -- inspect market.record.json compare other.record.json
cargo run --bin scribe -- inspect market.record.json branch --tick 4 --out what-if.record.json --steps steps.json
```

Templates: `stock` (world + narrative + actors: a nonspatial stock ledger, a supply incident, and two store managers), `blank`, and the
narrative-only `settlement`, `inquiry`, `metroidvania`, `rts_campaign`, `abstract_game`, `standalone_narrative`.

`project.json` holds the content; `layout.json` holds canvas positions only and never affects a package hash.

The older `cng` tool (`validate`, `compile`, `inspect`, `diff`, `analyze` on built-in templates) is unchanged.

## Artificial life: what a project can say

The example `examples\alife` uses every section below; `cargo run --bin scribe -- run examples\alife` runs its six
living runs and its calibration. Each section has a form in the studio. What each means at run-time is in
`blackaxiom-nexus/A_LIFE_REVIEW.md`.

| Section of `project.json` | Studio form | Compiles into |
|---|---|---|
| `offers` | World, Structure: Work on offer | world initial records (`offers`), lowered to `core:offer_work` |
| `holds` | World, Structure: Holds | world initial records (`holds`), lowered to `core:place_hold` |
| `witnessed: true` on an event type, `witnessed_events` | the event type's "Witnessed" | world content |
| `reports` | World, Behaviour: Reports | world content, report templates |
| a role's `hold` | Narrative: the progression's roles | the graph; OMEN asks the world for the hold |
| an action's `targets[].also` | Actors: the action's "Aimed at" | actor package |
| `belief_decay` | Actors: Fading beliefs | actor package |
| `collectives` | Actors: Collectives | actor package |
| `fidelity` | Actors: Life, Perception and detail | actor package |
| `perception_presets: ["affordances"]`, `perceive_setup` | Actors: Life, Perception and detail | actor package; bindings |
| `promotions` | Actors: Promotions | bindings |
| `perception` | Actors: Sensor rules (and the `affordances` preset) | actor package (`perception_rules`) |
| `learning` | Actors: Learning rules (knobs for rate and start, association, and a picture of what the numbers come to) | actor package (`learning_rules`) |
| `inference_rules` | Actors: Inference rules | actor package |
| `activities`, `routines` | Actors: Activities, Routines | actor package |
| `decision_profiles` | Actors: Decision profiles | actor package |
| `actor_settings` (`goal_hysteresis`, `failure_cooldown_ticks`, `max_planning_expansions`) | Actors: Life, Deciding | actor package, written only when set |
| a goal's `interruptible`, `only_if`, `weights` | Actors: the goal | actor package (`interruptible`, `eligibility`, `terms`) |
| a goal's `earliest_tick`, `deadline_tick` (its execution window) | Actors: the goal | bindings (`goals`, under ANIMUS's `TemporalConstraint` keys; the host sets it with `set_goal_temporal`) |
| an action's `interruptible`, `retry_after`, `reservations` | Actors: the action | actor package (`interruptible`, `action_failure_cooldowns`, `required_reservations`) |
| an actor's `location`, `needs`, `preferences`, `groups`, `profile`, `sees` | Actors: the actor | actor package (`profile` as `profile_overrides`, `groups` as `memberships`); `sees` in the bindings (`actors.<id>.policies`; the host grants it with `set_agent_observer_policies`) |
| an archetype's `goals`, `actions`, `preferences` | Actors: the archetype | actor package (`profiles`) |
| `living_runs` | Living runs (every view) | nothing: a proof run |
| `calibrations` | Calibrations (every view) | nothing: a comparison |

**Living runs** (`src/living.rs`) now also take:

- steps that stand for a game's host: `{"tick", "kind": "claim", "actor", "executor"}`, `"release"` with a
  `report`, and `"demand"` with a `demand`;
- `host.actions`: how the stand-in host carries out a named action (`ok`, `code`, `measures`, and the world
  `commands` it submits). With commands, it reports the outcome once the world has answered them;
- `save_load_at`: the run saves after that tick, loads the save, and carries on from the loaded copy;
- expectations `belief`, `actor_count`, `fidelity`, `report_count`, `assignment_count`, `outcome_count` and
  `record_count`, and an `actor` filter on `intent_count`;
- expectations about the world's authoritative state, asked through the contract: `attribute` (`entity`, `key`),
  `fact` (`subject`, `predicate`) and `balance` (`entity` or `account`, `resource`); each `equals` a value or is
  `absent`, and a balance may state `min` and `max`;
- expectations about what the actors decided: `goal` (the goal `actor` pursues), `plan` (the plan `actor` holds:
  its `goal` and `steps`), `decision_count` (entries of the agency's own journal: `decision` such as
  `goal.selected` or `plan.rejected`, `actor`, `about`, `reason`), and a `goal` filter on `intent_count`;
- confirmed outcomes: `outcome_count` with `ok: true` asserts a success, with `ok: false` and the world's `code`
  a rejection;
- expectations about the conditional developments, read from the narrative through the contract: `development`
  (instances of `graph` by `status` and terminal `outcome`), `occurrence_count` (`node`, `status` such as
  `active` or `resolved`, `outcome`), `obligation_count` (`obligation`, `status`, `disposition`) and
  `disclosure_count` (`audience`, `content`, `acknowledged`).

A failed expectation says why, under `failure`: the `component` whose state it reads (`world`, `agency`,
`narrative`, `host`), the `condition` in words, `expected` and `observed`, the `frontier` it was read at, and a
`trace` of causal references. Each reference names a `tick`, the actor's `intent`, the `world_event` and the
narrative's `occurrence` (null where it has none): a world event names the intent whose correlation it carries
and the occurrence whose request the world answered with it; an entry of the agency's or the narrative's own
journal is named under `journal`. The report lists the world's id of every event, the agency's `decisions` and the
`narrative` (each instance with its occurrences, obligations and disclosures), so every reference resolves in the
report itself.

Every report carries a `manifest` of what ran: the project, its version, the run and the `seed`; the
`package_hashes` (each exported file, as the export's own manifest lists them), the `content_hash`, the
`lock_hash` and the `export_hash` the host session opened; and the `runtime_versions` of the engines in the
session, of NEXUS and of SCRIBE. `scribe run <dir> <run> --json`, `scribe::living::run` and the page's
`POST /api/living_run` return the same report; `scribe run` without `--json` prints each failure's component,
condition and references, and exits 1 when an expectation fails.

A living run's form has a Run button; the result lists each expectation (a failed one with its component,
condition and causal references), the manifest, and what happened each tick.

**Generation from a design** (`src/generate.rs`; the contract is [SPECIFICATION.md](SPECIFICATION.md) section 31). A design in neutral terms (`scribe.design`: `nouns`, `facts`,
`units`, `resources`, `places`, `events`, `actions`, `actors`, `goals`, and `developments` with `roles`,
`obligations` and `steps`; the module's header gives every field) becomes a proposal of additions to the project
document, never a change to what is there:

- one design entry becomes linked definitions under one shared name: an action is the world's action
  (`world_actions`) and the actors' action that performs it (`actions`), both naming one event; a development is a
  graph whose steps wait for the same events and whose roles are of the world's types;
- a definition the project (or an import) already has exactly is linked and not proposed again; one it has
  differently is an `INCOMPATIBLE_ASSUMPTION` and the project's stays; a name nothing defines is an
  `UNRESOLVED_REFERENCE`; a section, key or form the generator does not read is an `UNSUPPORTED_CONSTRUCT`. The
  entry a finding is in is not proposed in any form, and what the generator decided that the design did not say
  is listed under `assumptions`;
- the proposal (`scribe.generation_proposal`) carries its `provenance` (generator and version, the input's hash
  and source, the document it was made against), `changes` (each with its package, the place in the design it
  comes from and the changes it needs), `links`, `assumptions` and `diagnostics`;
- when a design needs a module the project does not use (`world`, `actors` or `narrative`, including EDICT's
  built-in `entity.attribute_set` on the generated attribute perception rule or `core:emit` on a development step's
  `request`), the proposal adds `modules/<module> = true` under `assumptions` and lists it in `requires` of each
  change that needs it; if turning that module on would fail validation on the project's existing definitions, the
  generator reports `INCOMPATIBLE_ASSUMPTION` and proposes none of those entries;
- the author decides: `scribe generate <dir> <design.json> [--out proposal.json] [--json]` proposes and lists the
  review (exit 1 with findings); `scribe generate <dir> --accept proposal.json [--only id,id]` accepts all of it or
  the changes named; `scribe generate <dir> --reject proposal.json` leaves the project unchanged. The page has the
  same under Project: paste a design, Propose, tick changes, Accept or Reject (`POST /api/generate/propose` with
  `{design}`, `POST /api/generate/apply` with `{proposal, accept: "all" | [ids]}` or `{proposal, reject: true}`);
- an acceptance is refused, and the document left as it was, when the proposal was made against another state of
  the document (`STALE_PROPOSAL`), is not the proposal that was reviewed (`PROPOSAL_CHANGED`), leaves out a change
  an accepted one needs (`MISSING_REQUIREMENT`), or gives content the engines' validation refuses
  (`VALIDATION_FAILED`). What was accepted is recorded in the document's `generated` section;
- accepted content is ordinary project content: it exports and runs with the engines alone.

**Calibrations** (`src/calibration.rs`) repeat a living run over seeds and compare the simulated outcomes of an
action with outcomes recorded in play:

```json
{"id": "calibration:work", "run": "run:market", "seeds": [1, 2, 3, 4], "recorded": ["telemetry/play.json"],
 "checks": [{"id": "check:take_work", "action": "action:take_work", "min_samples": 20,
             "max_success_delta": 100, "max_duration_delta": 1, "max_code_delta": 150}]}
```

- A recorded file is a game's outcome telemetry (`BlackAxiomLiving.telemetry()`), in the project folder.
- Simulated outcomes are those the actor engine's own executor carried out; played ones are the rest.
- The comparison is ANIMUS's (`animus::calibration`); the studio only gathers the two sides.

Tests: `tests/alife_runs.rs`.

## Recorded runs and the inspector

A living run can be kept. The record is one JSON file, and the inspector (`src/inspect.rs`) only reads it: nothing it
does changes the record, the project or a running session.

```powershell
scribe run <project> <living run> --record <file> [--seed N] [--checkpoint-every N]
```

**The record** (`"format": "scribe.run_record"`, `"format_version": 1`):

| Key | What it holds |
|---|---|
| `id`, `manifest` | What ran (the report's manifest: content hashes, versions, seed), and an id that names the course of the run: a hash of the manifest, the run as stated, every frontier and where it was branched from. |
| `world_id`, `graphs`, `spec`, `host` | What was run: the world, the narrative graphs, the run as authored, the host's promotion declarations. |
| `export` | The exported packages the run loaded, by file name. A record carries its own content, so it can be read without the project. |
| `report` | The run's report, as `scribe run` prints it. |
| `events` | The history: one row per entry of the world's events, the agency's journal, the narrative's journal and the stand-in host's calls. |
| `frontiers` | At the start and after each tick: the tick, the world's own frontier and each part's state hash. |
| `checkpoints` | At the start, every `checkpoint_every` ticks (default 1) and at the end: the session's own save (`Session::save`), its hashes, and where the stand-in host stood. |
| `recording` | The host session's own recording of the run's inputs and frontiers (`Session::export_recording`), which its comparison reads. |
| `branched_from` | For a branch: the origin's id, the checkpoint's tick and hashes, and what was changed. |

A history row is `{seq, tick, component, id, type, actor, entities, correlation, causes, intent, occurrence, payload}`.
`component` is `world`, `agency`, `narrative` or `host`. Each journal keeps its own ids; `seq` is the row's place in
the record. The agency keeps its decision journal in its checkpoint and goes on numbering it after a load, so an id
names one row; a history that holds one id twice (a journal that starts afresh after a load) is refused by
`lineage --event` as `AMBIGUOUS_EVENT`, with the `seq`s that name each row. `intent` and
`occurrence` are set only where a journal or the host's own call says so. Nothing is inferred.

A checkpoint is a full save, so a record grows with the number of checkpoints. `--checkpoint-every N` keeps fewer;
state at a tick between two checkpoints is recovered by loading the nearest earlier one and stepping on.

**Views** (`scribe inspect <record> <view> [--json]`; the studio's `POST /api/inspect/<view>`):

| View | What it gives |
|---|---|
| `summary` | The run, its span of ticks, the row count and the event types by component, the checkpoints' ticks, where it was branched from. |
| `history` | The rows, filtered: `--component c,c`, `--type t,t` (a trailing `*` takes a family: `resource.*`), `--entity E` (named among the row's entities or anywhere in its payload), `--actor A` (the actor, the individual it is, and the intents it formed), `--from N`, `--to N`, `--intent I`, `--occurrence O`, `--graph G` (the rows that name an instance of the graph or belong to one of its occurrences, as the run's report lists them), `--correlation C` (the rows of one operation: a command's events carry its id). A filter key that is not one of these is refused. |
| `checkpoints` | Each checkpoint's tick, the world's frontier there and each part's state hash. |
| `state --tick N` | The state at that frontier: every actor (its entity and its goal), every development as a run's report shows it, and an answer per query: `--attribute entity=key`, `--fact subject=predicate`, `--balance entity=resource`, `--goal actor`, `--plan actor`, `--belief actor=fact`, `--development graph`. A world answer carries the world's own lineage for it (EDICT's `query_at_frontier`: the events that set it). |
| `trend <one query> [--from N] [--to N]` | That query's value at each recorded frontier in the range, and the ticks at which it changed. |
| `lineage --event ID \| --seq N` | What the record says led to a row and came of it: the intent, the agency's decisions behind it, the occurrence, the host's calls, the world's events, the narrative's entries, and the causes and effects by row. |
| `developments [--tick N]` | The developments at the end of the run or at a tick, and which are under way with their open occurrences and obligations. |

**Recovering state.** `state`, `trend` and `developments --tick` do not read state out of the record's rows. They
load the nearest checkpoint at or before the tick into a session of their own (the record's export in a temporary
folder), step it to the tick with the run's own steps, and check each part's state hash against the frontier the
record holds for that tick. A mismatch is refused (`FRONTIER_NOT_REPRODUCED`), never shown. The answer says which
checkpoint it came from and how many ticks were played again. A checkpoint is saved after the stand-in host has acted
at its tick, and EDICT gives a world loaded from a checkpoint saved after inputs at its tick the frontiers after it,
not its own; the world's lineage at such a tick is then read from the run carried on from the checkpoint before, or
run again from the export's beginning, and the answer says so (`lineage_from`). A lineage the world refuses is
refused, never shown as empty.

**Comparing** (`scribe inspect <a> compare <b>`, exit code 1 when they differ; `POST /api/inspect/compare`). The
comparison is the host session's (`Session::compare_recordings`, NEXUS's `DivergenceReport`): the first tick, part,
event and input at which two recordings differ. The inspector adds the two rows the report names (`event.expected`,
`event.actual`) and, when state differs, the two frontiers (`transition`). Two runs recorded from the same tick are
compared whole. A branch is compared with its origin from the branch's checkpoint on: the origin is carried on again
from that checkpoint so that both recordings start at one frontier, and it must reach the frontiers its record holds.
Runs that share no frontier are refused (`NOT_COMPARABLE`).

**Branching** (`scribe inspect <record> branch --tick N --out <file> [--until N] [--steps steps.json]`;
`POST /api/inspect/branch` with `{"record", "tick", "changes"}`). A branch is a separate session started from the
checkpoint at exactly that tick, in its own folder; it is a record of its own, with the origin's history up to the
checkpoint and `branched_from` naming the origin. The checkpoint must load to the hashes the record holds for it
(`CHECKPOINT_INVALID`). Changes: `until` (how far to run, in ticks from the run's start), `steps` (more of the run's
own steps, each after the checkpoint: `STEP_BEFORE_CHECKPOINT` otherwise), `host` (the stand-in host's policy),
`expect` (the expectations to check). The CLI refuses `--out` naming the record itself. The original record and its
checkpoints are not written to.

**The studio** keeps the records it is given in memory (the last 12) and never writes them to the project:
`POST /api/inspect/record` (`{"run_id", "seed", "checkpoint_every"}` records a living run of the open project and returns
the record's id, its summary and the run's report), `GET /api/inspect/records`, `POST /api/inspect/export` (`{"record"}` returns the record itself),
and the views, `compare` and `branch` above, each naming records by id. The living-run panel has an Inspector under it.

**Refusals** are values (`{"code", "message", ...}`; the CLI prints `CODE: message` and exits non-zero; the studio
answers 400 with `refusal`): `NOT_A_RECORD`, `UNSUPPORTED_RECORD_VERSION`, `NO_SUCH_FRONTIER`, `NO_CHECKPOINT`,
`CHECKPOINT_INVALID`, `FRONTIER_NOT_REPRODUCED`, `UNSUPPORTED_FILTER`, `UNSUPPORTED_QUERY`, `UNKNOWN_EVENT`,
`AMBIGUOUS_EVENT`, `UNKNOWN_VIEW`, `NOT_COMPARABLE`, `UNSUPPORTED_CHANGE`, `STEP_BEFORE_CHECKPOINT`, `RUN_FAILED`.

What the inspector is not: it does not pause, step or command a live session, it holds no engine semantics of its
own (state comes from a session loaded by the host, the comparison from the host and NEXUS, validity from the
engines' own loading), and it draws no causal link a journal does not record.

Tests: `tests/inspector.rs`.

## Not covered yet

These are gaps in authoring, not in the engines. Something with no form here may still be specified and run by its engine; check the engine before concluding it is missing.

- Actors: every field of ANIMUS's agent package has a form (see the table above). A goal's execution window and an actor's visibility policies are not in ANIMUS's package, which has no field for them: the kernel takes both from a host (`set_goal_temporal`, `set_agent_observer_policies`), so they are written to the actor bindings, SCRIBE's actors runs apply them, and a host applies them the same way (`blackaxiom-host`'s `Session::open` reads the bindings beside the actor package and applies both; its `tests/actor_bindings.rs` shows it). A goal's or an action's `interruptible` is consulted by ANIMUS: an uninterruptible goal is not replaced before it is met, no longer eligible or failed, and an uninterruptible action under way runs to its outcome when urgent work interrupts its activity (tested in `tests/authoring_animus.rs`). In a project that does not use the world module, the shared names an actor package needs (predicates, capabilities, event types, observer policies and the other NEXUS symbol kinds) are defined in the actors view (and in the narrative view), with the same forms and in the same sections as the world view's (tested in `tests/authoring_animus.rs`). World events do not yet reach actors as observations in an actors run (a run tells them facts, and confirms an action's expected result when it succeeds); actor actions do not yet feed narrative trials.
- World: a world action's form has no fields for what EDICT's action definition does not read (EDICT 14.2's execution mode, reservations, outcome alternatives, cancellation and failure effects).
- Imports: the `imports` list is made and edited in the project settings, which list what resolved (version and hash), whether it is locked and every finding (`tests/imports.rs`); accepting a changed dependency is `scribe lock` or `POST /api/lock`, with no button in the page; a version requirement is one exact version; an imported action is a signature only.
- Living runs: steps, the stand-in host's policy and expectations are JSON fields inside the run's form.
- Inspector: a record is of a living run only (world scenarios, narrative trials and actors runs are not recorded); the studio's Inspector shows the history, a state query, a comparison and a branch as tables and text, with no timeline or side-by-side canvas (specification 21 and 22); the page's history form has no field for intent or correlation (the command line and the endpoint read them); a comparison of a branch with its origin runs the origin on again from the checkpoint, which costs a run.
- Narrative: a progression's default control policy has no form, because OMEN's loader does not read one (a beat's policy is its own; a beat with none is hybrid). Failure by substitution is specified (OMEN 8) and refused by OMEN's loader, so the beat's form does not offer it. A trial's facts, what its participants know and their relationships are written in the trial, not read from the world's initial state, even when its events come from a world scenario (its participants are then the world's instances).
