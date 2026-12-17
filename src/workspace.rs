//! The project a studio session works on: one semantic document (`project.json`) and one layout document
//! (`layout.json`).
//!
//! One document holds everything every view edits, so a definition made in one view is the same definition
//! in every other view, and one edit (for example a rename) updates all its references together:
//!
//! - shared symbols: `entity_types`, `resources`, `event_types`, `relationship_kinds`
//! - `imports`: the packages whose shared definitions the project uses without owning them (`crate::imports`)
//! - `generated`: the record of what was accepted from which generation proposal (`crate::generate`); no engine
//!   reads it
//! - world (EDICT): `entities`, `relationships`, `rules`, `checks`, `scenarios`
//! - narrative (OMEN): `graphs`, `trials`
//! - actors (ANIMUS): `needs`, `goals`, `actions`, `archetypes`, `actors`, `actor_runs`
//!
//! `modules` says which views the project uses. A project that uses one module never needs content for the
//! other. The layout document holds canvas positions only and never takes part in compilation.

use crate::project::AuthoringProject;
use nexus::{json, Value};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const PROJECT_FORMAT: &str = "scribe.project";
pub const PROJECT_FORMAT_VERSION: i64 = 1;
pub const PROJECT_FILE: &str = "project.json";
pub const LAYOUT_FILE: &str = "layout.json";

#[derive(Clone, Debug)]
pub struct Project {
    pub dir: PathBuf,
    pub doc: Value,
    pub layout: Value,
}

impl Project {
    pub fn load(dir: &Path) -> Result<Project, String> {
        let path = dir.join(PROJECT_FILE);
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let doc = json::parse(&text).map_err(|e| format!("{}: {}", path.display(), e.message))?;
        if doc.get("format").and_then(Value::as_str) != Some(PROJECT_FORMAT) {
            return Err(format!("{} is not a SCRIBE project", path.display()));
        }
        if doc.get("format_version").and_then(Value::as_int) != Some(PROJECT_FORMAT_VERSION) {
            return Err(format!("{}: unsupported project format version", path.display()));
        }
        let layout = match std::fs::read_to_string(dir.join(LAYOUT_FILE)) {
            Ok(t) => json::parse(&t).unwrap_or_else(|_| Value::Map(BTreeMap::new().into())),
            Err(_) => Value::Map(BTreeMap::new().into()),
        };
        Ok(Project { dir: dir.to_path_buf(), doc, layout })
    }

    /// Creates a project directory from a template. Refuses to overwrite an existing project.
    pub fn create(dir: &Path, template_name: &str) -> Result<Project, String> {
        if dir.join(PROJECT_FILE).exists() {
            return Err(format!("{} already holds a project", dir.display()));
        }
        let doc = template(template_name).ok_or_else(|| format!("unknown template {template_name:?} (available: {})", TEMPLATES.join(", ")))?;
        std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()))?;
        let p = Project { dir: dir.to_path_buf(), doc, layout: Value::Map(BTreeMap::new().into()) };
        p.save_doc()?;
        Ok(p)
    }

    /// Compiles the project from its folder, so that its imports resolve (`crate::build_in`).
    pub fn build(&self) -> crate::Build {
        crate::build_in(Some(&self.dir), &self.doc)
    }

    pub fn save_doc(&self) -> Result<(), String> {
        write_atomic(&self.dir.join(PROJECT_FILE), &pretty(&self.doc))
    }

    pub fn save_layout(&self) -> Result<(), String> {
        write_atomic(&self.dir.join(LAYOUT_FILE), &pretty(&self.layout))
    }
}

/// Writes through a temporary file so an interrupted save never leaves a truncated document.
pub fn write_atomic(path: &Path, text: &str) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("{}: {e}", path.display()))
}

/// Indented JSON with sorted keys, so project files diff cleanly under version control.
pub fn pretty(v: &Value) -> String {
    let mut out = String::new();
    write_pretty(v, 0, &mut out);
    out.push('\n');
    out
}

