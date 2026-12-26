//! The shared vocabulary of a SCRIBE project (NEXUS specification 15; authoring guidance section 6).
//!
//! One builder turns the project document into a `nexus::Vocabulary` covering all twelve authoring kinds
//! (plus `observer_policy` and `transition`) and writes a v3 symbol file for marks, v2 otherwise,
//! with or without the world module. Each enabled engine checks its compiled package's references against
//! the composed vocabulary (NEXUS + enabled engine built-ins + project symbols).
//!
//! The file also carries, as data, what a host needs to route an actor's action to the world without a frozen
//! action template or a separate bindings file (D4-2, D6): each actor action's definition says which world command
//! carries it out and with which parameters (`performs: {command, params}`, the authored mapping verbatim, with a
//! legend of the placeholders it uses), and the file's `bindings` is the identity map (agent id -> world entity id).

use crate::workspace::{list, text, uses};
use crate::world::{Diagnostic, Severity};
use nexus::{FieldType, Reference, Symbol, SymbolKind, Value, Vocabulary};
use std::collections::{BTreeMap, BTreeSet};

pub const KINDS: [(&str, &str); 5] = [
    ("entity_types", "entity_type"),
    ("resources", "resource"),
    ("event_types", "event_type"),
    ("relationship_kinds", "relationship_kind"),
    ("marks", "mark"),
];

/// Normalizes a project field type word to NEXUS's fixed `FieldType` list.
fn normalize_type(raw: &str) -> &str {
    match raw {
        "bool" | "boolean" => FieldType::Bool.as_str(),
        "int" | "integer" | "quantity" => FieldType::Int.as_str(),
        "fixed" | "number" => FieldType::Fixed.as_str(),
        "string" | "text" | "new_id" => FieldType::String.as_str(),
        "entity" | "individual" | "account" | "relationship" | "record" => FieldType::Entity.as_str(),
        "symbol" | "entity_type" | "resource" | "relationship_kind" | "dimension" | "event_type" | "predicate" | "action" | "authority_scope" => {
            FieldType::Symbol.as_str()
        }
        "list" | "string_list" | "capability_list" | "action_list" | "reservation_list" => FieldType::List.as_str(),
        "map" | "attribute_map" => FieldType::Map.as_str(),
        "any" | "value" | "expression" => FieldType::Any.as_str(),
        other => other,
    }
}

/// The type each predicate of the document is declared with, by the predicate's id: the type word as the author wrote
/// it, and NEXUS's field type for it. A predicate declared with no type, or with a word NEXUS has no type for, is not
/// in it: nothing is known of what it holds. `doc` is the composed document, so an imported predicate is in it too.
pub(crate) fn predicate_types(doc: &Value) -> BTreeMap<&str, (&str, FieldType)> {
    let mut types = BTreeMap::new();
    for p in list(doc, "predicates") {
        let written = text(p, "type");
        if let Some(ty) = FieldType::parse(normalize_type(written)) {
            types.entry(text(p, "id")).or_insert((written, ty));
        }
    }
    types
}

fn without(v: &Value, skip: &[&str]) -> Value {
    match v {
        Value::Map(m) => Value::Map(m.iter().filter(|(k, _)| !skip.contains(&k.as_str())).map(|(k, x)| (k.clone(), x.clone())).collect()),
        _ => Value::Map(BTreeMap::new().into()),
    }
}

fn normalize_field_list(items: &[Value]) -> Value {
    Value::List(
        items
            .iter()
            .filter_map(|item| {
                let Value::Map(m) = item else { return None };
                let mut out = BTreeMap::new();
                for (k, v) in m {
                    if k == "kind" || k == "type" {
                        if let Some(s) = v.as_str() {
                            out.insert("type".into(), normalize_type(s).into());
                        } else {
                            out.insert("type".into(), v.clone());
                        }
                    } else {
                        out.insert(k.into(), v.clone());
                    }
                }
                Some(Value::Map(out.into()))
            })
            .collect(),
    )
}

pub(crate) fn project_owner_version(doc: &Value) -> (String, String) {
    let proj = doc.get("project").unwrap_or(&Value::Null);
    let owner = text(proj, "id");
    let version = text(proj, "version");
    (
        if owner.is_empty() { "project:local".to_string() } else { owner.to_string() },
        if version.is_empty() { "0.1.0".to_string() } else { version.to_string() },
    )
}

/// Builds the project's `nexus::Vocabulary` from every symbol-owning section of `doc`, covering all twelve
/// authoring kinds plus `observer_policy` and `transition`: the definitions the project owns and, each under its own
/// owner, version and hash, the definitions it imports (`crate::imports`; `doc` is then the composed document).
pub fn project_vocabulary(doc: &Value) -> (Vocabulary, Vec<Diagnostic>) {
    let (vocab, diags, _) = project_vocabulary_detailed(doc);
    (vocab, diags)
}

