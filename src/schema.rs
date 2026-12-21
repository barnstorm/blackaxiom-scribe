//! The project document's own schema (`scribe.project`, format version 1): the sections a document has and the keys
//! each definition reads, with who reads them. It is what `unknown_fields` reports against (SCRIBE 5: "Do not
//! silently discard imported content"; BA-CAR-002 SC-R01.T2: "Unknown or invalid fields produce a source/field
//! diagnostic"): a field nothing reads is said so, at the field, and kept as written.
//!
//! One list, held to the readers. The narrative part is the keys OMEN's own loader reads for each form
//! (`tests/authoring_omen_ext.rs`, `the_narrative_forms_write_every_key_omens_loader_reads`, reads them from OMEN's
//! source and holds this list to them); the world part is what EDICT's parsers and the world forms read; the actors
//! part what ANIMUS's package reads and the actors forms write. An engine that refuses an unknown key itself (EDICT
//! Addendum 01's parsers) reports it as an error of its own before this says anything.
//!
//! A key of the author's own, which no engine reads and which is kept for the author's tools, starts with `x_`:
//! it is an extension field (SCRIBE 5: "Preserve unknown optional extension fields") and is not reported. Any other
//! key nothing reads is a mistake as likely as not: a field renamed by an engine, a misspelt name. It is reported as
//! a warning, never dropped, and not exported: no engine package carries what no engine reads.

use crate::workspace::{list, text};
use nexus::Value;

/// Every key of a definition that every section has: its identity and what the author reads.
const ID: &[&str] = &["id", "label", "note"];

/// The sections of a project document by name, and what reads each: the document's own keys, the world's (EDICT),
/// the narrative's (OMEN), the actors' (ANIMUS) and the runs (the host session).
pub const SECTIONS: &[(&str, &str)] = &[
    ("format", "SCRIBE: the document's format, \"scribe.project\""),
    ("format_version", "SCRIBE: the document's format version"),
    ("project", "the project's manifest: id, version, label, world_id, seed, profile"),
    ("modules", "which views the project uses: world, narrative, actors"),
    ("imports", "the packages whose shared definitions the project uses (SCRIBE 4; NEXUS 15)"),
    ("generated", "the record of what was accepted from which generation proposal (SCRIBE 31)"),
    ("bundle", "which progressions a bundle starts"),
    ("perceive_setup", "world: whether actors see the world's setup when a session opens"),
    ("intent_order", "world: how EDICT orders intents of equal priority"),
    ("witnessed_events", "world: the event types a bystander can witness"),
    ("narrative_capabilities", "narrative: the capabilities the content pack requires of its world"),
    ("perception_presets", "actors: the engine's ready-made perception rule sets"),
    ("fidelity", "actors: who decides how much detail each actor gets"),
    ("actor_settings", "actors: the kernel settings the agent package carries"),
    ("entity_types", "world: EDICT entity types and their attributes"),
    ("relationship_kinds", "world: EDICT relationship kinds"),
    ("resources", "world: EDICT resources"),
    ("event_types", "world: event types, shared by every view"),
    ("host_actions", "shared: the action signatures a host carries out"),
    ("observer_policies", "shared: observer policies (NEXUS)"),
    ("predicates", "shared: predicates"),
    ("attributes", "shared: attributes of entity types"),
    ("units", "shared: units"),
    ("capabilities", "shared: capabilities"),
    ("result_types", "shared: result types"),
    ("time_types", "shared: time types"),
    ("authority_scopes", "shared: authority scopes (NEXUS 14)"),
    ("transitions", "shared: transitions"),
    ("marks", "catalog: the plain marks the project declares (SIGIL)"),
    ("references", "catalog: the reference identities the project registers (SIGIL)"),
    ("associations", "catalog: the symbols attached to references (SIGIL)"),
    ("private_scopes", "catalog: scopes withheld from public views (SIGIL)"),
    ("entities", "world: the instances that exist at the start"),
    ("relationships", "world: the relationships that exist at the start"),
    ("society", "world: the society records and setup commands (EDICT's signatures)"),
    ("offers", "world: places that offer work (EDICT core:offer_work)"),
    ("holds", "world: entities held from the start (EDICT core:place_hold)"),
    ("reports", "world: report templates"),
    ("rules", "world: EDICT rules"),
    ("checks", "world: checks of the committed state"),
    ("scenarios", "world: scenario runs"),
    ("world_actions", "world: the actions an actor's intent may name (EDICT 14.2)"),
    ("projections", "world: derived values"),
    ("conditions", "world: end conditions"),
    ("collections", "world: collection definitions (EDICT Addendum 01)"),
    ("procedures", "world: procedures (EDICT Addendum 01)"),
    ("stabilization", "world: stabilization rules (EDICT Addendum 01)"),
    ("invariants", "world: content invariants (EDICT Addendum 01)"),
    ("graphs", "narrative: OMEN progressions"),
    ("trials", "narrative: trial runs"),
    ("needs", "actors: ANIMUS needs"),
    ("goals", "actors: ANIMUS goals"),
    ("actions", "actors: ANIMUS actions"),
    ("archetypes", "actors: ANIMUS archetypes (profiles)"),
    ("actors", "actors: ANIMUS agents"),
    ("actor_runs", "actors: actors runs"),
    ("perception", "actors: sensor rules (ANIMUS perception rules)"),
    ("inference_rules", "actors: inference rules (ANIMUS 8)"),
    ("learning", "actors: learning rules, which move what an actor estimates (ANIMUS A8)"),
    ("belief_decay", "actors: how beliefs fade"),
    ("collectives", "actors: collectives (ANIMUS A4.4)"),
    ("promotions", "actors: promotion rules (the host session's PromotionRule)"),
    ("activities", "actors: activities (ANIMUS A4.1)"),
    ("routines", "actors: routines (ANIMUS A4.4)"),
    ("decision_profiles", "actors: decision profiles (ANIMUS A6.1, A9)"),
    ("living_runs", "runs: a living run through the host session"),
    ("calibrations", "runs: a calibration of simulated against played outcomes"),
];

