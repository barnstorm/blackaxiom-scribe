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
//!
//! Every form edits a copy of the definition and writes back only the field it changed, so a field the form does
//! not show is kept as it was (SC-01.T3).

use edict::schema::{CommandSpec, ParamSpec, CORE_COMMANDS, SOCIETY_COMMANDS};
use edict::INITIAL_COLLECTIONS;
use nexus::{FieldType, Value};

/// The commands whose collections are Addendum 01's general-purpose state (collections, active rules, windows).
/// Their authoring is a later batch; their entries are kept as written.
const GENERAL_COLLECTIONS: [&str; 3] = ["collections", "active_rules", "windows"];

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
    Value::map([
        ("command", s(c.command)),
        ("summary", s(c.summary)),
        ("society", edict::domain::is_command(c.command).into()),
        ("collection", collection.map_or(Value::Null, |x| s(x.collection))),
        ("key", Value::List(collection.map_or(&[][..], |x| x.key).iter().map(|k| s(k)).collect())),
        ("fields", Value::List(c.params.iter().map(param_field).collect())),
    ])
}

/// The forms of the `society` section: every society command and every core command, by EDICT's signatures.
fn society() -> Value {
    let commands: Vec<Value> = SOCIETY_COMMANDS
        .iter()
        .chain(CORE_COMMANDS.iter())
        .filter(|c| !INITIAL_COLLECTIONS.iter().any(|x| x.command == c.command && GENERAL_COLLECTIONS.contains(&x.collection)))
        .map(command_form)
        .collect();
    let groups: Vec<Value> = SOCIETY_GROUPS
        .iter()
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
        label_only("authority_scope", "authority_scopes", "Authority scope", "Authority scopes", "Where a grant of authority applies. A grant of authority and an action's authority name it.", "scope"),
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

/// The catalogue the studio page renders the world view's forms from (`GET /api/state`: `forms`).
pub fn catalog() -> Value {
    let mut kinds = vec![world_action(), projection(), end_condition()];
    kinds.extend(shared_kinds());
    Value::map([
        ("kinds", Value::List(kinds)),
        ("engine_entity_types", engine_entity_types()),
        ("society", society()),
        ("resource_fields", resource_fields()),
        ("settings", settings()),
    ])
}