/// As [`project_vocabulary`], with a finding for each local definition NEXUS's vocabulary refused because an
/// imported package defines that name differently: both owners, versions and hashes (the diagnostic at the
/// definition says the same in words). The imported definition stays.
pub(crate) fn project_vocabulary_detailed(doc: &Value) -> (Vocabulary, Vec<Diagnostic>, Vec<Value>) {
    let (owner, version) = project_owner_version(doc);
    let mut vocab = Vocabulary::new();
    // The imported symbol files first, as they were merged when the imports were resolved (a file that did not
    // load then is not among them). A section entry placed from one of them is that symbol already.
    for file in crate::imports::resolved_files(doc) {
        let _ = vocab.add_file(file);
    }
    let imported = crate::imports::resolved_entries(doc);
    // An action name two of the action sections use: an error at both places, and the later definition stays out
    // of the file, said (`action_clashes`).
    let (mut diags, clashing) = action_clashes(doc);
    let mut conflicts = Vec::new();

    // An entity type's attributes are symbols of their own, each naming its type, so the type's own symbol is the
    // same whatever attributes a definition lists, and NEXUS's vocabulary cannot tell a second definition with
    // another attribute list from the first. A local definition of an entity type an import defines is held to the
    // attributes the imports declare for it: other attributes are a second definition under the name (AA-022; NEXUS
    // 15), reported at the place that defines it again with both sides named. An attribute of the same name and
    // another type is refused by the vocabulary, at the attribute, as before.
    let imported_attributes: BTreeMap<String, BTreeSet<String>> = vocab
        .of_kind(SymbolKind::EntityType)
        .filter(|t| t.owner != owner)
        .map(|t| (t.id.clone(), vocab.of_kind(SymbolKind::Attribute).filter(|a| crate::imports::is_attribute_of(a, &t.id)).map(|a| a.id.clone()).collect()))
        .collect();
    for et in list(doc, "entity_types") {
        let id = text(et, "id");
        let path = format!("entity_types/{id}");
        let (Some(known_attributes), false) = (imported_attributes.get(id), imported.contains(&path)) else { continue };
        let offered: BTreeSet<String> = list(et, "attributes").iter().map(attribute_key).filter(|k| !k.is_empty()).map(str::to_string).collect();
        if let (true, Some(known)) = (offered != *known_attributes, vocab.get(SymbolKind::EntityType, id)) {
            let (finding, message) = crate::imports::attribute_list_conflict(known, known_attributes, &owner, &version, &offered, &path);
            conflicts.push(finding);
            diags.push(Diagnostic { related: vec![path.clone()], ..Diagnostic::new(Severity::Error, "vocabulary", "CONFLICTING_DEFINITION", path, message) });
        }
    }

    let mut defined_attrs = BTreeSet::new();
    let mut add = |kind: SymbolKind, id: &str, label: &str, def: Value, path: String| {
        if id.is_empty() || imported.contains(&path) {
            return;
        }
        match Symbol::new(kind, id, &owner, &version, def) {
            Ok(sym) => {
                // A definition an import gives, written out again here exactly, is that symbol, and it stays its
                // owner's (AA-021: use does not transfer ownership). Offered to the vocabulary as the project's own
                // it would take the place of a pinned copy, which is what a package holds of its imports' imports.
                if vocab.get(kind, id).is_some_and(|known| known.owner != owner && known.hash == sym.hash) {
                    return;
                }
                let sym = if label.is_empty() { sym } else { sym.with_label(label) };
                if let Err(e) = vocab.define(sym) {
                    // Another package owns the name with another definition: both are named, and nothing is replaced.
                    let foreign = e.details.get("known_owner").and_then(Value::as_str).is_some_and(|o| o != owner);
                    let message = if foreign {
                        let (finding, message) = crate::imports::definition_conflict(&e, &path);
                        conflicts.push(finding);
                        message
                    } else {
                        e.message
                    };
                    diags.push(Diagnostic { related: vec![path.clone()], ..Diagnostic::new(Severity::Error, "vocabulary", if foreign { "CONFLICTING_DEFINITION" } else { "INVALID_SYMBOL" }, path, message) });
                }
            }
            Err(e) => {
                diags.push(Diagnostic { related: vec![path.clone()], ..Diagnostic::new(Severity::Error, "vocabulary", "INVALID_SYMBOL", path, e.message) });
            }
        }
    };

    // 1. entity_types (+ attributes declared on entity types)
    let mut attr_owners: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let mut attr_meta: BTreeMap<String, (String, Option<String>, Option<String>)> = BTreeMap::new();
    for et in list(doc, "entity_types") {
        let id = text(et, "id");
        let def = without(et, &["id", "label", "note", "attributes"]);
        add(SymbolKind::EntityType, id, text(et, "label"), def, format!("entity_types/{id}"));
        // An imported entity type's attributes are imported symbols already.
        if imported.contains(&format!("entity_types/{id}")) {
            continue;
        }
        for a in list(et, "attributes") {
            let (key, label, ty, unit) = match a {
                Value::Str(k) => (k.as_str(), "", None, None),
                Value::Map(_) => {
                    let k = attribute_key(a);
                    let ty = a.get("type").or_else(|| a.get("kind")).and_then(Value::as_str).map(|s| normalize_type(s).to_string());
                    let unit = a.get("unit").and_then(Value::as_str).filter(|s| !s.is_empty()).map(str::to_string);
                    (k, text(a, "label"), ty, unit)
                }
                _ => continue,
            };
            if key.is_empty() {
                continue;
            }
            // What a second definition of an imported entity type adds to its attributes is not defined: the known
            // definition stays.
            if imported_attributes.get(id).is_some_and(|known| !known.contains(key)) {
                continue;
            }
            attr_owners.entry(key.to_string()).or_default().insert(id.to_string());
            attr_meta.entry(key.to_string()).or_insert_with(|| (label.to_string(), ty, unit));
        }
    }
    for (key, owners) in attr_owners {
        let (label, ty, unit) = attr_meta.remove(&key).unwrap_or_default();
        let mut m = BTreeMap::new();
        if owners.len() == 1 {
            m.insert("of".into(), owners.into_iter().next().unwrap().into());
        } else if owners.len() > 1 {
            m.insert("of".into(), Value::List(owners.into_iter().map(Value::from).collect()));
        }
        if let Some(t) = ty {
            m.insert("type".into(), t.into());
        }
        if let Some(u) = unit {
            m.insert("unit".into(), u.into());
        }
        defined_attrs.insert(key.clone());
        add(SymbolKind::Attribute, &key, &label, Value::Map(m.into()), format!("attributes/{key}"));
    }

    // 2. standalone attributes (optional)
    for a in list(doc, "attributes") {
        let id = if !text(a, "id").is_empty() { text(a, "id") } else { text(a, "key") };
        if id.is_empty() || defined_attrs.contains(id) {
            continue;
        }
        let mut def = without(a, &["id", "key", "label", "note"]);
        if let Value::Map(m) = &mut def {
            if let Some(ty) = m.get("type").and_then(Value::as_str).map(|s| normalize_type(s).to_string()) {
                m.insert("type".into(), ty.into());
            }
        }
        add(SymbolKind::Attribute, id, text(a, "label"), def, format!("attributes/{id}"));
    }

    // 3. units (optional)
    for u in list(doc, "units") {
        let id = match u {
            Value::Str(s) => s.as_str(),
            _ => text(u, "id"),
        };
        let label = if u.as_map().is_some() { text(u, "label") } else { "" };
        let def = if u.as_map().is_some() { without(u, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        add(SymbolKind::Unit, id, label, def, format!("units/{id}"));
    }

    // 4. resources
    for r in list(doc, "resources") {
        let id = text(r, "id");
        let mut def = without(r, &["id", "label", "note"]);
        if let Value::Map(m) = &mut def {
            if m.get("unit").and_then(Value::as_str).map_or(false, str::is_empty) {
                m.remove("unit");
            }
        }
        add(SymbolKind::Resource, id, text(r, "label"), def, format!("resources/{id}"));
    }

    // 5. relationship_kinds -> Relationship
    for rk in list(doc, "relationship_kinds") {
        let id = text(rk, "id");
        let mut def = without(rk, &["id", "label", "note"]);
        if let Value::Map(m) = &mut def {
            for k in ["from", "to"] {
                if m.get(k).and_then(Value::as_str).map_or(false, str::is_empty) {
                    m.remove(k);
                }
            }
        }
        add(SymbolKind::Relationship, id, text(rk, "label"), def, format!("relationship_kinds/{id}"));
    }

    // 6. predicates (optional)
    for p in list(doc, "predicates") {
        let id = match p {
            Value::Str(s) => s.as_str(),
            _ => text(p, "id"),
        };
        let label = if p.as_map().is_some() { text(p, "label") } else { "" };
        let mut def = if p.as_map().is_some() { without(p, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        if let Value::Map(m) = &mut def {
            if let Some(ty) = m.get("type").and_then(Value::as_str).map(|s| normalize_type(s).to_string()) {
                m.insert("type".into(), ty.into());
            }
            for k in ["subject", "unit"] {
                if m.get(k).and_then(Value::as_str).map_or(false, str::is_empty) {
                    m.remove(k);
                }
            }
        }
        add(SymbolKind::Predicate, id, label, def, format!("predicates/{id}"));
    }

    // 7. actions (world_actions, actor actions and host_actions). One name has one definition: a name two of them
    // use is an error at both places (`action_clashes`), and the later definition is left out of the file, said.
    for wa in list(doc, "world_actions") {
        let id = text(wa, "id");
        if clashing.contains(&("world_actions", id.to_string())) {
            continue;
        }
        let mut m = BTreeMap::new();
        if let Some(cmd) = wa.get("command").and_then(Value::as_str) {
            m.insert("command".into(), cmd.into());
        }
        let inputs = list(wa, "inputs");
        if !inputs.is_empty() {
            let params: Vec<Value> = inputs
                .iter()
                .filter_map(|i| match i {
                    Value::Str(name) => Some(Value::map([("name", name.as_str().into()), ("type", FieldType::Any.as_str().into())])),
                    Value::Map(_) => {
                        let name = text(i, "name");
                        let ty = i.get("type").or_else(|| i.get("kind")).and_then(Value::as_str).map(normalize_type).unwrap_or("any");
                        Some(Value::map([("name", name.into()), ("type", ty.into())]))
                    }
                    _ => None,
                })
                .collect();
            m.insert("parameters".into(), Value::List(params));
        }
        add(SymbolKind::Action, id, text(wa, "label"), Value::Map(m.into()), format!("world_actions/{id}"));
    }
    for a in list(doc, "actions") {
        let id = text(a, "id");
        if id.is_empty() || clashing.contains(&("actions", id.to_string())) {
            continue;
        }
        let mut m = BTreeMap::new();
        if let Some(performs) = performs_definition(a.get("performs")) {
            if let Some(legend) = placeholder_legend(performs.get("params").unwrap_or(&Value::Null)) {
                m.insert("placeholders".into(), legend);
            }
            m.insert("performs".into(), performs);
        }
        let caps = list(a, "capabilities");
        if !caps.is_empty() {
            m.insert("capabilities".into(), Value::List(caps.to_vec()));
        }
        add(SymbolKind::Action, id, text(a, "label"), Value::Map(m.into()), format!("actions/{id}"));
    }
    for ha in list(doc, "host_actions") {
        let id = match ha {
            Value::Str(s) => s.as_str(),
            _ => text(ha, "id"),
        };
        if id.is_empty() || clashing.contains(&("host_actions", id.to_string())) {
            continue;
        }
        let label = if ha.as_map().is_some() { text(ha, "label") } else { "" };
        let mut def = if ha.as_map().is_some() { without(ha, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        if let Value::Map(m) = &mut def {
            if let Some(Value::List(params)) = m.get("parameters").cloned() {
                m.insert("parameters".into(), normalize_field_list(&params));
            }
        }
        add(SymbolKind::Action, id, label, def, format!("host_actions/{id}"));
    }

    // 8. result_types (optional)
    for rt in list(doc, "result_types") {
        let id = text(rt, "id");
        let mut def = without(rt, &["id", "label", "note"]);
        if let Value::Map(m) = &mut def {
            if let Some(Value::List(fields)) = m.get("fields").cloned() {
                m.insert("fields".into(), normalize_field_list(&fields));
            }
        }
        add(SymbolKind::ResultType, id, text(rt, "label"), def, format!("result_types/{id}"));
    }

    // 9. event_types -> Event
    for ev in list(doc, "event_types") {
        let id = text(ev, "id");
        let mut def = without(ev, &["id", "label", "note"]);
        if let Value::Map(m) = &mut def {
            if let Some(Value::List(fields)) = m.get("fields").cloned() {
                m.insert("fields".into(), normalize_field_list(&fields));
            }
        }
        add(SymbolKind::Event, id, text(ev, "label"), def, format!("event_types/{id}"));
    }

    // 10. capabilities (optional)
    for c in list(doc, "capabilities") {
        let id = match c {
            Value::Str(s) => s.as_str(),
            _ => text(c, "id"),
        };
        let label = if c.as_map().is_some() { text(c, "label") } else { "" };
        let def = if c.as_map().is_some() { without(c, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        add(SymbolKind::Capability, id, label, def, format!("capabilities/{id}"));
    }

    // 11. authority_scopes (optional)
    for s in list(doc, "authority_scopes") {
        let id = match s {
            Value::Str(x) => x.as_str(),
            _ => text(s, "id"),
        };
        let label = if s.as_map().is_some() { text(s, "label") } else { "" };
        let def = if s.as_map().is_some() { without(s, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        add(SymbolKind::AuthorityScope, id, label, def, format!("authority_scopes/{id}"));
    }

    // 12. time_types (optional)
    for t in list(doc, "time_types") {
        let id = text(t, "id");
        let def = without(t, &["id", "label", "note"]);
        add(SymbolKind::TimeType, id, text(t, "label"), def, format!("time_types/{id}"));
    }

    // 13. observer_policies (optional)
    for op in list(doc, "observer_policies") {
        let id = match op {
            Value::Str(x) => x.as_str(),
            _ => text(op, "id"),
        };
        let label = if op.as_map().is_some() { text(op, "label") } else { "" };
        let def = if op.as_map().is_some() { without(op, &["id", "label", "note"]) } else { Value::Map(BTreeMap::new().into()) };
        add(SymbolKind::ObserverPolicy, id, label, def, format!("observer_policies/{id}"));
    }

    // 14. transitions (optional)
    for tr in list(doc, "transitions") {
        let id = text(tr, "id");
        let def = without(tr, &["id", "label", "note"]);
        add(SymbolKind::Transition, id, text(tr, "label"), def, format!("transitions/{id}"));
    }

    // 15. marks: plain declarations, a qualified name and an empty definition (SIGIL SG01). A mark is public
    // vocabulary: any view may use it, and the catalog's associations are its uses. An imported mark is already
    // in the vocabulary from its file, and a local redeclaration of one is reported by the catalog at the mark.
    for m in list(doc, "marks") {
        let id = match m {
            Value::Str(s) => s.as_str(),
            _ => text(m, "id"),
        };
        let label = if m.as_map().is_some() { text(m, "label") } else { "" };
        add(SymbolKind::Mark, id, label, Value::Map(BTreeMap::new().into()), format!("marks/{id}"));
    }

    (vocab, diags, conflicts)
}

/// The name of an attribute as an entity type lists it: the entry itself, or its `key` (its `id` or `name` when it
/// has no `key`). Empty when the entry is neither.
fn attribute_key(a: &Value) -> &str {
    match a {
        Value::Str(k) => k.as_str(),
        Value::Map(_) if !text(a, "key").is_empty() => text(a, "key"),
        Value::Map(_) if !text(a, "id").is_empty() => text(a, "id"),
        Value::Map(_) => text(a, "name"),
        _ => "",
    }
}

/// The three sections that each define action symbols, and what a definition in each is called.
const ACTION_SECTIONS: [(&str, &str); 3] = [("world_actions", "a world action"), ("actions", "an actor action"), ("host_actions", "a host action")];

/// An action name used by more than one of the action sections is two definitions under one name, and one name has
/// one definition (NEXUS 15). An actor action is the shared action symbol and its `performs` names the world action
/// that carries it out (D6), so the two are written under two names (`examples/alife`: `action:trade` performs
/// `example:trade`). Each later use is an error at its own place and at the first one's; the first definition keeps
/// its symbol and the later ones are left out of the file, said. A second definition inside one section is that
/// section's own to report. Returns the diagnostics and the places left out.
fn action_clashes(doc: &Value) -> (Vec<Diagnostic>, BTreeSet<(&'static str, String)>) {
    let mut first: BTreeMap<&str, (&'static str, String)> = BTreeMap::new();
    let (mut diags, mut later) = (Vec::new(), BTreeSet::new());
    for (section, noun) in ACTION_SECTIONS {
        for a in list(doc, section) {
            let id = text(a, "id");
            if id.is_empty() {
                continue;
            }
            let path = format!("{section}/{id}");
            match first.get(id) {
                None => {
                    first.insert(id, (section, path));
                }
                // A second definition inside one section is that section's own to report (its engine refuses it).
                Some((first_section, _)) if *first_section == section => {}
                Some((first_section, first_path)) => {
                    let first_noun = ACTION_SECTIONS.iter().find(|x| x.0 == *first_section).map_or(*first_section, |x| x.1);
                    let said = format!(
                        "{id} is defined more than once: {first_noun} in {first_path} and {noun} in {path}; one name has one definition, \
                         and an actor action names the world action that carries it out in its performs, each under its own id"
                    );
                    for at in [first_path.as_str(), path.as_str()] {
                        diags.push(Diagnostic { related: vec![first_path.clone(), path.clone()], ..Diagnostic::new(Severity::Error, "vocabulary", "DUPLICATE_ID", at, said.clone()) });
                    }
                    later.insert((section, id.to_string()));
                }
            }
        }
    }
    (diags, later)
}

/// An actor action's `performs` as its symbol's definition carries it: `{command, params}`, the authored mapping to
/// the world command verbatim. The mapping is data, not a formula: a host that carries the action out reads it and
/// fills its placeholders (see [placeholder_legend]). `None` when the action performs no command.
pub(crate) fn performs_definition(performs: Option<&Value>) -> Option<Value> {
    let p = performs.filter(|p| p.get("command").and_then(Value::as_str).is_some_and(|c| !c.is_empty()))?;
    let params = match p.get("params") {
        Some(Value::Map(m)) => Value::Map(m.clone()),
        _ => Value::Map(BTreeMap::new().into()),
    };
    Some(Value::Map(BTreeMap::from([("command".into(), text(p, "command").into()), ("params".into(), params)]).into()))
}

/// The legend of every placeholder a `performs.params` mapping uses, as text for the definition: `{name}` is the
/// intent's parameter `name` (an action target the actor chose from what it believes); `$actor` or `{actor}` is the
/// world entity of the acting actor (the identity map `bindings` in the symbol file); `$account` is that entity's
/// account. Other text is a literal. `None` when the mapping uses none.
pub(crate) fn placeholder_legend(params: &Value) -> Option<Value> {
    let mut tokens = BTreeSet::new();
    collect_placeholders(params, &mut tokens);
    if tokens.is_empty() {
        return None;
    }
    Some(Value::Map(tokens.iter().map(|t| (t.into(), placeholder_meaning(t).into())).collect()))
}

fn collect_placeholders(v: &Value, out: &mut BTreeSet<String>) {
    match v {
        Value::Str(s) => {
            // A whole value `$actor` or `$account` (or a `$word` this file does not know: it stays a literal).
            if let Some(word) = s.strip_prefix('$') {
                if !word.is_empty() && !word.contains(['{', '}', ' ']) {
                    out.insert(s.to_string());
                }
            }
            // `{name}` anywhere in the text.
            let mut rest = s.as_str();
            while let Some(i) = rest.find('{') {
                let Some(j) = rest[i..].find('}').map(|j| i + j) else { break };
                let name = &rest[i + 1..j];
                if !name.is_empty() && !name.contains(['{', '}', ' ']) {
                    out.insert(format!("{{{name}}}"));
                }
                rest = &rest[j + 1..];
            }
        }
        Value::Map(m) => m.values().for_each(|x| collect_placeholders(x, out)),
        Value::List(l) => l.iter().for_each(|x| collect_placeholders(x, out)),
        _ => {}
    }
}

fn placeholder_meaning(token: &str) -> String {
    match token {
        "$actor" | "{actor}" => "the world entity of the acting actor: the identity map `bindings` in this file, read with the intent's actor id".to_string(),
        "$account" => "the account of the acting actor's world entity: `account:` followed by that entity id".to_string(),
        t if t.starts_with('$') => format!("a literal: {t} is not a placeholder this file knows"),
        t => format!("the intent's parameter `{}`: the action target the actor chose from what it believes", &t[1..t.len() - 1]),
    }
}

/// The project's symbol file in NEXUS's `blackaxiom.symbols` format (v2), with the project's identity map beside
/// the symbols: `bindings`, agent id -> world entity id (`crate::actors::identity_map`). NEXUS's reader takes no
/// notice of it and loads the file whole as before; a host reads it as data. The file holds what the project owns
/// and, pinned under its owner, version and hash, what it imports (`doc` is then the composed document), so whoever
/// loads the export needs no other symbol file.
pub fn symbol_file(doc: &Value) -> Value {
    let (owner, version) = project_owner_version(doc);
    let (vocab, _) = project_vocabulary(doc);
    let mut file = vocab.to_file(&owner, &version);
    if let Value::Map(m) = &mut file {
        m.insert("bindings".into(), crate::actors::identity_map(doc));
    }
    file
}

/// Composes NEXUS's built-in vocabulary, each enabled engine's built-in vocabulary, and the project's
/// own symbols, for reference checking.
pub fn full_vocabulary(doc: &Value) -> (Vocabulary, Vec<Diagnostic>) {
    let mut vocab = nexus::builtin_vocabulary();
    if uses(doc, "world") {
        for s in edict::builtin_vocabulary().symbols() {
            let _ = vocab.define(s.clone());
        }
    }
    if uses(doc, "actors") {
        for s in animus::builtin_vocabulary().symbols() {
            let _ = vocab.define(s.clone());
        }
    }
    if uses(doc, "narrative") {
        for s in omen::builtin_vocabulary().symbols() {
            let _ = vocab.define(s.clone());
        }
    }
    let (project, mut diags) = project_vocabulary(doc);
    for s in project.symbols() {
        if let Err(e) = vocab.define(s.clone()) {
            diags.push(Diagnostic {
                related: vec![format!("{}/{}", s.kind.as_str(), s.id)],
                ..Diagnostic::new(Severity::Error, "vocabulary", e.code.as_str(), definition_path(doc, &format!("{}/{}", s.kind.as_str(), s.id)), e.message)
            });
        }
    }
    (vocab, diags)
}

/// The sections of the project document that define symbols of each kind, in the order they are searched.
fn sections_of(kind: &str) -> &'static [&'static str] {
    match kind {
        "entity_type" => &["entity_types"],
        "attribute" => &["attributes"],
        "resource" => &["resources"],
        "unit" => &["units"],
        "relationship" => &["relationship_kinds"],
        "predicate" => &["predicates"],
        "action" => &["world_actions", "actions", "host_actions"],
        "result_type" => &["result_types"],
        "event" => &["event_types"],
        "capability" => &["capabilities"],
        "authority_scope" => &["authority_scopes"],
        "time_type" => &["time_types"],
        "observer_policy" => &["observer_policies"],
        "transition" => &["transitions"],
        "mark" => &["marks"],
        _ => &[],
    }
}

/// The document path of a symbol definition that NEXUS names `<kind>/<id>` (a name a definition uses, or a
/// definition refused): `<section>/<id>` in the section that defines it, so the studio shows it in that
/// definition's form. An attribute declared on an entity type is that type's. A name no section defines is
/// returned as it came.
pub(crate) fn definition_path(doc: &Value, at: &str) -> String {
    let Some((kind, id)) = at.split_once('/') else { return at.to_string() };
    let has = |section: &str| list(doc, section).iter().any(|x| x.as_str() == Some(id) || text(x, "id") == id || (section == "attributes" && text(x, "key") == id));
    if let Some(section) = sections_of(kind).iter().find(|s| has(s)) {
        return format!("{section}/{id}");
    }
    if kind == "attribute" {
        let declares = |t: &&Value| list(t, "attributes").iter().any(|a| a.as_str() == Some(id) || text(a, "key") == id);
        if let Some(t) = list(doc, "entity_types").iter().find(declares) {
            return format!("entity_types/{}", text(t, "id"));
        }
    }
    at.to_string()
}

/// Extracts `unresolved` references from an engine's `check_vocabulary` error.
pub fn unresolved_from_error(err: &nexus::NexusError) -> Vec<Reference> {
    err.details
        .get("unresolved")
        .and_then(Value::as_list)
        .unwrap_or(&[])
        .iter()
        .filter_map(|v| {
            let kind = v.get("kind").and_then(Value::as_str).and_then(SymbolKind::parse)?;
            let id = v.get("id").and_then(Value::as_str)?;
            let at = v.get("at").and_then(Value::as_str)?;
            Some(Reference::new(kind, id, at))
        })
        .collect()
}

// ------------------------------------------------------------------------------------------- Studio index

/// One reference to a symbol: what kind of thing is referred to, its identifier, and the definition using it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Use {
    pub kind: &'static str,
    pub id: String,
    pub path: String,
    /// `world`, `narrative` or `actors`.
    pub view: &'static str,
}

fn push(out: &mut Vec<Use>, kind: &'static str, id: &str, path: &str, view: &'static str) {
    if !id.is_empty() && !out.iter().any(|u| u.kind == kind && u.id == id && u.path == path) {
        out.push(Use { kind, id: id.into(), path: path.into(), view });
    }
}

/// Collects `"resource": "<id>"` and `"event_type": "<id>"` references anywhere inside a definition.
fn walk(v: &Value, path: &str, view: &'static str, out: &mut Vec<Use>) {
    match v {
        Value::Map(m) => {
            for (k, x) in m {
                match (k.as_str(), x.as_str()) {
                    ("resource", Some(id)) => push(out, "resource", id, path, view),
                    ("event_type", Some(id)) => push(out, "event_type", id, path, view),
                    _ => walk(x, path, view, out),
                }
            }
        }
        Value::List(l) => l.iter().for_each(|x| walk(x, path, view, out)),
        _ => {}
    }
}

pub fn world_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for k in list(doc, "relationship_kinds") {
        let path = format!("relationship_kinds/{}", text(k, "id"));
        push(&mut out, "entity_type", text(k, "from"), &path, "world");
        push(&mut out, "entity_type", text(k, "to"), &path, "world");
    }
    for e in list(doc, "entities") {
        let path = format!("entities/{}", text(e, "id"));
        push(&mut out, "entity_type", text(e, "type"), &path, "world");
        for res in e.get("balances").and_then(Value::as_map).into_iter().flatten().map(|(k, _)| k) {
            push(&mut out, "resource", res, &path, "world");
        }
    }
    for r in list(doc, "relationships") {
        push(&mut out, "relationship_kind", text(r, "kind"), &format!("relationships/{}", text(r, "id")), "world");
    }
    for r in list(doc, "rules") {
        let path = format!("rules/{}", text(r, "id"));
        if let Some(t) = r.get("trigger").and_then(Value::as_str) {
            push(&mut out, "event_type", t, &path, "world");
        }
        walk(r, &path, "world", &mut out);
    }
    for c in list(doc, "checks") {
        walk(c, &format!("checks/{}", text(c, "id")), "world", &mut out);
    }
    for s in list(doc, "scenarios") {
        for step in list(s, "steps") {
            walk(step, &format!("scenarios/{}/steps/{}", text(s, "id"), text(step, "id")), "world", &mut out);
        }
    }
    // Addendum 01's general-purpose state: the types a collection holds, the type a stabilization rule or an
    // invariant is evaluated for, and what their expressions and a procedure's costs name.
    for c in list(doc, "collections") {
        for m in list(c, "members").iter().filter_map(Value::as_str) {
            push(&mut out, "entity_type", m, &format!("collections/{}", text(c, "id")), "world");
        }
    }
    for section in ["stabilization", "invariants", "procedures"] {
        for x in list(doc, section) {
            let path = format!("{section}/{}", text(x, "id"));
            if let Some(t) = x.get("entity_type").and_then(Value::as_str) {
                push(&mut out, "entity_type", t, &path, "world");
            }
            walk(x, &path, "world", &mut out);
        }
    }
    out
}

pub fn narrative_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for g in list(doc, "graphs") {
        let gid = text(g, "id");
        for r in list(g, "roles") {
            let path = format!("graphs/{gid}/roles/{}", text(r, "id"));
            push(&mut out, "entity_type", text(r, "entity_type"), &path, "narrative");
            if text(r, "mode") == "fixed" {
                push(&mut out, "entity", text(r, "entity"), &path, "narrative");
            }
        }
        for n in list(g, "nodes") {
            let path = format!("graphs/{gid}/nodes/{}", text(n, "id"));
            if let Some(t) = n.get("timeout_after_event").and_then(Value::as_str) {
                push(&mut out, "event_type", t, &path, "narrative");
            }
            walk(n, &path, "narrative", &mut out);
        }
        for t in list(g, "activation_triggers") {
            walk(t, &format!("graphs/{gid}/activation_triggers/{}", text(t, "id")), "narrative", &mut out);
        }
        for c in list(g, "constraints") {
            walk(c, &format!("graphs/{gid}/constraints/{}", text(c, "id")), "narrative", &mut out);
        }
        for o in list(g, "obligations") {
            walk(o, &format!("graphs/{gid}/obligations/{}", text(o, "id")), "narrative", &mut out);
        }
        if let Some(c) = g.get("completion_condition") {
            walk(c, &format!("graphs/{gid}"), "narrative", &mut out);
        }
    }
    for t in list(doc, "trials") {
        let path = format!("trials/{}", text(t, "id"));
        for e in list(t, "events") {
            push(&mut out, "event_type", text(e, "event_type"), &path, "narrative");
        }
        for p in list(t, "participants") {
            push(&mut out, "entity_type", text(p, "type"), &path, "narrative");
        }
    }
    out
}

/// The symbols the catalog's associations attach: each association is a use of the symbol it names, in the
/// catalog's view (SIGIL S08; the catalog module).
fn catalog_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for (i, a) in list(doc, "associations").iter().enumerate() {
        let symbol = a.get("symbol").unwrap_or(&Value::Null);
        if let Some(kind) = symbol.get("kind").and_then(Value::as_str).and_then(SymbolKind::parse) {
            let id = symbol.get("id").and_then(Value::as_str).unwrap_or("");
            push(&mut out, kind.as_str(), id, &format!("associations/{i}"), "catalog");
        }
    }
    out
}

pub fn actor_uses(doc: &Value) -> Vec<Use> {
    let mut out = Vec::new();
    for a in list(doc, "archetypes") {
        push(&mut out, "entity_type", text(a, "entity_type"), &format!("archetypes/{}", text(a, "id")), "actors");
    }
    for a in list(doc, "actors") {
        push(&mut out, "entity", text(a, "entity"), &format!("actors/{}", text(a, "id")), "actors");
    }
    for a in list(doc, "actions") {
        if let Some(p) = a.get("performs") {
            walk(p, &format!("actions/{}", text(a, "id")), "actors", &mut out);
        }
    }
    out
}

fn use_value(u: &Use) -> Value {
    Value::map([("view", u.view.into()), ("path", u.path.as_str().into())])
}

/// Every shared definition with its uses in each view, and every reference that has no definition.
pub fn index(doc: &Value) -> Value {
    let (vocab, _) = full_vocabulary(doc);
    let mut uses = world_uses(doc);
    uses.extend(narrative_uses(doc));
    uses.extend(actor_uses(doc));
    uses.extend(catalog_uses(doc));
    let (project, _) = project_owner_version(doc);
    let symbol_kind = |kind: &str| match kind {
        "entity_type" => SymbolKind::EntityType,
        "resource" => SymbolKind::Resource,
        "event_type" => SymbolKind::Event,
        "mark" => SymbolKind::Mark,
        _ => SymbolKind::Relationship,
    };
    let mut defined = Vec::new();
    for (section, kind) in KINDS {
        for def in list(doc, section) {
            let id = match def {
                Value::Str(s) => s.as_str(),
                _ => text(def, "id"),
            };
            // Who owns the definition, and whether it is the project's own or an imported one (AA-021, AA-022).
            let owner = vocab.get(symbol_kind(kind), id).map_or(project.as_str(), |s| s.owner.as_str());
            defined.push(Value::map([
                ("id", id.into()),
                ("kind", kind.into()),
                ("label", text(def, "label").into()),
                ("owner", owner.into()),
                ("imported", (owner != project).into()),
                ("used_by", Value::List(uses.iter().filter(|u| u.kind == kind && u.id == id).map(use_value).collect())),
            ]));
        }
    }
    let known = |u: &Use| match u.kind {
        "event_type" => vocab.contains(SymbolKind::Event, &u.id),
        "entity_type" => vocab.contains(SymbolKind::EntityType, &u.id),
        "relationship_kind" => vocab.contains(SymbolKind::Relationship, &u.id),
        "resource" => vocab.contains(SymbolKind::Resource, &u.id),
        "mark" => vocab.contains(SymbolKind::Mark, &u.id),
        _ => true,
    };
    let undeclared = uses
        .iter()
        .filter(|u| u.kind != "entity" && !known(u))
        .map(|u| Value::map([("id", u.id.as_str().into()), ("kind", u.kind.into()), ("view", u.view.into()), ("path", u.path.as_str().into())]))
        .collect();
    Value::map([("defined", Value::List(defined)), ("undeclared", Value::List(undeclared))])
}
