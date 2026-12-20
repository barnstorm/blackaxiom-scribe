//! Execution authority over what a progression asks of the world (NEXUS 14: "Direct execution requires assigned
//! authority and an executor. A CNG request shall not override agent decisions implicitly"; NEXUS 7, 9, 12.3, I-14;
//! EDICT Addendum 01 ED-A020).
//!
//! A narrative request that names an actor (a `request_world_action` with `parameters.actor_id`, or with `actor`, a
//! role whose entity OMEN puts there) is the narrative asking, not deciding: the composition puts it to the actor's
//! decision authority, and the world sees it only if that authority accepts. Only a progression that holds the
//! execution authority over the operation for that actor sends it straight to the world. At the world, the composition
//! registers a disjoint operation partition (`core:register_decision_provider {operations}`, ED-A020; nexus `9170fdf`,
//! edict `727abad`) and carries that partition's fencing epoch on the direct-execution intent at B6 so both built-in
//! commands and authored world actions (registered in EDICT's `describe().schemas` since edict `9470558`) commit past
//! the actor's decision lease, while the actor's decision authority keeps its other operations and is fenced from the
//! assigned one; releasing the authority revokes the partition (`core:revoke_decision_provider`) before the next
//! commit. Content assigns it in the shared vocabulary as NEXUS's `authority_scope` (`authority: "execution"`,
//! `holder` the progression's id, `operations` the action symbols, `actors` the actors, left out for any actor), which
//! the host gives NEXUS's `Composition::declare_operations` when it opens a session (nexus `f059d0d`). SCRIBE writes
//! that one shape and adds no second one: the progression form of the narrative view and the authority scope's own
//! form both edit `authority_scopes`, and the symbol file carries it as authored.
//!
//! The check asks NEXUS, not a copy of its rule (guidance AA-007): the project's actor-entity identities are
//! registered on a composition of NEXUS's own and every assigning scope is declared through `declare_operations`, so a
//! scope NEXUS would refuse at session open (including two holders for one actor under its two names, AUTH-005) is an
//! error at the scope in NEXUS's code and words; and whether a request is covered is read from that composition's
//! authority map, as B6 reads it. A request that names an actor, is not covered, and that nothing in the project
//! decides is reported at its beat (`NO_EXECUTION_AUTHORITY`): a narrative request reaches an actor's decision
//! authority through a decision point the host gives the agency, which content cannot declare and a `scribe run` does
//! not have. It is a warning, not an error, because a game's host may give the agency that decision point (rule 1).
//! The finding names the request, the actor and the two ways to resolve it. This is the migration for content written
//! before omen `dd0c9d9`, which sent such a request to the world as an opportunity.

use crate::symbols::definition_path;
use crate::workspace::{list, text, uses};
use crate::world::{Diagnostic, Severity};
use nexus::{Authority, Composition, Slots, SymbolKind, Value, Vocabulary};

/// The code of the finding on a request that nothing will carry out.
pub const NO_EXECUTION_AUTHORITY: &str = "NO_EXECUTION_AUTHORITY";

/// What the check found: its diagnostics, and every request of the project's progressions that names an actor, for
/// the narrative view (`{graph, node, path, action, actor, role, assigned, holder}`).
#[derive(Clone, Debug)]
pub struct Check {
    pub diagnostics: Vec<Diagnostic>,
    pub requests: Value,
}

/// Who a request names: an actor by name, or whoever fills a role of the progression.
enum Named {
    Actor(String),
    Role(String),
}

/// Whether a symbol is a scope that assigns something: it names a holder (NEXUS reads a scope without one as a scope
/// that assigns nothing).
fn assigns(s: &nexus::Symbol) -> bool {
    !matches!(s.definition.get("holder"), None | Some(Value::Null))
}

/// The code of the finding on a request for an action the world does not register.
pub const UNREGISTERED_ACTION: &str = "UNREGISTERED_ACTION";

/// Both authority and argument checks see the same requests. Preserve the source
/// indices even when other effects are interleaved with the requests.
pub(crate) fn world_requests(node: &Value) -> impl Iterator<Item = (Option<usize>, usize, &Value)> {
    let start = list(node, "start_effects").iter().enumerate().map(|(i, e)| (None, i, e));
    let outcomes = list(node, "outcomes").iter().enumerate().flat_map(|(j, o)| {
        list(o, "effects").iter().enumerate().map(move |(i, e)| (Some(j), i, e))
    });
    start.chain(outcomes).filter(|(_, _, e)| text(e, "type") == "request_world_action")
}

