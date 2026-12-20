//! The authoring forms of the world view: what the studio page shows for each EDICT definition that has no hand-made
//! inspector (BA-CAR-001 SC-01; SCRIBE AUT-003 "edit every supported declarative definition without writing
//! executable code"; section 8 "Expose all fields defined by the runtime schema").
//!
//! The catalogue is data the page renders with its one set of controls (SCRIBE guidance section 7: "typed expressions
//! and schema-generated controls"). It describes fields; it decides nothing. What a value means, and whether it is
//! valid, stays with the engine: every definition the page writes is compiled by EDICT (`crate::world::compile`) and
//! the shared ones by NEXUS (`crate::symbols`), and their refusals are what the page shows.
//!
//! - `kinds`: one form per section of the project document: world actions (EDICT 14.2: command, inputs, precondition,
//!   parameters, effects and the decision score terms of 14.3), projections and end conditions (EDICT 17 phase 9,
//!   25), and the shared symbol kinds the world view defines (attributes of an engine's type, units, predicates,
//!   capabilities, result types, time types, authority scopes, observer policies, transitions and host actions:
//!   NEXUS 15, guidance section 6).
//! - `society`: the `society` section's entries. Their forms are EDICT's own command signatures
//!   (`edict::schema::SOCIETY_COMMANDS` and `CORE_COMMANDS`), one field per parameter, so a parameter EDICT adds is
//!   a field here with no change to SCRIBE. An entry whose command writes a record collection
//!   (`edict::INITIAL_COLLECTIONS`) is grouped under that collection; the rest are setup commands.
//! - `resource_fields`: the fields of a resource definition (EDICT 12.1) the resource inspector adds to its own.
//! - `settings`: project-wide world settings (the intent order of EDICT 15.3).
//! - The actors view (BA-CAR-001 SC-01 batch 2; guidance 4.2): `kinds` with `module: "actors"` for the ANIMUS
//!   definitions with no inspector of their own (sensor rules, inference rules, activities, routines, decision
//!   profiles: ANIMUS spec 8, addendum A4.1, A4.4, A6.1); `actor_fields`, the fields the goal, action, actor and
//!   archetype inspectors add (a goal's interruption, eligibility, weighted terms and execution window; an action's interruption, retry
//!   and reservations; an actor's location, own needs and preferences, groups, profile and visibility policies; an
//!   archetype's goals, actions and preferences, which make it a profile); and `actor_settings`, the kernel settings
//!   the actor package carries. ANIMUS's own loader and `AgentPackage::validate` judge what they write.
//!
//! - Addendum 01 (BA-CAR-001 SC-01 batch 3): `kinds` for collection definitions, procedures, stabilization rules and
//!   content invariants (EDICT Addendum 01 E3.2, E7.2, ED-A015, E6), and the `society` forms of the general commands,
//!   whose record collections (collection instances, active rule instances, procedure windows) are groups of their
//!   own; `record_collections`, what a `record` expression may read.
//! - The narrative view's own inspectors (OMEN) take `narrative_capabilities` (what a pack may require of its world)
//!   and `trial_expectations` (what a trial can be held to) from here.
//!
//! Every form edits a copy of the definition and writes back only the field it changed, so a field the form does
//! not show is kept as it was (SC-01.T3).

use edict::schema::{CommandSpec, ParamSpec, CORE_COMMANDS, GENERAL_COMMANDS, SOCIETY_COMMANDS};
use edict::INITIAL_COLLECTIONS;
use nexus::{FieldType, Value};

/// The record collections of Addendum 01's general-purpose state that the `society` section writes (EDICT
/// `initial`: collection instances, active rule instances and procedure windows), with their titles.
pub const GENERAL_GROUPS: [(&str, &str); 3] = [("collections", "Collection instances"), ("active_rules", "Active rule instances"), ("windows", "Procedure windows")];

/// The kinds of an active rule instance (EDICT Addendum 01 E4.2; `edict::ActiveRuleKind`).
const ACTIVE_RULE_KINDS: [&str; 6] = ["derived_modifier", "cost_modifier", "restriction", "replacement", "prevention", "stabilization"];

/// The record collections of the `society` section, in the order the page lists them, with their titles.
pub const SOCIETY_GROUPS: [(&str, &str); 17] = [
    ("places", "Places"),
    ("place_links", "Links between places"),
    ("individuals", "Individuals"),
    ("institutions", "Institutions"),
    ("memberships", "Memberships"),
    ("offices", "Offices"),
    ("appointments", "Appointments"),
    ("dimensions", "Relationship dimensions"),
    ("relationship_dimensions", "Relationship values"),
    ("fact_definitions", "Fact definitions"),
    ("facts", "Facts"),
    ("beliefs", "Beliefs"),
    ("goals", "Goals"),
    ("commitments", "Commitments"),
    ("authority_grants", "Authority grants"),
    ("channels", "Channels"),
    ("external_tasks", "External tasks"),
];

fn s(v: &str) -> Value {
    v.into()
}

/// One field of a form: the key it writes (a path with dots into the definition), its label, its control, and
/// what more it needs (`opts`: a list the page fills from the document; `options`: a fixed list; `cx`: what an
/// expression may read).
fn field(key: &str, label: &str, ty: &str, help: &str) -> Vec<(&'static str, Value)> {
    let mut f = vec![("key", s(key)), ("label", s(label)), ("type", s(ty))];
    if !help.is_empty() {
        f.push(("help", s(help)));
    }
    f
}

fn with(mut f: Vec<(&'static str, Value)>, more: Vec<(&'static str, Value)>) -> Vec<(&'static str, Value)> {
    f.extend(more);
    f
}