/// The keys of each list section's entries, beyond `id`, `label` and `note`.
pub fn section_keys(section: &str) -> &'static [&'static str] {
    match section {
        "entity_types" => &["holds_resources", "attributes"],
        "relationship_kinds" => &["from", "to"],
        "resources" => &["unit", "precision", "allow_debt", "max_per_account", "expiry_ticks", "conserved", "conserved_total"],
        "event_types" => &["fields", "witnessed"],
        "host_actions" => &["parameters", "actor", "result", "authority", "capabilities"],
        "observer_policies" | "units" | "capabilities" | "marks" => &[],
        "predicates" => &["type", "subject", "unit"],
        "attributes" => &["type", "of", "unit"],
        "result_types" => &["fields", "codes"],
        "time_types" => &["ticks", "unit"],
        "authority_scopes" => &["authority", "holder", "operations", "actors"],
        "transitions" => &["of", "from", "to"],
        "references" => &["instance_id", "namespace", "local_id", "scope", "retired"],
        "associations" => &["reference", "scope", "symbol"],
        "entities" => &["type", "attrs", "balances"],
        "relationships" => &["kind", "from", "to"],
        "society" => &["command", "params"],
        "offers" => &["place", "action", "capacity", "open", "tags"],
        "holds" => &["entity", "holder", "refuses", "until", "reason"],
        "reports" => &["title", "body", "event_type", "severity", "sources", "source_field", "when"],
        "rules" => &["trigger", "priority", "condition", "effects", "cooldown", "every", "interval", "max_applications_per_tick", "phase"],
        "checks" => &["expr"],
        "scenarios" => &["until", "steps"],
        "world_actions" => &["command", "inputs", "required_capabilities", "precondition", "parameters", "effects", "goal_contribution", "expected_benefit", "preference", "resource_cost", "expected_risk", "time_cost",
            // The rest of what EDICT reads of an action (spec 14.2, `edict::rules::ACTION_KEYS`).
            "execution_mode", "duration_ticks", "reservations", "costs", "interruption_policy", "interruption_effects", "cancellation_effects", "failure_effects",
            "parameter_types", "targets", "requires_authority", "authority_scope", "outcomes", "on_rival"],
        "projections" => &["expr"],
        "conditions" => &["when", "terminal"],
        "collections" => &["kind", "members", "capacity", "exclusive", "visibility", "others", "mutations", "renew_incarnation", "stream"],
        "procedures" => &["selection", "order", "reset_passes_on_submit", "work_limit", "deadline_ticks", "steps"],
        "stabilization" => &["boundary", "group", "entity_type", "condition", "effects", "max_iterations", "on_limit"],
        "invariants" => &["entity_type", "condition"],
        // What OMEN's loader reads of a progression (`omen::load::parse_graph_def`).
        "graphs" => &["version", "arcs", "default_policy", "allow_partial_binding_search", "completion_condition", "activation_triggers", "roles", "nodes", "edges", "constraints", "obligations", "outcome_groups", "late_result_policy", "arc_policies", "constraint_fallback", "suspension_policy"],
        "trials" => &["graph", "until", "source", "world_scenario", "complete_requests", "participants", "facts", "knows", "relationships", "events", "expect"],
        "needs" => &["rate_per_tick", "threshold"],
        "goals" => &["need", "need_min", "wants", "priority_class", "urgency", "preference", "obligation", "expected_benefit", "estimated_cost", "risk", "min_commitment_ticks", "interruptible", "only_if", "weights", "earliest_tick", "deadline_tick"],
        "actions" => &["requires", "produces", "cost", "duration_ticks", "capabilities", "targets", "interruptible", "retry_after", "reservations", "satisfies", "performs"],
        "archetypes" => &["entity_type", "capabilities", "needs", "goals", "actions", "preferences"],
        "actors" => &["archetype", "entity", "knows", "location", "needs", "preferences", "groups", "profile", "sees"],
        "actor_runs" => &["until", "steps"],
        "perception" => &["event_type", "subject", "predicate", "value", "confidence", "confidence_from", "recipients", "expires_after", "evidence_fields", "repeat"],
        "learning" => &["event_type", "recipients", "subject", "predicate", "value", "given", "otherwise", "rate", "min", "max", "initial", "keep_evidence_ticks", "evidence_fields"],
        "inference_rules" => &["premises", "output", "confidence_factor"],
        "belief_decay" => &["predicate", "archetype", "per_tick", "interval_ticks", "forget_at"],
        "collectives" => &["group", "leader", "score", "targets", "assigns", "speaks_for", "compulsory", "interval", "lease_ticks", "max_active", "per_target", "priority_class"],
        "promotions" => &["event_type", "individual", "archetype", "agent_prefix", "capabilities", "needs", "policies", "beliefs", "cap", "when_full"],
        "activities" => &["version", "subject_archetypes", "required_capabilities", "goals", "progress_units", "conflict_scope", "interruptible"],
        "routines" => &["archetype", "actor", "activity", "interval_ticks", "first_tick", "required_units", "max_overlap", "conflict_scope"],
        "decision_profiles" => &["version", "archetype", "agent", "group", "fidelity", "goal", "plan"],
        "living_runs" => &["until", "graphs", "steps", "host", "expect", "save_load_at"],
        "calibrations" => &["run", "seeds", "seed_count", "recorded", "recorded_records", "checks"],
        _ => &[],
    }
}