/// Checks the assignments the vocabulary declares and the requests of the document's progressions against them.
/// `vocab` is the composed vocabulary (NEXUS's built-ins, the enabled engines', the project's and its imports').
/// `registered` is what the project's world declares as its action schemas, when the project has one (EDICT's own
/// descriptor, `world::Compiled::schemas`): a request for another action is refused at B6 before any actor is asked
/// (NEXUS 12.3: "Map graph requests to world operations through registered action schemas"), and is reported.
pub fn check(doc: &Value, vocab: &Vocabulary, registered: &[String]) -> Check {
    let mut out = Check { diagnostics: Vec::new(), requests: Value::List(Vec::new()) };
    let slots = Slots { world: None, agency: None, narrative: None, host: None, physical: None, clock: "scribe:validate".into(), coordinator: None };
    let Ok(mut composition) = Composition::new("scribe:validate", &slots, &[]) else {
        return out;
    };
    // One actor, two names (`bindings` at session open): register each actor-entity pair before declaring scopes so
    // NEXUS's `check_names_agree` catches two holders for one actor under its two names (AUTH-005, DUPLICATE_CONFLICT).
    for a in list(doc, "actors") {
        let (id, entity) = (text(a, "id"), text(a, "entity"));
        if !id.is_empty() && !entity.is_empty() && id != entity {
            let _ = composition.register_identity(id, entity);
        }
    }
    let mut error = |path: String, e: nexus::NexusError| {
        out.diagnostics.push(Diagnostic { related: vec![path.clone()], ..Diagnostic::new(Severity::Error, "authority", e.code.as_str(), path, format!("{}: {}", e.code.as_str(), e.message)) });
    };
    // Everything but the assigning scopes, declared once: an action whose own `authority` NEXUS refuses is refused here
    // as the host's session would be, and then no scope can be judged until it is fixed.
    let mut base = Vocabulary::new();
    for s in vocab.symbols().filter(|s| !(s.kind == SymbolKind::AuthorityScope && assigns(s))) {
        let _ = base.define(s.clone());
    }
    match composition.declare_operations(&base) {
        Err(e) => {
            // NEXUS names the action first ("action <id>: ..."); an identifier has no ": " in it.
            let action = e.message.strip_prefix("action ").and_then(|m| m.split_once(": ")).map(|(a, _)| a.to_string());
            let path = action.map_or_else(|| "authority_scopes".to_string(), |a| definition_path(doc, &format!("action/{a}")));
            error(path, e);
        }
        // Each assigning scope on its own, in order, into the one authority map: NEXUS's refusal of one is reported at
        // it and leaves the map as it was, and a second holder of what an earlier scope holds is refused at the second.
        Ok(()) => {
            for scope in vocab.of_kind(SymbolKind::AuthorityScope).filter(|s| assigns(s)) {
                let mut with = base.clone();
                let declared = with.define(scope.clone()).and_then(|_| composition.declare_operations(&with));
                if let Err(e) = declared {
                    error(definition_path(doc, &format!("authority_scope/{}", scope.id)), e);
                }
            }
        }
    }

    // The requests of the progressions that name an actor, read against the authority map as B6 reads it.
    let actors = list(doc, "actors");
    let owner = |action: &str, actor: Option<&str>| composition.ownership.owner(action, Authority::Execution, actor).map(str::to_string);
    let mut rows = Vec::new();
    for g in list(doc, "graphs") {
        let graph = text(g, "id");
        for n in list(g, "nodes") {
            let node = text(n, "id");
            for (outcome, i, e) in world_requests(n) {
                let at = match outcome {
                    None => format!("start_effects/{i}"),
                    Some(j) => format!("outcomes/{j}/effects/{i}"),
                };
                let action = text(e, "action");
                if !registered.is_empty() && !action.is_empty() && !registered.iter().any(|r| r == action) {
                    out.diagnostics.push(Diagnostic {
                        severity: Severity::Warning,
                        source: "authority",
                        code: UNREGISTERED_ACTION.into(),
                        related: vec![graph.to_string(), node.to_string(), format!("{at}/{action}")],
                        path: format!("graphs/{graph}/nodes/{node}"),
                        message: format!(
                            "{UNREGISTERED_ACTION}: {node} of {graph} asks the world for {action} ({at}), and the world does not register {action} among the {} action schemas it declares, so the composition refuses the request UNKNOWN_REFERENCE before anyone is asked and nothing reaches the world (NEXUS 12.3). Ask for an operation the world registers, or run it with a world that registers {action}.",
                            registered.len()
                        ),
                        ..Default::default()
                    });
                }
                // OMEN writes the bound entity over a literal actor_id. A scope
                // covering only that literal cannot authorize a dynamic role.
                let named = match (e.get("parameters").and_then(|p| p.get("actor_id")).and_then(Value::as_str), e.get("actor").and_then(Value::as_str)) {
                    (_, Some(r)) if !r.is_empty() => Named::Role(r.to_string()),
                    (Some(a), _) if !a.is_empty() => Named::Actor(a.to_string()),
                    _ => continue,
                };
                // One actor, two names: its agent id and its world entity (the symbol file's `bindings`, which the host
                // registers as NEXUS's identity map).
                let (names, actor_id): (Vec<String>, Option<String>) = match &named {
                    Named::Actor(a) => {
                        let found = actors.iter().find(|x| text(x, "id") == a || text(x, "entity") == a);
                        let mut names = vec![a.clone()];
                        if let Some(x) = found {
                            for other in [text(x, "id"), text(x, "entity")] {
                                if !other.is_empty() && !names.iter().any(|n| n == other) {
                                    names.push(other.to_string());
                                }
                            }
                        }
                        (names, found.map(|x| text(x, "id").to_string()))
                    }
                    Named::Role(_) => (Vec::new(), None),
                };
                let held: Option<String> = match &named {
                    Named::Actor(_) => names.iter().find_map(|x| owner(action, Some(x))),
                    Named::Role(_) => owner(action, None),
                };
                let assigned = held.as_deref() == Some(graph);
                rows.push(Value::map([
                    ("graph", graph.into()),
                    ("node", node.into()),
                    ("path", format!("graphs/{graph}/nodes/{node}/{at}").as_str().into()),
                    ("action", action.into()),
                    ("actor", match &named { Named::Actor(a) => a.as_str().into(), Named::Role(_) => Value::Null }),
                    ("role", match &named { Named::Role(r) => r.as_str().into(), Named::Actor(_) => Value::Null }),
                    ("assigned", assigned.into()),
                    ("holder", held.as_deref().map_or(Value::Null, Value::from)),
                ]));
                if assigned {
                    continue;
                }
                let (who, whom, covers) = match &named {
                    Named::Actor(a) => (format!("actor {a}"), a.clone(), a.clone()),
                    Named::Role(r) => (format!("whoever fills role {r}"), format!("whoever fills role {r}"), "any actor (an assignment that names no actors), since the role is filled at run time".to_string()),
                };
                let elsewhere = match held.as_deref() {
                    Some(h) => format!(" ({h} holds it)"),
                    None => String::new(),
                };
                let reason = if !uses(doc, "actors") {
                    "the project does not use the actors module, so no agency answers for anyone".to_string()
                } else {
                    match (&named, &actor_id) {
                        (Named::Actor(a), None) => format!("{a} is not one of the project's actors, so the agency answers UNKNOWN_ACTOR even where the host gives it a decision point"),
                        (Named::Actor(a), Some(id)) if id != a => format!("{a} is the actor {id}, and only a decision point the host gives the agency takes up a narrative request; a `scribe run` has none"),
                        (Named::Actor(a), Some(_)) => format!("{a} is one of the project's actors, and only a decision point the host gives the agency takes up a narrative request; a `scribe run` has none"),
                        (Named::Role(_), _) => "only a decision point the host gives the agency takes up a narrative request; a `scribe run` has none".to_string(),
                    }
                };
                let decide = match (&named, &actor_id) {
                    (Named::Actor(a), None) if uses(doc, "actors") => format!("or make {a} an actor and have the game's host give the agency a decision point that accepts or declines the request"),
                    _ if !uses(doc, "actors") => format!("or have the game's own agency, filling the agency slot, decide it for {whom}"),
                    _ => format!("or, if it is for {whom} to decide, have the game's host give the agency a decision point that accepts or declines it"),
                };
                out.diagnostics.push(Diagnostic {
                    severity: Severity::Warning,
                    source: "authority",
                    code: NO_EXECUTION_AUTHORITY.into(),
                    related: vec![graph.to_string(), node.to_string(), format!("{at}/{action}")],
                    path: format!("graphs/{graph}/nodes/{node}"),
                    message: format!(
                        "{NO_EXECUTION_AUTHORITY}: {node} of {graph} asks the world for {action} naming {who} ({at}), and {graph} holds no execution authority over {action} for {whom}{elsewhere}, so the composition puts the request to the decision authority of {whom} instead of the world (NEXUS 14), and nothing here decides it: {reason}. It ends refused (NO_DECISION_HANDLER) and nothing reaches the world. Resolve it one of two ways: if it must happen whatever the actor decides, assign {graph} execution authority over {action} for {covers} (the progression's Execution authority section, or an authority scope with authority execution, holder {graph} and operations {action}); {decide}."
                    ),
                    ..Default::default()
                });
            }
        }
    }
    out.requests = Value::List(rows);
    out
}
