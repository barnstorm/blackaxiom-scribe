# BlackAxiom SCRIBE

One authoring studio for BlackAxiom content. A project is a single document; each engine has its own view
onto it, shaped by what that engine is for. Anything defined in one view is available in the others.

| View | Engine | What you author | How you test it |
|---|---|---|---|
| World · Structure | EDICT | entity types, resources, event types, relationships, instances | compiled to a real initial state on every edit |
| World · Behaviour | EDICT | rules (when / if / then), test steps, checks | scenario run: accepted or refused, what changed, which rule caused it |
| Narrative · Progressions | OMEN | beats, outcomes, connections, obligations, roles | trial run: which beats happened, which did not and why |
| Actors · Goals & actions | ANIMUS | needs, goals, actions (what an actor must believe, what it expects), and actors with starting beliefs | actors run: what each actor wanted, planned and did, and why it had no plan |

**Library and roster.** The left panel lists everything the current view is made of, grouped and searchable: click to select, right-click for actions, "+" to add, and drag an item onto the canvas to place it or onto a box to connect it (an event type onto a rule makes it the trigger; an action onto a goal makes the goal want what it produces). In the actors view its first group is the roster (archetypes and their actors). Shared symbols are listed in every view.

**Shared symbols.** Entity types, resources, event types and relationship kinds are defined once per project.
The "Shared symbols" panel lists each one with every place it is used in each view. Renaming one updates every
reference. A reference with no definition is reported where it is used.

**Cross-pollination.** An action can perform a world command: in an actors run it executes on a real EDICT world, and a refusal makes the action fail and the actor replan. An actor can stand for a world instance. A narrative trial can take its events from a world scenario: the scenario runs on the
EDICT runtime and every event it commits reaches the OMEN progression at the same tick.

**Standalone.** A project turns on only the modules it uses (Project settings → Modules). A world-only or
narrative-only project needs no content for the other. Each module exports its own package, which loads with
that engine alone; no editor code is needed at run time. Nothing here is specific to games.

**The engines are the authority.** Every edit is compiled and checked by the EDICT, OMEN and ANIMUS runtimes, not by
a copy of their logic. Problems say whether the engine or an editor check reported them.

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
cargo run --bin scribe -- run my-project                   # world scenarios, narrative trials, actors runs
cargo run --bin scribe -- export my-project                # dist\<name>.edictpack.json, .symbols.json, .cngb, .animuspack.json
cargo run --bin scribe -- bundle my-project out.json      # one runnable bundle (world, actors, narrative) for link::living / the Godot extension
```

Templates: `stock` (world + narrative + actors: a nonspatial stock ledger, a supply incident, and two store managers), `blank`, and the
narrative-only `settlement`, `inquiry`, `metroidvania`, `rts_campaign`, `abstract_game`, `standalone_narrative`.

`project.json` holds the content; `layout.json` holds canvas positions only and never affects a package hash.

The older `cng` tool (`validate`, `compile`, `inspect`, `diff`, `analyze` on built-in templates) is unchanged.

## Not covered yet

These are gaps in authoring, not in the engines. Something with no form here may still be specified and run by its engine; check the engine before concluding it is missing.

- Actors: inference rules, groups, routines and collectives have no form; world events do not yet reach actors as observations (a run tells them facts, and confirms an action's expected result when it succeeds); actor actions do not yet feed narrative trials.
- World: forms for society commands (editable as JSON), declarative actions, importing symbols from another project.
- Narrative: constraints and outcome groups are kept and compiled but have no form; trials have no pass/fail expectations.