/// The keys of the document's own maps: `project`, `fidelity`, `actor_settings`.
pub fn map_keys(section: &str) -> &'static [&'static str] {
    match section {
        "project" => &["id", "version", "label", "world_id", "seed", "profile"],
        "modules" => &["world", "narrative", "actors"],
        "fidelity" => &["default", "hysteresis", "min_residence_ticks", "rules", "profiles"],
        // `actors::ACTOR_SETTINGS`, which a test holds this to.
        "actor_settings" => &["goal_hysteresis", "failure_cooldown_ticks", "max_planning_expansions"],
        "bundle" => &["graphs"],
        _ => &[],
    }
}

/// The parts of a definition kept in lists, and the keys of each entry: (section, key of the list, keys).
const NESTED: &[(&str, &str, &[&str])] = &[
    ("entity_types", "attributes", &["key", "label", "type", "unit", "of"]),
    ("event_types", "fields", &["name", "label", "kind", "type", "unit", "entity_type"]),
    ("result_types", "fields", &["name", "type", "unit", "entity_type"]),
    ("host_actions", "parameters", &["name", "type", "unit", "entity_type"]),
    ("scenarios", "steps", &["id", "tick", "label", "command", "expect", "expect_code", "params"]),
    ("actor_runs", "steps", &["id", "tick", "kind", "to", "fact", "value", "action"]),
    ("goals", "weights", &["need", "preference", "belief", "weight"]),
    ("actions", "targets", &["name", "believed", "equals", "rank_by", "also"]),
    ("trials", "expect", &["id", "label", "op", "node", "outcome", "by_tick", "role", "entity", "proposition", "holds", "obligation", "status"]),
    ("trials", "events", &["tick", "event_type", "payload"]),
    ("trials", "participants", &["id", "type", "available"]),
    ("trials", "knows", &["observer", "fact"]),
    ("trials", "relationships", &["from", "to", "dimension", "value"]),
    ("trials", "facts", &["key", "value"]),
    ("inference_rules", "premises", &["subject", "predicate", "value"]),
    ("promotions", "beliefs", &["subject", "predicate", "value"]),
    ("procedures", "steps", &["id", "operations"]),
    ("fidelity", "rules", &["id", "label", "note", "profile", "min_demand"]),
    ("fidelity", "profiles", &["embodied", "event_based", "individual", "aggregate"]),
];