fn done(f: Vec<(&'static str, Value)>) -> Value {
    Value::map(f)
}

fn options(pairs: &[(&str, &str)]) -> Value {
    Value::List(pairs.iter().map(|(v, l)| Value::List(vec![s(v), s(l)])).collect())
}

fn field_types() -> Value {
    Value::List(FieldType::ALL.iter().map(|t| Value::List(vec![s(t.as_str()), s(t.as_str())])).collect())
}

/// The control for one parameter of an EDICT command, from the parameter's kind (`edict::schema`'s list of kinds).
fn param_field(p: &ParamSpec) -> Value {
    let key = format!("params.{}", p.name);
    let label = if p.required { p.name.to_string() } else { format!("{} (optional)", p.name) };
    let pick = |opts: &str| with(field(&key, &label, "pick", ""), vec![("opts", s(opts))]);
    let select = |opts: &str| with(field(&key, &label, "select", ""), vec![("opts", s(opts))]);
    let mut f = match p.kind {
        "new_id" => field(&key, &label, "mono", "The identifier of the record this creates; other entries refer to it."),
        "string" => field(&key, &label, "text", ""),
        "record" => pick("records"),
        "individual" => pick("individuals"),
        "entity" => pick("entities"),
        "account" => pick("accounts"),
        "relationship" => pick("relationships"),
        "resource" => select("resources"),
        "entity_type" => select("entityTypes"),
        "relationship_kind" => select("relKinds"),
        "event_type" => select("events"),
        "predicate" => pick("predicates"),
        "dimension" => pick("dimensions"),
        "action" => pick("operations"),
        "authority_scope" => pick("authorityScopes"),
        "integer" => with(field(&key, &label, "int", ""), vec![("blank", Value::Bool(!p.required))]),
        "quantity" => with(field(&key, &label, "int", ""), vec![("min", 1.into()), ("def", 1.into())]),
        "bool" => with(field(&key, "", "bool", ""), vec![("text", s(&label))]),
        "value" => field(&key, &label, "value", "true, false, a number or text."),
        "map" | "attribute_map" => with(field(&key, &label, "json", "As JSON."), vec![("def", Value::Map(Default::default()))]),
        "string_list" | "capability_list" => field(&key, &label, "list", "Comma-separated."),
        "action_list" => field(&key, &label, "list", "Comma-separated world commands or world actions, or * for everything."),
        "expression" => with(field(&key, &label, "expr", "Evaluated by the world on its own state."), vec![("cx", s("state"))]),
        "reservation_list" => with(
            field(&key, &label, "rows", "What the task holds while it is open."),
            vec![
                ("one", s("reservation")),
                ("make", Value::map([("account", s("")), ("resource", s("")), ("quantity", 1.into())])),
                (
                    "cols",
                    Value::List(vec![
                        done(with(field("account", "Account", "pick", ""), vec![("opts", s("accounts"))])),
                        done(with(field("resource", "Resource", "select", ""), vec![("opts", s("resources"))])),
                        done(with(field("quantity", "Quantity", "int", ""), vec![("min", 1.into()), ("def", 1.into())])),
                    ]),
                ),
            ],
        ),
        "belief_list" => with(
            field(&key, &label, "rows", "Each belief names a fact, or a proposition with its subject, predicate and value."),
            vec![
                ("one", s("belief")),
                ("make", Value::map([("fact", s("")), ("confidence", 700.into())])),
                (
                    "cols",
                    Value::List(vec![
                        done(with(field("fact", "Fact", "pick", ""), vec![("opts", s("records"))])),
                        done(with(field("proposition", "Or a proposition", "json", "{\"subject\": ..., \"predicate\": ..., \"value\": ...}"), vec![])),
                        done(with(field("confidence", "Confidence", "int", "0 to 1000."), vec![("min", 0.into())])),
                        done(field("mode", "Mode", "text", "corroborate or revise.")),
                        done(field("source", "Source", "text", "")),
                        done(with(field("channel", "Channel", "pick", ""), vec![("opts", s("records"))])),
                    ]),
                ),
            ],
        ),
        // A kind this table does not know yet is still written, as a value.
        _ => field(&key, &label, "value", ""),
    };
    f.push(("required", p.required.into()));
    f.push(("param_kind", s(p.kind)));
    done(f)
}

fn command_form(c: &CommandSpec) -> Value {
    let collection = INITIAL_COLLECTIONS.iter().find(|x| x.command == c.command);
    let fields = c
        .params
        .iter()
        .map(|p| {
            let f = param_field(p);
            // A parameter EDICT types as a string that names a definition of the content: what to pick it from.
            let named = match (c.command, p.name) {
                ("core:create_collection", "definition") => Some(with(field("params.definition", "definition", "pick", "A collection definition of the content."), vec![("opts", s("collectionDefs"))])),
                ("core:open_window", "procedure") => Some(with(field("params.procedure", "procedure", "pick", "A procedure of the content."), vec![("opts", s("procedureDefs"))])),
                ("core:activate_rule", "kind") => Some(with(
                    field("params.kind", "kind", "select", "What the rule instance does to its target (Addendum 01 E4.2)."),
                    vec![("options", Value::List(ACTIVE_RULE_KINDS.iter().map(|k| Value::List(vec![s(k), s(&k.replace('_', " "))])).collect()))],
                )),
                _ => None,
            };
            match (named, f) {
                (Some(mut n), Value::Map(old)) => {
                    for k in ["required", "param_kind"] {
                        n.push((k, old[k].clone()));
                    }
                    done(n)
                }
                (_, f) => f,
            }
        })
        .collect();
    Value::map([
        ("command", s(c.command)),
        ("summary", s(c.summary)),
        ("society", edict::domain::is_command(c.command).into()),
        ("collection", collection.map_or(Value::Null, |x| s(x.collection))),
        ("key", Value::List(collection.map_or(&[][..], |x| x.key).iter().map(|k| s(k)).collect())),
        ("fields", Value::List(fields)),
    ])
}

/// The forms of the `society` section: every society command, every core command and every command of Addendum 01's
/// general-purpose state, by EDICT's signatures.
fn society() -> Value {
    let commands: Vec<Value> = SOCIETY_COMMANDS.iter().chain(CORE_COMMANDS.iter()).chain(GENERAL_COMMANDS.iter()).map(command_form).collect();
    let groups: Vec<Value> = SOCIETY_GROUPS
        .iter()
        .chain(GENERAL_GROUPS.iter())
        .map(|(collection, title)| {
            let command = INITIAL_COLLECTIONS.iter().find(|x| x.collection == *collection).map_or("", |x| x.command);
            Value::map([("collection", s(collection)), ("command", s(command)), ("title", s(title))])
        })
        .collect();
    Value::map([
        ("kind", s("society_entry")),
        ("section", s("society")),
        ("title", s("Society entry")),
        (
            "sub",
            s("What exists and what is true at the start. An entry whose command writes a record (a place, an individual, a fact...) goes to the world package as that record; any other command (a change after creation, an event before the first tick) runs once, in document order, when the world reaches its initial state. The world checks each entry and a refusal is shown here."),
        ),
        ("groups", Value::List(groups)),
        ("setup_title", s("Setup commands")),
        ("commands", Value::List(commands)),
    ])
}

#[allow(clippy::too_many_arguments)]
fn kind(kind: &str, section: &str, view: &str, title: &str, plural: &str, sub: &str, base: &str, color: &str, bare_ids: bool, make: Value, fields: Vec<Value>) -> Value {
    // The first sentence of the description says what the library group holds when it is empty.
    let empty = sub.split(". ").next().unwrap_or(sub).trim_end_matches('.');
    Value::map([
        ("kind", s(kind)),
        ("section", s(section)),
        ("view", s(view)),
        ("title", s(title)),
        ("plural", s(plural)),
        ("empty", s(&format!("{empty}."))),
        ("sub", s(sub)),
        ("base", s(base)),
        ("color", s(color)),
        ("bare_ids", bare_ids.into()),
        ("make", make),
        ("fields", Value::List(fields)),
    ])
}

/// The score terms of a world action (EDICT 14.3: `score = goal_contribution + expected_benefit + preference -
/// resource_cost - expected_risk - time_cost`).
pub const SCORE_TERMS: [(&str, &str, &str); 6] = [
    ("goal_contribution", "Goal contribution", "Added to the score."),
    ("expected_benefit", "Expected benefit", "Added to the score."),
    ("preference", "Preference", "Added to the score."),
    ("resource_cost", "Resource cost", "Taken from the score."),
    ("expected_risk", "Expected risk", "Taken from the score."),
    ("time_cost", "Time cost", "Taken from the score."),
];

fn world_action() -> Value {
    let mut fields = vec![
        done(with(
            field("command", "Carried out by the world command", "select", "What the world does when an intent names this action. core:emit commits an event named after the action, carrying the intent's parameters."),
            vec![("opts", s("actionCommands"))],
        )),
        done(field("inputs", "Parameters an intent supplies", "list", "Comma-separated names. The precondition, the parameters and the effects read them, and actor_id, as event fields.")),
        done(with(
            field("required_capabilities", "The actor needs (capabilities)", "list", "Comma-separated. An actor without all of them is not offered the action."),
            vec![],
        )),
        done(with(
            field("precondition", "Only when", "expr", "Evaluated on the world's state when the intent is resolved. Without one, the world never refuses the action."),
            vec![("cx", s("intent")), ("optional", true.into()), ("def", Value::map([("op", s("eq")), ("args", Value::List(vec![true.into(), true.into()]))]))],
        )),
        done(with(
            field("parameters", "Parameters of the command", "params", "Each is an expression; the intent's own parameters are passed on unless one is set here."),
            vec![("cx", s("intent")), ("command_key", s("command"))],
        )),
        done(with(field("effects", "Then also", "effects", "Applied with the command, in one transaction: if one is refused, nothing is committed."), vec![("cx", s("intent"))])),
    ];
    for (key, label, help) in SCORE_TERMS {
        fields.push(done(with(field(key, label, "int", help), vec![("group", s("Decision score (EDICT 14.3): an actor with an active goal takes the permitted action with the highest score"))])));
    }
    kind(
        "world_action",
        "world_actions",
        "behaviour",
        "World action",
        "World actions",
        "What an actor's intent may name. The world checks the actor's capabilities and the precondition against its own state, then commits the command and the effects together, or refuses. An actor action names the world action that carries it out in its performs, each under its own identifier.",
        "action",
        "resource",
        false,
        Value::map([("label", s("New world action")), ("command", s("core:emit")), ("inputs", Value::List(vec![]))]),
        fields,
    )
}

fn projection() -> Value {
    kind(
        "projection",
        "projections",
        "behaviour",
        "Projection",
        "Projections",
        "A value derived from the world's state at the end of every tick, in the order projections are listed. Rules, conditions and later projections read it as of the last completed tick.",
        "projection",
        "event",
        false,
        Value::map([("label", s("New projection")), ("expr", 0.into())]),
        vec![done(with(field("expr", "Value", "expr", "Evaluated on the committed state."), vec![("cx", s("state"))]))],
    )
}

fn end_condition() -> Value {
    kind(
        "end_condition",
        "conditions",
        "behaviour",
        "End condition",
        "End conditions",
        "Checked at the end of every tick, after the projections. When it becomes true the world commits world.condition_met, and world.condition_cleared when it stops being true. A terminal condition marks the world as ended while it holds; the host decides what that means.",
        "condition",
        "rule",
        false,
        Value::map([("label", s("New end condition")), ("when", Value::map([("op", s("eq")), ("args", Value::List(vec![0.into(), 0.into()]))]))]),
        vec![
            done(with(field("when", "True when", "expr", "Evaluated on the committed state."), vec![("cx", s("state"))])),
            done(with(field("terminal", "", "bool", ""), vec![("text", s("Terminal: the world has ended while this holds"))])),
        ],
    )
}

/// The shared symbol kinds the world view defines beside entity types, resources, event types and relationship
/// kinds (which have their own inspectors). Each field is a key NEXUS's symbol definition names (`nexus::vocabulary`:
/// a unit of an attribute, a resource, a predicate or a time type; the subject of a predicate; what a transition is
/// of; an action's actor, result, authority, capabilities and parameters; a result type's fields).
fn shared_kinds() -> Vec<Value> {
    let typed_rows = |key: &str, label: &str, one: &str, help: &str| {
        done(with(
            field(key, label, "rows", help),
            vec![
                ("one", s(one)),
                ("make", Value::map([("name", s("")), ("type", s("any"))])),
                (
                    "cols",
                    Value::List(vec![
                        done(field("name", "Name", "mono", "")),
                        done(with(field("type", "Type", "select", ""), vec![("options", field_types())])),
                        done(with(field("unit", "Unit", "pick", "Empty: none."), vec![("opts", s("units"))])),
                        done(with(field("entity_type", "Of entity type", "pick", "For an entity field. Empty: any."), vec![("opts", s("entityTypes"))])),
                    ]),
                ),
            ],
        ))
    };
    let label_only = |k: &str, section: &str, title: &str, plural: &str, sub: &str, base: &str| kind(k, section, "structure", title, plural, sub, base, "wire", true, Value::map([("label", s(&format!("New {}", title.to_lowercase())))]), vec![]);
    vec![
        kind(
            "attribute",
            "attributes",
            "structure",
            "Attribute",
            "Attributes",
            "A named property of an entity, shared by every view. An entity type's own attributes are declared on the type; this declares one of a type an engine defines (an individual's) or one used by several types.",
            "attribute",
            "wire",
            true,
            Value::map([("label", s("New attribute")), ("type", s("int"))]),
            vec![
                done(with(field("type", "Value type", "select", ""), vec![("options", field_types())])),
                done(with(field("of", "Of entities of type", "pick", "Empty: any. individual is the world's own type of person."), vec![("opts", s("entityTypes"))])),
                done(with(field("unit", "Unit", "pick", "Empty: none."), vec![("opts", s("units"))])),
            ],
        ),
        label_only("unit", "units", "Unit", "Units", "What a quantity is counted in. A resource, an attribute, a predicate or a time type can name it.", "unit"),
        kind(
            "predicate",
            "predicates",
            "structure",
            "Predicate",
            "Predicates",
            "The name of a kind of fact (a belief, a fact the world records, what an actor wants). Facts and beliefs about it use this one name in every view.",
            "predicate",
            "wire",
            true,
            Value::map([("label", s("New predicate")), ("type", s("bool"))]),
            vec![
                done(with(field("type", "Value type", "select", ""), vec![("options", field_types())])),
                done(with(field("subject", "About entities of type", "pick", "Empty: anything."), vec![("opts", s("entityTypes"))])),
                done(with(field("unit", "Unit", "pick", "Empty: none."), vec![("opts", s("units"))])),
            ],
        ),
        label_only("capability", "capabilities", "Capability", "Capabilities", "Something an actor or an individual can do. A world action, an office or an actor action can require it.", "capability"),
        kind(
            "result_type",
            "result_types",
            "structure",
            "Result type",
            "Result types",
            "What an operation answers: its fields and the codes it may end with.",
            "result",
            "wire",
            false,
            Value::map([("label", s("New result type")), ("fields", Value::List(vec![])), ("codes", Value::List(vec![s("OK")]))]),
            vec![typed_rows("fields", "Fields", "field", "Each field of the result."), done(field("codes", "Codes", "list", "Comma-separated codes the result may carry."))],
        ),
        kind(
            "time_type",
            "time_types",
            "structure",
            "Time type",
            "Time types",
            "A logical span of time, counted in ticks.",
            "time",
            "wire",
            false,
            Value::map([("label", s("New time type")), ("ticks", 1.into())]),
            vec![done(with(field("ticks", "Ticks", "int", "How many ticks it spans."), vec![("min", 1.into()), ("blank", true.into())])), done(with(field("unit", "Unit", "pick", "Empty: none."), vec![("opts", s("units"))]))],
        ),
        // A scope is a name for where authority applies; one that names a holder assigns execution authority over its
        // operations, for its actors or for any, to that holder: a progression, by its id, whose requests for those
        // operations naming those actors then go straight to the world (NEXUS 14; `Composition::declare_operations`
        // reads exactly these four keys). The progression's own form edits the same entries (`crate::authority`).
        kind(
            "authority_scope",
            "authority_scopes",
            "structure",
            "Authority scope",
            "Authority scopes",
            "Where a grant of authority applies. A grant of authority and an action's authority name it; one that names a holder assigns execution authority to it.",
            "scope",
            "wire",
            true,
            Value::map([("label", s("New authority scope"))]),
            vec![
                done(with(
                    field("authority", "Assigns", "select", "Execution: its holder carries out these operations itself for these actors, whatever they decide (NEXUS 14); the composition registers a disjoint operation partition at the world so those requests commit past the actor's decision lease while the actor keeps its other operations. Empty: it assigns nothing, and is only a name."),
                    vec![("options", options(&[("", "nothing: a name only"), ("execution", "execution authority")]))],
                )),
                done(with(field("holder", "Held by", "pick", "A progression, by its identifier: its requests for these operations naming these actors go straight to the world under the partition's fencing epoch instead of to the actor's decision authority."), vec![("opts", s("graphs")), ("blank", true.into())])),
                done(with(field("operations", "Operations", "list", "Comma-separated world actions (action symbols) it assigns."), vec![("blank", true.into())])),
                done(with(field("actors", "For actors", "list", "Comma-separated actors, by actor or by world entity. Empty: any actor a request names."), vec![("blank", true.into())])),
            ],
        ),
        label_only("observer_policy", "observer_policies", "Observer policy", "Observer policies", "Who may read something: a fact definition, a fact or an event names it.", "policy"),
        kind(
            "transition",
            "transitions",
            "structure",
            "Transition",
            "Transitions",
            "A change of state that something of a type can go through.",
            "transition",
            "wire",
            false,
            Value::map([("label", s("New transition"))]),
            vec![
                done(with(field("of", "Of entities of type", "pick", ""), vec![("opts", s("entityTypes"))])),
                done(field("from", "From", "text", "The state it leaves.")),
                done(field("to", "To", "text", "The state it reaches.")),
            ],
        ),
        kind(
            "host_action",
            "host_actions",
            "structure",
            "Host action",
            "Host actions",
            "An action the host carries out itself (a game's own code). It is a shared name with a signature, so the narrative and the actors can name it; nothing in the world runs it.",
            "host_action",
            "inject",
            false,
            Value::map([("label", s("New host action")), ("parameters", Value::List(vec![]))]),
            vec![
                typed_rows("parameters", "Parameters", "parameter", "What the host is given."),
                done(with(field("actor", "Done by entities of type", "pick", "Empty: anyone."), vec![("opts", s("entityTypes"))])),
                done(with(field("result", "Answers with result type", "pick", ""), vec![("opts", s("resultTypes"))])),
                done(with(field("authority", "Under authority scope", "pick", ""), vec![("opts", s("authorityScopes"))])),
                done(field("capabilities", "Needs capabilities", "list", "Comma-separated.")),
            ],
        ),
    ]
}

/// The fields of a resource definition the resource inspector shows beside unit, precision, debt and limit
/// (EDICT 12.1 "optional expiry rules"; 12.2 conservation, BA-CAR-001 ED-03).
fn resource_fields() -> Value {
    Value::List(vec![
        done(with(field("expiry_ticks", "Expires after (ticks)", "int", "Each quantity credited to an account expires this many ticks after its credit: the world removes what is not reserved and commits resource.expired (EDICT 12.1, optional expiry rules). A debit takes the credit that expires first. Empty: never."), vec![("min", 1.into()), ("blank", true.into())])),
        done(with(field("conserved", "", "bool", "The world's invariant check then holds every balance of it to what was produced minus what was consumed."), vec![("text", s("Conserved: only production and consumption change its total"))])),
        done(with(field("conserved_total", "Total held across all accounts", "int", "Checked by the world's invariant check. Empty: not checked."), vec![("min", 0.into()), ("blank", true.into())])),
    ])
}

fn settings() -> Value {
    Value::List(vec![done(with(
        field("intent_order", "Order of equal intents", "select", "How the world orders actors' intents of equal priority each tick (EDICT 15.3): by actor identifier, or rotating by a seeded hash of the tick and the actor so that no actor is always first. Both are deterministic."),
        vec![("options", options(&[("stable", "stable: by actor"), ("rotating", "rotating: seeded, tick by tick")])), ("def", s("stable"))],
    ))])
}

/// The entity types the world engine defines itself (`individual`), from its built-in vocabulary: a relationship
/// kind, an attribute or a predicate may name them as it names the project's own types.
fn engine_entity_types() -> Value {
    Value::List(
        edict::builtin_vocabulary()
            .symbols()
            .filter(|s| s.kind == nexus::SymbolKind::EntityType)
            .map(|s| Value::List(vec![s.id.as_str().into(), format!("{}  ·  {}", s.id, s.owner).as_str().into()]))
            .collect(),
    )
}

// ------------------------------------------------------------------------------------------------ Addendum 01 (EDICT)

/// A collection definition (EDICT Addendum 01 E3.2: "membership types, capacity, uniqueness, order semantics,
/// visibility, and permitted mutations"; `edict::CollectionDefinition::parse` reads these keys).
fn collection() -> Value {
    kind(
        "collection",
        "collections",
        "structure",
        "Collection",
        "Collections",
        "What a collection may hold and how it may change: a deck, a hand, a queue, a roster. Its instances are records the world changes only through its collection commands, in one transaction each; a move between exclusive collections removes and inserts together.",
        "collection",
        "type",
        false,
        Value::map([("label", s("New collection")), ("kind", s("set"))]),
        vec![
            done(with(
                field("kind", "Kind", "select", "A set and a keyed collection hold each record once, in canonical order; a sequence keeps the order it is given, which is state; a multiset may hold a record more than once, up to its capacity."),
                vec![("options", options(&[("set", "set: unordered, unique"), ("sequence", "sequence: ordered, unique"), ("multiset", "multiset: repeats, bounded"), ("keyed", "keyed: unique under keys")])), ("def", s("set"))],
            )),
            done(with(field("members", "Holds entities of type", "checks", "None ticked: any entity."), vec![("opts", s("memberTypes"))])),
            done(with(field("capacity", "Capacity", "int", "At most this many. Empty: unbounded (a multiset needs one)."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(field("exclusive", "", "bool", "A record in an exclusive collection is in no other exclusive collection; it reaches another by a move."), vec![("text", s("Exclusive"))])),
            done(with(field("visibility", "Read in full by holders of", "pick", "An observer policy. Empty: everyone reads it."), vec![("opts", s("observerPolicies"))])),
            done(with(field("others", "Everyone else sees", "select", "Of an instance they may not read in full."), vec![("options", options(&[("none", "nothing, not even that it exists"), ("size", "its size"), ("members", "who is in it, never the order")])), ("def", s("none"))])),
            done(with(field("mutations", "Permits", "checks", "None ticked: every change its kind can have."), vec![("options", options(&edict::general::MUTATIONS.map(|m| (m, m))))])),
            done(with(field("renew_incarnation", "", "bool", "A reference to the incarnation a record had before it entered no longer resolves (E3.3)."), vec![("text", s("Entering it renews a record's incarnation"))])),
            done(field("stream", "A shuffle draws from the random stream", "mono", "Empty: one stream per instance.")),
        ],
    )
}

/// A procedure (Addendum 01 E7.1, E7.2: "procedure ID, instance ID, phase or step, eligible actors, permitted
/// operation classes, selection policy, deadline or work limit, and transition rules"; `edict::ProcedureDefinition`).
fn procedure() -> Value {
    let cost = done(with(
        field("cost", "Costs", "rows", "Paid, or reserved, from the submitter's account when the operation is accepted."),
        vec![
            ("one", s("cost")),
            ("make", Value::map([("resource", s("")), ("quantity", 1.into())])),
            ("cols", Value::List(vec![done(with(field("resource", "Resource", "select", ""), vec![("opts", s("resources"))])), done(with(field("quantity", "Quantity", "int", ""), vec![("min", 1.into()), ("def", 1.into())]))])),
        ],
    ));
    let operation = Value::List(vec![
        done(with(field("action", "Operation", "pick", "A world action or a command the step permits."), vec![("opts", s("operations"))])),
        cost,
        done(with(
            field(
                "cost_policy",
                "Its cost is",
                "select",
                "Reserved: the account's balance is unchanged and the quantity is held, settled from the reservation when the operation completes and released when it is cancelled, expires or fails (Addendum 01 E5.2 stage 4, E7.1; spec 12.2).",
            ),
            vec![("options", options(&[("pay", "paid when it is accepted"), ("reserve", "reserved when it is accepted, settled when it completes")])), ("def", s("pay"))],
        )),
        done(with(
            field("on_cancel", "If it is cancelled, a paid cost is", "select", "Costs paid at acceptance are not refunded unless the class says so (E5.2). A reserved cost is always released, so a class that reserves says nothing here."),
            vec![("options", options(&[("", "not said: kept"), ("keep", "kept"), ("refund", "refunded")]))],
        )),
        done(with(
            field("resume_condition", "Still permitted only when", "expr", "Evaluated again when the operation resolves, on the pending operation: its parameters, operation and actor."),
            vec![("cx", s("operation")), ("optional", true.into()), ("def", Value::map([("op", s("eq")), ("args", Value::List(vec![true.into(), true.into()]))]))],
        )),
    ]);
    kind(
        "procedure",
        "procedures",
        "behaviour",
        "Procedure",
        "Procedures",
        "Which operations each step of a turn, a phase or a hearing permits, how the eligible actors' choices are collected and in what order pending operations resolve. A window of it is opened for its actors; a step advances when nothing is pending and every actor has passed, and the window closes after the last.",
        "procedure",
        "inject",
        false,
        Value::map([("label", s("New procedure")), ("steps", Value::List(vec![]))]),
        vec![
            done(with(field("selection", "Choices are collected", "select", ""), vec![("options", options(&[("sequential", "in turn, by priority and passes"), ("simultaneous", "all at once, concealed until all are in")])), ("def", s("sequential"))])),
            done(with(field("order", "Pending operations resolve", "select", ""), vec![("options", options(&[("lifo", "last in, first out"), ("fifo", "first in, first out"), ("priority", "highest priority first"), ("selected", "as an actor selects")])), ("def", s("lifo"))])),
            done(with(field("reset_passes_on_submit", "", "bool", "The others must pass again before anything resolves."), vec![("def", true.into()), ("text", s("A submission clears the passes"))])),
            done(with(field("work_limit", "At most (operations resolved in a window)", "int", "Empty: no limit."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(field("deadline_ticks", "A window expires after (ticks)", "int", "Unless its opening names a deadline. Empty: never."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(
                field("steps", "Steps, in order", "rows", "Each step permits its operations; a step with none is a pause every actor passes through."),
                vec![
                    ("one", s("step")),
                    ("make", Value::map([("id", s("main")), ("operations", Value::List(vec![]))])),
                    (
                        "cols",
                        Value::List(vec![
                            done(field("id", "Step", "mono", "")),
                            done(with(field("operations", "Permits", "rows", ""), vec![("one", s("operation")), ("make", Value::map([("action", s("")), ("cost", Value::List(vec![]))])), ("cols", operation)])),
                        ]),
                    ),
                ],
            )),
        ],
    )
}

/// A stabilization rule (Addendum 01 ED-A015: "evaluation boundary, condition, effects, priority or simultaneous
/// group, and termination policy"; `edict::StabilizationRule`). The termination policy is the round limit and what
/// happens at it (`on_limit`): a rule that still applies after it aborts the unit, the only policy EDICT has.
fn stabilization_rule() -> Value {
    kind(
        "stabilization_rule",
        "stabilization",
        "behaviour",
        "Stabilization rule",
        "Stabilization rules",
        "What must be settled before a boundary ends: for each entity of the type the condition holds for, the effects are applied, group by group, and every condition is read again until none applies. A rule that still applies after its round limit aborts the tick or the procedure boundary, so no unsettled state is committed.",
        "stabilize",
        "rule",
        false,
        Value::map([("label", s("New stabilization rule")), ("condition", Value::map([("op", s("eq")), ("args", Value::List(vec![true.into(), true.into()]))])), ("effects", Value::List(vec![]))]),
        vec![
            done(with(field("boundary", "Settled at", "select", ""), vec![("options", options(&[("both", "every tick and every procedure boundary"), ("tick", "the end of every tick"), ("procedure", "every procedure boundary")])), ("def", s("both"))])),
            done(with(field("group", "Group", "int", "Rules of one group read one state and apply together; lower groups first. Empty: 0."), vec![("blank", true.into())])),
            done(with(field("entity_type", "For each entity of type", "select", "Bound as the event field entity."), vec![("opts", s("entityTypes"))])),
            done(with(field("condition", "When", "expr", "Read for each entity of the type."), vec![("cx", s("entity"))])),
            done(with(field("effects", "Then", "effects", "Applied together; if one is refused the unit is aborted."), vec![("cx", s("entity"))])),
            done(with(field("max_iterations", "Rounds before the unit is aborted", "int", "Empty: 8."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(
                field("on_limit", "At the limit", "select", "The termination policy (ED-A015). Aborting the tick or the procedure boundary is the one EDICT has: nothing unsettled is committed."),
                vec![("options", options(&[("abort", "the unit is aborted")])), ("def", s("abort"))],
            )),
        ],
    )
}

/// A content invariant (Addendum 01 E6: "Storage invariants must hold at every commitment boundary";
/// `edict::InvariantDef`).
fn invariant() -> Value {
    kind(
        "invariant",
        "invariants",
        "behaviour",
        "Invariant",
        "Invariants",
        "A condition that holds at every committed boundary: a transaction that would break it is refused and leaves the state as it was. For each entity of a type, or once.",
        "invariant",
        "rule",
        false,
        Value::map([("label", s("New invariant")), ("condition", Value::map([("op", s("eq")), ("args", Value::List(vec![true.into(), true.into()]))]))]),
        vec![
            done(with(field("entity_type", "For each entity of type", "select", "Bound as the event field entity. Empty: checked once, on the state."), vec![("opts", s("entityTypes"))])),
            done(with(field("condition", "Holds", "expr", ""), vec![("cx", s("entity"))])),
        ],
    )
}

// ------------------------------------------------------------------------------------------------ narrative (OMEN)

/// The capabilities a content pack may require of its world provider (NEXUS `cap`), for the project's declared
/// `narrative_capabilities`.
const CAPABILITIES: [&str; 14] = [
    nexus::cap::STATE_QUERY,
    nexus::cap::HISTORY_READ,
    nexus::cap::ACTION_SUBMIT,
    nexus::cap::ACTION_STATUS,
    nexus::cap::ACTION_CANCEL,
    nexus::cap::RESERVATION_ACQUIRE,
    nexus::cap::CHECKPOINT_EXPORT,
    nexus::cap::CHECKPOINT_RESTORE,
    nexus::cap::BRANCH_CLONE,
    nexus::cap::DECISION_COLLECT,
    nexus::cap::EXECUTION_CHECKPOINT,
    nexus::cap::EXECUTION_FENCING,
    nexus::cap::NARRATIVE_EPOCH,
    nexus::cap::PRESENTATION_DISCLOSE,
];

// ------------------------------------------------------------------------------------------------ actors (ANIMUS)

/// A kind of the actors view: the same form as a world kind, shown when the project uses the actors module.
#[allow(clippy::too_many_arguments)]
fn actor_kind(kind_id: &str, section: &str, title: &str, plural: &str, sub: &str, base: &str, color: &str, make: Value, fields: Vec<Value>) -> Value {
    let mut k = kind(kind_id, section, "actors", title, plural, sub, base, color, true, make, fields);
    if let Value::Map(m) = &mut k {
        m.insert("module".into(), s("actors"));
    }
    k
}

/// Where a sensor rule reads a part of the observation it makes (ANIMUS `PerceptionSource`): the event's subject, a
/// field of its payload, or a value written here.
fn source(key: &str, label: &str, help: &str) -> Value {
    done(field(key, label, "source", help))
}

/// A sensor rule (ANIMUS spec 8; `animus::content::perception_from_value` reads these keys).
fn perception() -> Value {
    actor_kind(
        "perception_rule",
        "perception",
        "Sensor rule",
        "Sensor rules",
        "How a world event becomes a belief. When an event of the type reaches an actor who may see it, the actor comes to believe that the subject has the predicate with the value, at the confidence given. The event's visibility always bounds who perceives it.",
        "perception:sensor",
        "event",
        Value::map([
            ("label", s("New sensor rule")),
            ("event_type", s("")),
            ("subject", Value::map([("event_subject", true.into())])),
            ("predicate", Value::map([("value", s("seen"))])),
            ("value", Value::map([("value", true.into())])),
            ("recipients", s("visible")),
        ]),
        vec![
            done(with(field("event_type", "For events of type", "pick", "A world event type, or one a host publishes."), vec![("opts", s("events"))])),
            source("subject", "The belief is about", "The event's subject, a field of its payload (dots reach into it), or a name written here."),
            source("predicate", "That it has", "Usually a name written here; a payload field can name it instead."),
            source("value", "With the value", "A value written here, or a field of the payload."),
            done(with(field("confidence", "Confidence", "int", "0 to 1000."), vec![("min", 0.into()), ("def", 1000.into())])),
            done(field("confidence_from", "Or confidence from the payload field", "mono", "Empty: the confidence above.")),
            done(field("recipients", "Who perceives it", "recipients", "Everyone the event may reach, or only those its payload names (still bounded by what each may see).")),
            done(with(field("expires_after", "Forgotten after (ticks)", "int", "Empty: the belief does not expire."), vec![("min", 0.into()), ("blank", true.into())])),
            done(field("evidence_fields", "Kept as evidence", "list", "Comma-separated payload fields recorded with the belief.")),
            done(with(
                field("repeat", "When it tells an actor what the actor already believes", "select", "Ignore suits a fact the world tells over and over (where a thing is, what it offers): nothing is remembered, and the actor is not disturbed."),
                vec![("options", options(&[("remember", "remember it: the belief's tick and evidence follow"), ("ignore", "ignore it: nothing happens")])), ("def", s("remember"))],
            )),
        ],
    )
}

/// A learning rule (ANIMUS addendum A8; `animus::learning::LearningRule::from_value` reads these keys). A field with
/// `knob` is drawn as a slider beside its number; `learning_curve` draws what the numbers come to.
fn learning_rule() -> Value {
    let knob = |key: &str, label: &str, help: &str, ends: Vec<(&'static str, Value)>| with(field(key, label, "int", help), vec![("knob", Value::map(ends)), ("group", s("How it learns"))]);
    actor_kind(
        "learning_rule",
        "learning",
        "Learning rule",
        "Learning rules",
        "An event that moves what an actor estimates, instead of telling it. Each time, the estimate goes part of the way toward the evidence and stays within its bounds. It is the actor's own belief: goals, targets and conditions read it like any other. An actor learns only from events it may see, and from each one once.",
        "learning:rule",
        "rule",
        Value::map([
            ("label", s("New learning rule")),
            ("event_type", s("")),
            ("subject", Value::map([("event_subject", true.into())])),
            ("predicate", Value::map([("value", s("trust"))])),
            ("value", Value::map([("value", true.into())])),
            ("recipients", s("visible")),
            ("rate", 250.into()),
        ]),
        vec![
            done(with(field("event_type", "It learns from events of type", "pick", "A world event type, or one a host publishes."), vec![("opts", s("events"))])),
            done(field("recipients", "Who learns", "recipients", "Everyone the event may reach, or only those its payload names (still bounded by what each may see).")),
            source("subject", "The estimate is about", "The event's subject, a field of its payload, or a name written here. agent is the learner itself."),
            done(field("predicate.value", "Its name", "mono", "Goals read it as subject.name. A goal can weigh what it has learned of somebody another belief names: {agent.across}.name.")),
            source("value", "The evidence", "A whole number to move toward; true is the highest the estimate goes, false the lowest."),
            done(with(field("given", "Only while it believes", "facts", "Things that happen together become linked: leave this empty to learn from the event alone. {subject}.name is a fact about whatever the estimate is about. A belief that is forgotten after some ticks sets how close together counts."), vec![("group", s("Association (Hebbian)"))])),
            done(with(field("otherwise", "When it does not believe that, move toward", "int", "Empty: the event then teaches nothing. The lowest bound lets a link weaken when the two happen apart."), vec![("blank", true.into()), ("group", s("Association (Hebbian)"))])),
            done(with(field("curve", "What that comes to", "learning_curve", ""), vec![("group", s("How it learns"))])),
            done(with(knob("rate", "Rate", "How far each lesson goes, per thousand of what is left.", vec![("min", 1.into()), ("max", 1000.into())]), vec![("def", 250.into())])),
            done(knob("initial", "Starts at", "The estimate before the first lesson. Until then the actor holds no belief of it.", vec![("min", s("min")), ("max", s("max")), ("start", s("min"))])),
            done(with(field("min", "Lowest", "int", ""), vec![("def", 0.into()), ("group", s("How it learns"))])),
            done(with(field("max", "Highest", "int", ""), vec![("def", 1000.into()), ("group", s("How it learns"))])),
            done(with(field("keep_evidence_ticks", "Remembers which events it learned from for (ticks)", "int", "An event teaches an actor once. Empty: 1000."), vec![("min", 1.into()), ("blank", true.into()), ("group", s("Evidence"))])),
            done(with(field("evidence_fields", "Kept as evidence", "list", "Comma-separated payload fields recorded with the estimate."), vec![("group", s("Evidence"))])),
        ],
    )
}

/// An inference rule (ANIMUS spec 8: "An inference rule must declare its input predicates, output predicate, and
/// confidence calculation"; `animus::InferenceRule::from_value`).
fn inference_rule() -> Value {
    let fact_cols = |what: &str| {
        Value::List(vec![
            done(field("subject", "Subject", "mono", &format!("What the {what} is about."))),
            done(field("predicate", "Predicate", "mono", "")),
            done(field("value", "Value", "value", "true, false, a number or text.")),
        ])
    };
    actor_kind(
        "inference_rule",
        "inference_rules",
        "Inference rule",
        "Inference rules",
        "What an actor concludes from what it believes. When it believes every premise, it comes to believe the conclusion, with the weakest premise's confidence times the factor. A rule never raises its own conclusion's confidence again without new evidence.",
        "inference:rule",
        "rule",
        Value::map([
            ("label", s("New inference rule")),
            ("premises", Value::List(vec![])),
            ("output", Value::map([("subject", s("self")), ("predicate", s("concluded")), ("value", true.into())])),
            ("confidence_factor", 1000.into()),
        ]),
        vec![
            done(with(
                field("premises", "When it believes", "rows", "Each premise is a fact the actor must believe with exactly this value."),
                vec![("one", s("premise")), ("make", Value::map([("subject", s("")), ("predicate", s("")), ("value", true.into())])), ("cols", fact_cols("premise"))],
            )),
            done(field("output.subject", "It concludes that", "mono", "The subject of the conclusion.")),
            done(field("output.predicate", "has", "mono", "")),
            done(field("output.value", "equal to", "value", "true, false, a number or text.")),
            done(with(field("confidence_factor", "Confidence factor", "int", "Per thousand of the weakest premise's confidence."), vec![("min", 0.into()), ("def", 1000.into())])),
        ],
    )
}

/// A persistent activity (addendum A4.1; `animus::content::ActivityDefinition`).
fn activity() -> Value {
    actor_kind(
        "activity",
        "activities",
        "Activity",
        "Activities",
        "A course of behaviour an actor carries on over many ticks: who may carry it out, what it needs, which goals it serves and how much confirmed progress completes it. It commits nothing itself; the outcomes of its actions count toward it.",
        "activity:work",
        "resource",
        Value::map([("label", s("New activity")), ("progress_units", 1.into())]),
        vec![
            done(with(field("version", "Version", "int", "Empty: 1."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(field("subject_archetypes", "Carried out by archetypes", "checks", "None ticked: any archetype."), vec![("opts", s("archetypes"))])),
            done(field("required_capabilities", "They need (capabilities)", "list", "Comma-separated shared capability names.")),
            done(with(field("goals", "Serves goals", "checks", "An instance of it cites them."), vec![("opts", s("goals"))])),
            done(with(field("progress_units", "Complete after (confirmed units)", "int", ""), vec![("min", 1.into()), ("def", 1.into())])),
            done(field("conflict_scope", "Conflict scope", "mono", "Urgent work interrupts activities in the same scope. Empty: default.")),
            done(with(field("interruptible", "", "bool", "An uninterruptible activity refuses to be suspended for urgent work."), vec![("def", true.into()), ("text", s("Can be interrupted"))])),
        ],
    )
}

/// A routine (addendum A4.4; `animus::content::RoutineSpec`).
fn routine() -> Value {
    actor_kind(
        "routine",
        "routines",
        "Routine",
        "Routines",
        "An activity that recurs: for every actor of one archetype, or for one actor, every so many ticks. Each occurrence has a stable key, so none is created twice, even across a save and a load.",
        "routine:rounds",
        "inject",
        Value::map([("label", s("New routine")), ("interval_ticks", 1.into())]),
        vec![
            done(with(field("archetype", "For every actor of archetype", "select", "Name an archetype or an actor, not both."), vec![("opts", s("archetypeOrNone"))])),
            done(with(field("actor", "Or for the actor", "select", ""), vec![("opts", s("actorOrNone"))])),
            done(with(field("activity", "Repeats the activity", "select", ""), vec![("opts", s("activities"))])),
            done(with(field("interval_ticks", "Every (ticks)", "int", ""), vec![("min", 1.into()), ("def", 1.into())])),
            done(with(field("first_tick", "First due at tick", "int", "Empty: the first tick."), vec![("min", 0.into()), ("blank", true.into())])),
            done(with(field("required_units", "An occurrence completes after (units)", "int", "Empty: the activity's own."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(field("max_overlap", "Occurrences open at once", "int", "Empty: one."), vec![("min", 0.into()), ("blank", true.into())])),
            done(field("conflict_scope", "Conflict scope", "mono", "Empty: the activity's own.")),
        ],
    )
}

/// One stage of a decision profile: the provider that decides it, its work budget, and the provider version it is
/// approved for (`animus::content::StageSetting`).
fn stage(key: &str, label: &str, budget: i64, what: &str) -> Value {
    done(with(
        field(key, label, "group", &format!("Without it the kernel's own {what} decides, with its own budget.")),
        vec![
            ("make", Value::map([("provider", s(animus::decision::REFERENCE_PROVIDER)), ("budget", budget.into())])),
            (
                "fields",
                Value::List(vec![
                    done(with(field("provider", "Provider", "pick", "reference is the kernel's own; any other name is a host's, registered with the kernel under that name."), vec![("opts", s("providers"))])),
                    done(with(field("budget", "Work budget", "int", &format!("At least 1: {what}.")), vec![("min", 1.into()), ("def", budget.into())])),
                    done(field("version", "Approved provider version", "mono", "Empty: any version. Named, a provider of another version does not decide.")),
                ]),
            ),
        ],
    ))
}

/// A decision profile (addendum A6.1, A9; `animus::content::DecisionProfile`).
fn decision_profile() -> Value {
    actor_kind(
        "decision_profile",
        "decision_profiles",
        "Decision profile",
        "Decision profiles",
        "Who decides for an actor, and how much work each decision may take. It binds by archetype, actor, group and detail profile; every binding it sets must match, and the most specific profile wins (an actor outranks a group or a detail profile, which outrank an archetype). Two that match one actor alike are refused.",
        "decision:profile",
        "type",
        Value::map([("label", s("New decision profile"))]),
        vec![
            done(with(field("version", "Version", "int", "Empty: 1. Saved with the actor's decisions."), vec![("min", 1.into()), ("blank", true.into())])),
            done(with(field("archetype", "For archetype", "select", ""), vec![("opts", s("archetypeOrAny"))])),
            done(with(field("agent", "For the actor", "select", ""), vec![("opts", s("actorOrAny"))])),
            done(with(field("group", "For members of group", "pick", "Empty: any."), vec![("opts", s("groups"))])),
            done(with(field("fidelity", "At detail profile", "select", ""), vec![("opts", s("fidelityOrAny"))])),
            stage("goal", "Goal stage", 100, "goal selection considers at most this many candidates"),
            stage("plan", "Plan stage", 2000, "the planner expands at most this many nodes"),
        ],
    )
}

/// The fields the actors view's own inspectors add for what ANIMUS reads and they did not show. Each key is the
/// project document's; `actors::compile` writes it to the package key named beside it.
fn actor_fields() -> Value {
    Value::map([
        (
            "goal",
            Value::List(vec![
                // `interruptible`
                done(with(field("interruptible", "", "bool", "The goal's interruption policy (ANIMUS 9.2)."), vec![("def", true.into()), ("text", s("Can be interrupted"))])),
                // `eligibility`
                done(field("only_if", "Pursued only while it believes", "facts", "Every fact must be believed with exactly this value. Unknown is not enough.")),
                // `terms`
                done(field("weights", "Weighted appeal", "terms", "Each term adds weight × input / 1000 to the goal's utility: a need's level, a preference, or a believed number.")),
                // the goal's execution window (`TemporalConstraint`): not in ANIMUS's package; the host sets it
                // (`set_goal_temporal`) from the actor bindings
                done(with(field("earliest_tick", "Not started before tick", "int", "Nothing is sent for it before this tick. Empty: at once. Exported for the host in the actor bindings."), vec![("min", 0.into()), ("blank", true.into())])),
                done(with(field("deadline_tick", "Done by tick", "int", "A plan that cannot finish by this tick is refused (INFEASIBLE_TEMPORAL). Empty: no deadline. Exported for the host in the actor bindings."), vec![("min", 0.into()), ("blank", true.into())])),
            ]),
        ),
        (
            "action",
            Value::List(vec![
                // `interruptible`
                done(with(field("interruptible", "", "bool", "Whether the action permits interruption (ANIMUS 9.2, 10.1)."), vec![("def", true.into()), ("text", s("Can be interrupted"))])),
                // `action_failure_cooldowns`
                done(with(field("retry_after", "After a failure, retry after (ticks)", "int", "On the same targets. Empty: the kernel's failure cooldown. 0: at once."), vec![("min", 0.into()), ("blank", true.into())])),
                // `required_reservations`
                done(field("reservations", "Reserves", "list", "Comma-separated resource names held while the action is under way, acquired as one bundle; {name} stands for a target. A world that takes reservations is asked for them.")),
            ]),
        ),
        (
            "actor",
            Value::List(vec![
                done(with(field("location", "Starts at", "pick", "A place. Empty: wherever the world says."), vec![("opts", s("places"))])),
                done(field("needs", "Its own needs start at", "intmap", "Over its archetype's: need and level, 0 to 1000.")),
                done(field("preferences", "Its own preferences", "intmap", "Over its archetype's: name and value.")),
                // `memberships`
                done(field("groups", "Member of groups", "list", "Comma-separated. A collective's members, a decision profile's group.")),
                // `profile_overrides`
                done(with(field("profile", "Uses the goals and actions of", "select", "Empty: its archetype's."), vec![("opts", s("actorProfiles"))])),
                // the actor's bindings (`policies`): not read by ANIMUS
                done(field("sees", "May also read (visibility policies)", "list", "Comma-separated observer policies, besides public events and its own beliefs. Exported for the host in the actor bindings.")),
            ]),
        ),
        (
            "archetype",
            Value::List(vec![
                // `profiles`
                done(with(field("goals", "Its goals", "checks", "None ticked, and no action ticked: every goal and action. Otherwise its actors use only those ticked."), vec![("opts", s("goals"))])),
                done(with(field("actions", "Its actions", "checks", ""), vec![("opts", s("actions"))])),
                done(field("preferences", "Preferences", "intmap", "Name and value; its actors start with them.")),
            ]),
        ),
    ])
}

/// The kernel settings the actor package carries (ANIMUS 9.2: hysteresis and failure cooldowns; 10.2: "limits for
/// node expansions"; 20: "Expose each value as an adjustable parameter").
fn actor_settings() -> Value {
    let defaults = animus::kernel::KernelConfig::new("", 0);
    Value::List(vec![
        done(with(
            field("goal_hysteresis", "Goal hysteresis", "int", &format!("A goal of the same class replaces the current one only when its utility is higher by at least this much. Empty: {}.", defaults.goal_hysteresis)),
            vec![("min", 0.into()), ("blank", true.into())],
        )),
        done(with(
            field("failure_cooldown_ticks", "After a failure, leave the action out for (ticks)", "int", &format!("For every action without its own retry. Empty: {}.", defaults.failure_cooldown_ticks)),
            vec![("min", 0.into()), ("blank", true.into())],
        )),
        done(with(
            field("max_planning_expansions", "Planner budget (node expansions)", "int", &format!("A search that reaches it reports BUDGET_EXHAUSTED. Empty: {}.", defaults.max_planning_expansions)),
            vec![("min", 1.into()), ("blank", true.into())],
        )),
    ])
}

/// The catalogue the studio page renders the world view's and the actors view's forms from (`GET /api/state`: `forms`).
pub fn catalog() -> Value {
    let mut kinds = vec![world_action(), projection(), end_condition(), collection(), procedure(), stabilization_rule(), invariant()];
    // The shared symbol kinds are NEXUS's, not the world's: a kind marked `shared` is listed in the world view, and in
    // a project without the world module in the actors and narrative views, so a project that uses one engine defines
    // the names its package needs where it works (guidance AA-010, AA-016). One section and one form either way.
    kinds.extend(shared_kinds().into_iter().map(|mut k| {
        if let Value::Map(m) = &mut k {
            m.insert("shared".into(), true.into());
        }
        k
    }));
    for k in &mut kinds {
        if let Value::Map(m) = k {
            m.insert("module".into(), s("world"));
        }
    }
    kinds.extend([perception(), learning_rule(), inference_rule(), activity(), routine(), decision_profile()]);
    Value::map([
        ("kinds", Value::List(kinds)),
        ("engine_entity_types", engine_entity_types()),
        ("society", society()),
        ("resource_fields", resource_fields()),
        ("settings", settings()),
        ("actor_fields", actor_fields()),
        ("actor_settings", actor_settings()),
        ("record_collections", Value::List(edict::rules::READABLE_COLLECTIONS.iter().map(|c| s(c)).collect())),
        ("narrative_capabilities", Value::List(CAPABILITIES.iter().map(|c| s(c)).collect())),
        ("trial_expectations", Value::List(crate::narrative::EXPECTATIONS.iter().map(|c| s(c)).collect())),
    ])
}