fn write_pretty(v: &Value, depth: usize, out: &mut String) {
    let pad = |n: usize, out: &mut String| out.push_str(&"  ".repeat(n));
    match v {
        Value::List(l) if !l.is_empty() => {
            out.push_str("[\n");
            for (i, x) in l.iter().enumerate() {
                pad(depth + 1, out);
                write_pretty(x, depth + 1, out);
                out.push_str(if i + 1 < l.len() { ",\n" } else { "\n" });
            }
            pad(depth, out);
            out.push(']');
        }
        Value::Map(m) if !m.is_empty() => {
            out.push_str("{\n");
            for (i, (k, x)) in m.iter().enumerate() {
                pad(depth + 1, out);
                out.push_str(&json::encode(&Value::Str(k.clone())));
                out.push_str(": ");
                write_pretty(x, depth + 1, out);
                out.push_str(if i + 1 < m.len() { ",\n" } else { "\n" });
            }
            pad(depth, out);
            out.push('}');
        }
        scalar => out.push_str(&json::encode(scalar)),
    }
}

// ------------------------------------------------------------------------------------------- document access

pub fn list<'a>(doc: &'a Value, section: &str) -> &'a [Value] {
    doc.get(section).and_then(Value::as_list).unwrap_or(&[])
}

pub fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v.get(key).and_then(Value::as_str).unwrap_or("")
}

/// Whether the project uses a module (`world`, `narrative` or `actors`). Absent means it does, except that a
/// project written before actors existed does not use them.
pub fn uses(doc: &Value, module: &str) -> bool {
    doc.get("modules").and_then(|m| m.get(module)).and_then(Value::as_bool).unwrap_or(module != "actors" || doc.get("modules").is_none())
}

/// The account that holds an entity's resources. One account per holding entity keeps the instance table a
/// plain stock table; the runtime itself allows more.
pub fn account_id(entity_id: &str) -> String {
    format!("account:{entity_id}")
}

// ------------------------------------------------------------------------------------------------- templates

pub const TEMPLATES: [&str; 8] = ["stock", "blank", "settlement", "inquiry", "metroidvania", "rts_campaign", "abstract_game", "standalone_narrative"];

pub fn template(name: &str) -> Option<Value> {
    match name {
        "blank" => Some(json::parse(BLANK).expect("template is valid JSON")),
        "stock" => Some(json::parse(STOCK).expect("template is valid JSON")),
        other => crate::templates::by_name(other).map(|p| from_graph_project(&p, other)),
    }
}