/// The parts of a progression, by the keys OMEN's loader reads (`omen::load`).
const GRAPH_PARTS: &[(&str, &[&str], &[(&str, &[&str])])] = &[
    ("activation_triggers", &["id", "label", "note", "event_type", "condition", "context_map", "max_instances", "cooldown_ticks", "dedup_key", "priority"], &[]),
    ("roles", &["id", "label", "note", "entity_type", "mode", "entity", "context_key", "from_node", "from_role", "min_cardinality", "max_cardinality", "binding_scope", "distinct_from", "required_fact", "require_available", "replacement_allowed", "hold"], &[("hold", &["refuses", "reason"])]),
    (
        "nodes",
        &["id", "label", "note", "kind", "arc_id", "roles", "eligibility", "policy", "priority", "cost", "exclusion_keys", "visibility_policy", "repeat", "timeout_ticks", "timeout_after_event", "timeout_outcome", "failure_policy", "invalidation", "start_effects", "outcomes", "late_result_policy", "suspension_policy", "alternate_disposition"],
        &[("repeat", &["scope", "max_count", "cooldown_ticks", "count_on_select", "key_roles"]), ("failure_policy", &["kind", "max_attempts", "outcome", "role", "max_substitutions"]), ("invalidation", &["when", "states"]), ("outcomes", &["id", "label", "note", "order", "when", "effects"])],
    ),
    ("edges", &["id", "label", "note", "source", "target", "source_outcome", "kind", "token", "status", "urgency_delta", "instance_scope", "binding_correlation"], &[("binding_correlation", &["kind", "roles", "ordinal"])]),
    ("constraints", &["id", "label", "note", "scope", "target_node", "target_arc", "evaluation_phase", "condition", "severity", "hard", "soft_penalty", "reason_code", "expires_at_tick", "expiry"], &[]),
    ("obligations", &["id", "label", "note", "open_on", "permitted_dispositions", "deadline_ticks", "closure_required", "escalation", "deadline_disposition", "priority", "disposition_states", "resolution_conditions"], &[("escalation", &["id", "after_ticks", "urgency_delta", "target_node", "activate_gate"]), ("resolution_conditions", &["disposition", "status", "when"]), ("deadline_disposition", &["disposition", "status"])]),
    ("outcome_groups", &["id", "label", "note", "min_count", "max_count", "members", "resolution_scope", "deadline_ticks", "evaluation_boundary", "fallback"], &[("members", &["node", "outcome"])]),
];

/// The keys of a part of a progression that OMEN's loader reads (`GRAPH_PARTS`), and of the lists nested in it.
pub fn graph_part_keys(part: &str) -> Option<(&'static [&'static str], Vec<(&'static str, &'static [&'static str])>)> {
    GRAPH_PARTS.iter().find(|(p, _, _)| *p == part).map(|(_, keys, nested)| (*keys, nested.iter().map(|(k, v)| (*k, *v)).collect()))
}

/// Every key a condition or an effect may have, whatever its operator or type (`omen::load::parse_cond`,
/// `parse_effect`): what each one reads of its own is judged by OMEN itself.
pub const CONDITION_KEYS: &[&str] = &["op", "value", "args", "arg", "event_type", "proposition", "key", "role", "role_id", "observer", "fact", "source", "target", "dimension", "gate_id", "audience", "content", "tick", "ticks", "node", "outcome", "obligation", "status", "scope", "payload_equals", "consume"];
pub const EFFECT_KEYS: &[&str] = &["type", "proposition", "perspective", "obligation", "disposition", "action", "actor", "parameters", "gate", "old", "new", "task", "node", "delta", "audience", "content", "status"];

/// Whether a key is the author's own extension field: it starts with `x_`.
pub fn is_extension(key: &str) -> bool {
    key.starts_with("x_")
}

/// The name of what an entry of a section is, for a message.
fn thing(section: &str) -> String {
    match section {
        "society" => "society entry".to_string(),
        "actors" => "actor".to_string(),
        "archetypes" => "archetype".to_string(),
        "entity_types" => "entity type".to_string(),
        "event_types" => "event type".to_string(),
        "relationship_kinds" => "relationship kind".to_string(),
        "living_runs" => "living run".to_string(),
        "world_actions" => "world action".to_string(),
        "host_actions" => "host action".to_string(),
        "observer_policies" => "observer policy".to_string(),
        "result_types" => "result type".to_string(),
        "time_types" => "time type".to_string(),
        "authority_scopes" => "authority scope".to_string(),
        "graphs" => "progression".to_string(),
        other => other.trim_end_matches('s').to_string(),
    }
}

/// Who reads a section, for a message.
fn reader(section: &str) -> &'static str {
    match section {
        "graphs" | "trials" => "OMEN",
        "needs" | "goals" | "actions" | "archetypes" | "actors" | "actor_runs" | "perception" | "learning" | "inference_rules" | "belief_decay" | "collectives" | "promotions" | "activities" | "routines" | "decision_profiles" => "ANIMUS",
        "living_runs" | "calibrations" => "the host session",
        "marks" | "references" | "associations" | "private_scopes" => "the catalog",
        _ => "EDICT",
    }
}

fn unknown(out: &mut Vec<crate::world::Diagnostic>, section: &str, id: &str, path: String, key: &str, message: String, repair: &str) {
    out.push(crate::world::Diagnostic {
        related: if id.is_empty() { vec![] } else { vec![format!("{section}/{id}")] },
        repair: Some(repair.to_string()),
        ..crate::world::Diagnostic::new(
            crate::world::Severity::Warning,
            "editor",
            if id.is_empty() && path == key { "UNKNOWN_SECTION" } else { "UNKNOWN_FIELD" },
            path,
            format!("{key:?} {message}"),
        )
    });
}

fn entry_id(e: &Value) -> String {
    let id = text(e, "id").to_string();
    if id.is_empty() { text(e, "key").to_string() } else { id }
}

/// Checks the entries of one list (a section, or a part of a definition) and the parts nested in them.
fn check_entries(out: &mut Vec<crate::world::Diagnostic>, section: &str, entries: &[Value], keys: &'static [&'static str], base: &str, parts: &[(&str, &'static [&'static str])], label: &str) {
    for (i, e) in entries.iter().enumerate() {
        let Some(m) = e.as_map() else { continue };
        let id = entry_id(e);
        let at = |more: &str| if id.is_empty() { format!("{base}/#{i}{more}") } else { format!("{base}/{id}{more}") };
        let who = reader(section);
        for key in m.keys() {
            if ID.contains(&key.as_str()) || keys.contains(&key.as_str()) || is_extension(key) {
                continue;
            }
            unknown(out, section, &id, at(&format!("/{key}")), key, format!("of this {label} is read by nothing: not the studio's form, not {who}; it is kept as written and not exported."), "give it a name something reads, or make it an extension key (x_…) if it is for a tool of your own");
        }
        for (list_key, list_keys) in parts.iter() {
            if let Some(items) = e.get(*list_key).and_then(Value::as_list) {
                check_entries(out, section, items, list_keys, &at(&format!("/{list_key}")), &[], &format!("{list_key} of this {label}"));
            }
        }
    }
}