/// Opens an existing graph-only authoring project as a narrative-only studio project.
pub fn from_graph_project(p: &AuthoringProject, label: &str) -> Value {
    let pack = &p.manifest.pack_id;
    let world_id = pack.split_once(':').map_or(pack.as_str(), |(_, l)| l).replace(':', "_");
    let graphs = p
        .documents
        .values()
        .filter(|d| d.kind == "graph")
        .map(|d| {
            let mut body = d.body.as_map().cloned().unwrap_or_default();
            body.insert("id".into(), d.id.as_str().into());
            Value::Map(body.into())
        })
        .collect();
    // Declare local symbol contracts for any external names the graphs reference (AA-007).
    let mut builtins = nexus::builtin_vocabulary();
    for s in omen::builtin_vocabulary().symbols() {
        let _ = builtins.define(s.clone());
    }
    let mut entity_types = std::collections::BTreeSet::new();
    let mut attributes = std::collections::BTreeSet::new();
    let mut relationships = std::collections::BTreeSet::new();
    let mut predicates = std::collections::BTreeSet::new();
    let mut events = std::collections::BTreeSet::new();
    let mut actions = std::collections::BTreeSet::new();
    let mut policies = std::collections::BTreeSet::new();
    for d in p.documents.values().filter(|d| d.kind == "graph") {
        if let Ok(g) = omen::load::parse_graph_def(&d.id, &d.body) {
            for r in builtins.check(&g.references()) {
                match r.kind {
                    nexus::SymbolKind::EntityType => { entity_types.insert(r.id); }
                    nexus::SymbolKind::Attribute => { attributes.insert(r.id); }
                    nexus::SymbolKind::Relationship => { relationships.insert(r.id); }
                    nexus::SymbolKind::Predicate => { predicates.insert(r.id); }
                    nexus::SymbolKind::Event => { events.insert(r.id); }
                    nexus::SymbolKind::Action => { actions.insert(r.id); }
                    nexus::SymbolKind::ObserverPolicy => { policies.insert(r.id); }
                    _ => {}
                }
            }
        }
    }
    let id_objs = |set: std::collections::BTreeSet<String>| Value::List(set.into_iter().map(|id| Value::map([("id", id.into())])).collect());
    let empty = || Value::List(vec![]);
    Value::map([
        ("format", PROJECT_FORMAT.into()),
        ("format_version", PROJECT_FORMAT_VERSION.into()),
        (
            "project",
            Value::map([
                ("id", pack.as_str().into()),
                ("version", p.manifest.pack_version.as_str().into()),
                ("label", label.replace('_', " ").as_str().into()),
                ("world_id", world_id.as_str().into()),
                ("seed", 1.into()),
                ("profile", "minimal".into()),
            ]),
        ),
        ("modules", Value::map([("world", false.into()), ("narrative", true.into()), ("actors", false.into())])),
        ("narrative_capabilities", Value::List(p.manifest.required_capabilities.iter().map(|c| c.as_str().into()).collect())),
        ("entity_types", id_objs(entity_types)),
        ("attributes", id_objs(attributes)),
        ("relationship_kinds", id_objs(relationships)),
        ("predicates", id_objs(predicates)),
        ("resources", empty()),
        ("event_types", id_objs(events)),
        ("host_actions", id_objs(actions)),
        ("observer_policies", id_objs(policies)),
        ("entities", empty()),
        ("relationships", empty()),
        ("rules", empty()),
        ("checks", empty()),
        ("scenarios", empty()),
        ("graphs", Value::List(graphs)),
        ("trials", empty()),
    ])
}

const BLANK: &str = r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:project", "version": "0.1.0", "label": "New project", "world_id": "world", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [], "relationship_kinds": [], "resources": [], "event_types": [],
  "entities": [], "relationships": [], "rules": [], "checks": [], "scenarios": [],
  "graphs": [], "trials": [],
  "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": []
}"#;