/// Every field of the document that nothing reads (`SECTIONS`, `section_keys`, `map_keys`, `NESTED`,
/// `GRAPH_PARTS`): a warning at the field, saying who reads the rest and what to do. An extension key (`x_`) is
/// not reported.
pub fn unknown_fields(doc: &Value) -> Vec<crate::world::Diagnostic> {
    let mut out = Vec::new();
    let Some(top) = doc.as_map() else { return out };
    for key in top.keys() {
        if !SECTIONS.iter().any(|(s, _)| s == key) && !is_extension(key) {
            unknown(&mut out, key, "", key.to_string(), key, "is a section of the document that nothing reads: it is kept as written, and no view, engine or export uses it.".to_string(), "remove it, or make it an extension section (x_…) if it is for a tool of your own");
        }
    }
    for (section, _) in SECTIONS {
        let Some(value) = top.get(*section) else { continue };
        let id_of = |v: &Value| entry_id(v);
        match value {
            Value::List(entries) => {
                check_entries(&mut out, section, entries, section_keys(section), section, &[], &thing(section));
                // The parts of a progression, by OMEN's loader.
                if *section == "graphs" {
                    for g in entries {
                        let gid = id_of(g);
                        for (part, keys, nested) in GRAPH_PARTS {
                            let items = list(g, part);
                            let one = format!("{} of this progression", part.trim_end_matches('s'));
                            check_entries(&mut out, section, items, keys, &format!("graphs/{gid}/{part}"), nested, &one);
                            // The conditions that close an obligation.
                            if *part == "obligations" {
                                for o in items {
                                    for (i, c) in list(o, "resolution_conditions").iter().enumerate() {
                                        if let Some(when) = c.get("when") {
                                            check_condition(&mut out, &format!("graphs/{gid}/obligations/{}/resolution_conditions/{i}", id_of(o)), "when", when);
                                        }
                                    }
                                }
                            }
                            // Conditions and effects inside a beat.
                            if *part == "nodes" {
                                for n in items {
                                    let nid = id_of(n);
                                    let base = format!("graphs/{gid}/nodes/{nid}");
                                    for (where_at, c) in [("eligibility", n.get("eligibility")), ("invalidation/when", n.get("invalidation").and_then(|i| i.get("when")))] {
                                        if let Some(c) = c {
                                            check_condition(&mut out, &base, where_at, c);
                                        }
                                    }
                                    check_effects(&mut out, &base, "start_effects", n);
                                    for o in list(n, "outcomes") {
                                        let oid = id_of(o);
                                        let obase = format!("{base}/outcomes/{oid}");
                                        if let Some(c) = o.get("when") {
                                            check_condition(&mut out, &obase, "when", c);
                                        }
                                        check_effects(&mut out, &obase, "effects", o);
                                    }
                                }
                            }
                        }
                    }
                }
                // The other sections' nested lists.
                for (s, key, keys) in NESTED {
                    if s != section {
                        continue;
                    }
                    for e in entries {
                        let id = id_of(e);
                        if let Some(items) = e.get(*key).and_then(Value::as_list) {
                            check_entries(&mut out, section, items, keys, &format!("{section}/{id}/{key}"), &[], &format!("{key} of this {}", thing(section)));
                        }
                    }
                }
                if *section == "constraints" {
                    for e in entries {
                        if let Some(c) = e.get("condition") {
                            check_condition(&mut out, &format!("{section}/{}", id_of(e)), "condition", c);
                        }
                    }
                }
            }
            Value::Map(_) => {
                let keys = map_keys(section);
                if let Value::Map(m) = value {
                    for key in m.keys() {
                        if keys.contains(&key.as_str()) || is_extension(key) {
                            continue;
                        }
                        unknown(&mut out, section, "", format!("{section}/{key}"), key, format!("of the document's {section} is read by nothing; it is kept as written."), "remove it, or make it an extension key (x_…)");
                    }
                }
            }
            _ => {}
        }
    }
    out
}

fn check_condition(out: &mut Vec<crate::world::Diagnostic>, base: &str, where_at: &str, c: &Value) {
    let mut stack = vec![(format!("{base}/{where_at}"), c.clone())];
    while let Some((path, c)) = stack.pop() {
        let Some(m) = c.as_map() else { continue };
        for key in m.keys() {
            if CONDITION_KEYS.contains(&key.as_str()) || is_extension(key) {
                continue;
            }
            unknown(out, "graphs", "", format!("{path}/{key}"), key, "of this condition is read by nothing: not the studio's condition builder, not OMEN's loader; it is kept as written and not exported.".to_string(), "give it a name a condition operator reads, or make it an extension key (x_…)");
        }
        for k in ["args"] {
            for a in list(&c, k) {
                stack.push((format!("{path}/{k}"), a.clone()));
            }
        }
        if let Some(a) = c.get("arg") {
            stack.push((format!("{path}/arg"), a.clone()));
        }
    }
}

fn check_effects(out: &mut Vec<crate::world::Diagnostic>, base: &str, key: &str, owner: &Value) {
    for (i, f) in list(owner, key).iter().enumerate() {
        let Some(m) = f.as_map() else { continue };
        for k in m.keys() {
            if EFFECT_KEYS.contains(&k.as_str()) || is_extension(k) {
                continue;
            }
            unknown(out, "graphs", "", format!("{base}/{key}/{i}/{k}"), k, "of this effect is read by nothing: not the studio's effect editor, not OMEN's loader; it is kept as written and not exported.".to_string(), "give it a name an effect type reads, or make it an extension key (x_…)");
        }
    }
}