/// A nonspatial stock model with a progression that follows it: holders, one counted resource, a low-stock
/// signal, a replenishment rule, and a supply incident that opens on the signal and closes on the restock.
/// The incident reacts to event types the world defines: the same definitions, used from both views.
const STOCK: &str = r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "example:stock", "version": "0.1.0", "label": "Stock ledger", "world_id": "stock", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "entity_types": [
    {"id": "example:store", "label": "Store", "holds_resources": true,
     "attributes": [{"key": "region", "type": "string"}, {"key": "reorder_point", "type": "int", "unit": "each"}]},
    {"id": "example:supplier", "label": "Supplier", "holds_resources": true, "attributes": []}
  ],
  "relationship_kinds": [
    {"id": "example:supplies", "label": "supplies", "from": "example:supplier", "to": "example:store"}
  ],
  "units": [
    {"id": "each", "label": "Each"}
  ],
  "predicates": [
    {"id": "stocked", "label": "Stocked", "type": "bool"},
    {"id": "reachable", "label": "Reachable", "type": "bool"},
    {"id": "placed", "label": "Placed", "type": "bool"},
    {"id": "has_spare", "label": "Has spare", "type": "bool"}
  ],
  "capabilities": [
    {"id": "ordering", "label": "Ordering"},
    {"id": "transfers", "label": "Transfers"}
  ],
  "resources": [
    {"id": "example:widget", "label": "Widget", "unit": "each", "precision": 1, "allow_debt": false, "max_per_account": null}
  ],
  "event_types": [
    {"id": "example:low_stock", "label": "Low stock",
     "fields": [{"name": "account", "kind": "account"}, {"name": "balance", "kind": "integer"}]},
    {"id": "example:restocked", "label": "Restocked", "fields": [{"name": "account", "kind": "account"}]}
  ],
  "entities": [
    {"id": "supplier:acme", "type": "example:supplier", "attrs": {}, "balances": {"example:widget": 100}},
    {"id": "store:north", "type": "example:store", "attrs": {"region": "north", "reorder_point": 5}, "balances": {"example:widget": 12}},
    {"id": "store:south", "type": "example:store", "attrs": {"region": "south", "reorder_point": 5}, "balances": {"example:widget": 3}}
  ],
  "relationships": [
    {"id": "rel:acme_north", "kind": "example:supplies", "from": "supplier:acme", "to": "store:north"},
    {"id": "rel:acme_south", "kind": "example:supplies", "from": "supplier:acme", "to": "store:south"}
  ],
  "rules": [
    {"id": "example:flag_low_stock", "label": "Flag low stock",
     "trigger": "resource.transferred", "priority": 100,
     "condition": {"op": "lt", "args": [{"event_field": "from_balance"}, 5]},
     "effects": [{"type": "core:emit", "args": {
        "event_type": "example:low_stock",
        "payload": {"map": {"account": {"event_field": "from"}, "balance": {"event_field": "from_balance"}}}}}]},
    {"id": "example:restock", "label": "Restock from supplier",
     "trigger": "example:low_stock", "priority": 100,
     "effects": [
       {"type": "core:transfer", "args": {
          "from": "account:supplier:acme", "to": {"event_field": "account"}, "resource": "example:widget", "quantity": 10}},
       {"type": "core:emit", "args": {
          "event_type": "example:restocked", "payload": {"map": {"account": {"event_field": "account"}}}}}]}
  ],
  "checks": [
    {"id": "check:total_conserved", "label": "Total widgets stay at 115",
     "expr": {"op": "eq", "args": [
        {"op": "add", "args": [
          {"balance": {"account": "account:supplier:acme", "resource": "example:widget"}},
          {"op": "add", "args": [
            {"balance": {"account": "account:store:north", "resource": "example:widget"}},
            {"balance": {"account": "account:store:south", "resource": "example:widget"}}]}]},
        115]}}
  ],
  "scenarios": [
    {"id": "scenario:transfers", "label": "Transfers and a refused transfer", "until": 4,
     "steps": [
       {"id": "step:1", "tick": 2, "label": "North sends 4 to South", "command": "core:transfer", "expect": "completed",
        "params": {"from": "account:store:north", "to": "account:store:south", "resource": "example:widget", "quantity": 4}},
       {"id": "step:2", "tick": 3, "label": "North sends 5 more (drops below 5)", "command": "core:transfer", "expect": "completed",
        "params": {"from": "account:store:north", "to": "account:store:south", "resource": "example:widget", "quantity": 5}},
       {"id": "step:3", "tick": 4, "label": "South tries to send 50 it does not have", "command": "core:transfer",
        "expect": "failed", "expect_code": "INSUFFICIENT_RESOURCE",
        "params": {"from": "account:store:south", "to": "account:store:north", "resource": "example:widget", "quantity": 50}}
     ]}
  ],
  "graphs": [
    {"id": "example:supply_incident", "label": "Supply incident", "version": 1, "arcs": ["incident"],
     "obligations": [
       {"id": "example:restock_due", "label": "Restock is due", "open_on": "example:shortage_noticed",
        "permitted_dispositions": ["restocked", "escalated"], "deadline_ticks": 5, "closure_required": true,
        "deadline_disposition": {"disposition": "escalated", "status": "broken"}}
     ],
     "nodes": [
       {"id": "example:shortage_noticed", "label": "Shortage noticed", "arc_id": "incident", "kind": "observe",
        "policy": "observational", "priority": 100,
        "eligibility": {"op": "event_occurred", "event_type": "example:low_stock"},
        "outcomes": [{"id": "noticed", "order": 1,
          "effects": [{"type": "establish_assertion", "proposition": "example:shortage_open", "perspective": "operations"}]}]},
       {"id": "example:restock_confirmed", "label": "Restock confirmed", "arc_id": "incident", "kind": "narrative", "priority": 50,
        "eligibility": {"op": "all", "args": [
          {"op": "has_assertion", "proposition": "example:shortage_open"},
          {"op": "event_occurred", "event_type": "example:restocked"}]},
        "outcomes": [{"id": "confirmed", "order": 1,
          "effects": [{"type": "dispose_obligation", "obligation": "example:restock_due", "disposition": "restocked", "status": "fulfilled"}]}]}
     ],
     "edges": [
       {"id": "e:noticed_confirmed", "source": "example:shortage_noticed", "target": "example:restock_confirmed",
        "source_outcome": "noticed", "kind": "requires"}
     ]}
  ],
  "trials": [
    {"id": "trial:incident", "label": "Incident follows the world scenario", "graph": "example:supply_incident", "until": 5,
     "source": "world", "world_scenario": "scenario:transfers", "complete_requests": true,
     "participants": [], "facts": [], "events": []}
  ],
  "needs": [
    {"id": "example:restock_pressure", "label": "Restock pressure", "rate_per_tick": 30, "threshold": 300}
  ],
  "goals": [
    {"id": "example:keep_shelves_stocked", "label": "Keep shelves stocked", "need": "example:restock_pressure", "need_min": 300,
     "wants": {"store.stocked": true}, "priority_class": 10, "urgency": 400, "preference": 100, "obligation": 0,
     "expected_benefit": 200, "estimated_cost": 50, "risk": 10, "min_commitment_ticks": 3, "interruptible": true}
  ],
  "actions": [
    {"id": "example:order_from_supplier", "label": "Order from supplier", "requires": {"supplier.reachable": true}, "produces": {"order.placed": true},
     "cost": 2, "duration_ticks": 1, "capabilities": ["ordering"],
     "performs": {"command": "core:transfer", "params": {"from": "account:supplier:acme", "to": "$account", "resource": "example:widget", "quantity": 10}}},
    {"id": "example:shelve_delivery", "label": "Shelve the delivery", "requires": {"order.placed": true}, "produces": {"store.stocked": true},
     "cost": 1, "duration_ticks": 1, "capabilities": [],
     "satisfies": {"need": "example:restock_pressure", "amount": 300}},
    {"id": "example:borrow_from_sister_store", "label": "Borrow from the sister store", "requires": {"sister.has_spare": true}, "produces": {"store.stocked": true},
     "cost": 6, "duration_ticks": 2, "capabilities": ["transfers"],
     "satisfies": {"need": "example:restock_pressure", "amount": 300}}
  ],
  "archetypes": [
    {"id": "example:store_manager", "label": "Store manager", "entity_type": "example:store", "capabilities": ["ordering", "transfers"],
     "needs": {"example:restock_pressure": 240}}
  ],
  "actors": [
    {"id": "manager:north", "archetype": "example:store_manager", "entity": "store:north",
     "knows": {"supplier.reachable": true, "sister.has_spare": true}},
    {"id": "manager:south", "archetype": "example:store_manager", "entity": "store:south",
     "knows": {"supplier.reachable": true, "sister.has_spare": true}}
  ],
  "actor_runs": [
    {"id": "run:supplier_outage", "label": "Only the north manager hears the supplier is unreachable", "until": 6,
     "steps": [
       {"id": "step:1", "tick": 2, "kind": "tell", "to": "manager:north", "fact": "supplier.reachable", "value": false}
     ]}
  ]
}"#;
