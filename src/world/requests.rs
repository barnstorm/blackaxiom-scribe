//! What a project asks its world to do, read against what that world accepts: a scenario's and a living run's steps,
//! the commands a living run's stand-in host submits, actor actions and narrative requests.
//!
//! The world looks a command up among its own compiled actions first and among the built-in commands second (EDICT
//! `World::admit`). So does this check, with the same definitions: the compiled [`ActionDef`] and its declared
//! parameter types, or `Op::parse`. It asks only what can be known before the run. Whether a precondition holds is the
//! world's to say when the step runs, so a well-formed request that will be refused gives no finding.

use super::compile::{Diagnostic, Severity, ENGINE_REFUSED};
use crate::workspace::{list, text, uses};
use edict::{ops::Op, schema, ActionDef, Content};
use nexus::{json, ErrorCode, Value};
use std::collections::{BTreeMap, BTreeSet};

/// The one parameter every command may carry that its definition does not name: the event that led to it (EDICT 20).
const CAUSE: &str = "cause_event_id";

/// Something wrong with a request, at a field of it (`command`, `params`, `params/<name>`).
struct Fault {
    field: String,
    /// The world refuses the request as it is written. Otherwise the world takes it, and nothing reads the part named.
    refused: bool,
    code: &'static str,
    message: String,
    repair: Option<String>,
}

pub(super) struct Requests<'a> {
    actions: BTreeMap<&'a str, &'a ActionDef>,
    /// The actions as the author wrote them: `inputs` is the author's list, which EDICT does not keep.
    authored: BTreeMap<&'a str, &'a Value>,
    /// Actions an imported package defines: a signature here, with nothing to carry it out (`imports`).
    imported: BTreeSet<&'a str>,
}

impl<'a> Requests<'a> {
    pub(super) fn new(doc: &'a Value, content: Option<&'a Content>) -> Self {
        Requests {
            actions: content.into_iter().flat_map(|c| &c.actions).map(|a| (a.id.as_str(), &**a)).collect(),
            authored: list(doc, "world_actions").iter().map(|a| (text(a, "id"), a)).collect(),
            imported: crate::imports::resolved_files(doc).iter().flat_map(|f| list(f, "symbols")).filter(|s| text(s, "kind") == "action").map(|s| text(s, "id")).collect(),
        }
    }

    fn faults(&self, command: &str, params: &Value, binding: Binding) -> Vec<Fault> {
        if let Some(a) = self.actions.get(command) {
            return self.action_faults(a, params, binding);
        }
        // An action that did not compile is reported at its definition.
        if self.authored.contains_key(command) {
            return Vec::new();
        }
        let built_in = schema::command(command);
        if binding != Binding::Literal && built_in.is_some() {
            let missing = |name: &str| params.get(name).is_none();
            return built_in.into_iter().flat_map(|c| c.params).filter(|p| p.required && missing(p.name)).map(|p| Fault {
                field: format!("params/{}", p.name),
                refused: true,
                code: "MISSING_FIELD",
                message: format!("{command} needs {:?}", p.name),
                repair: None,
            }).collect();
        }
        let Err(e) = Op::parse(command, params) else { return Vec::new() };
        let Some(spec) = built_in else {
            let (message, repair) = if self.imported.contains(command) {
                (
                    format!("{command} is defined by an imported package, which brings its name and parameters and not what carries it out, so this project's world cannot run it"),
                    Some("test it in the package that owns it, or define a world action here".to_string()),
                )
            } else {
                let known = self.actions.keys().copied().chain(schema::CORE_COMMANDS.iter().chain(schema::SOCIETY_COMMANDS).chain(schema::GENERAL_COMMANDS).map(|c| c.command));
                (
                    format!("the world has no command {command:?}: it is neither a world action of this project nor a built-in command"),
                    Some(closest(command, known).map_or("define it under world_actions".to_string(), |c| format!("write {c:?}, or define {command:?} under world_actions"))),
                )
            };
            return vec![Fault { field: "command".into(), refused: true, code: "UNKNOWN_COMMAND", message, repair }];
        };
        // The built-in's own parser names the parameter it refuses in its message.
        let field = spec.params.iter().find(|p| e.message.contains(&format!("{:?}", p.name))).map_or("params".to_string(), |p| format!("params/{}", p.name));
        vec![Fault { field, refused: true, code: ENGINE_REFUSED, message: format!("the world refuses this as written: {}", e.message), repair: None }]
    }

    fn action_faults(&self, a: &ActionDef, params: &Value, binding: Binding) -> Vec<Fault> {
        let id = &a.id;
        let mut out = Vec::new();
        let Value::Map(given) = params else {
            return vec![Fault { field: "params".into(), refused: true, code: "INVALID_PARAMS", message: format!("the parameters of {id} are an object, not {}", json::encode(params)), repair: None }];
        };
        let authored = self.authored.get(id.as_str()).copied().unwrap_or(&Value::Null);
        let inputs: BTreeSet<&str> = list(authored, "inputs").iter().filter_map(Value::as_str).collect();
        let known: BTreeSet<&str> = inputs.iter().copied().chain(a.parameter_types.keys().map(String::as_str)).chain(a.targets.iter().map(|t| t.parameter.as_str())).chain(["actor_id", CAUSE]).collect();
        let mut extra: Vec<&str> = given.iter().map(|(k, _)| k.as_str()).filter(|k| !known.contains(k)).collect();
        // Work out of the world's own declaration, as it does when the request runs (EDICT 14.2 "Parameter types").
        for (name, kind) in &a.parameter_types {
            let field = format!("params/{name}");
            match given.get(name.as_str()) {
                Some(v) if kind.holds(v) || binding.may_supply_typed_value(v) => {}
                Some(v) => out.push(Fault {
                    field,
                    refused: true,
                    code: "INVALID_PARAMS",
                    message: format!("{name} of {id} is declared {}, and {} is not", text(authored.get("parameter_types").unwrap_or(&Value::Null), name), json::encode(v)),
                    repair: None,
                }),
                None if a.parameters.contains_key(name) => {}
                None => out.push(missing(id, name, true, &mut extra)),
            }
        }
        // What the author says an intent supplies and gave no type: the world does not refuse its absence, it reads it
        // as unknown.
        for name in inputs.iter().filter(|n| **n != "actor_id" && !a.parameter_types.contains_key(**n) && !a.parameters.contains_key(**n) && given.get(**n).is_none()) {
            out.push(missing(id, name, false, &mut extra));
        }
        if authored.get("inputs").is_some() {
            for name in extra {
                out.push(Fault { field: format!("params/{name}"), refused: false, code: "UNKNOWN_REFERENCE", message: format!("{id} has no parameter {name:?}"), repair: None });
            }
        }
        out
    }
}

/// A parameter that is not there. When one is there under nearly its name, that is the one mistake, and the finding is
/// at it.
fn missing(id: &str, name: &str, refused: bool, extra: &mut Vec<&str>) -> Fault {
    let effect = if refused { "so the world refuses it" } else { "which the world then reads as unknown" };
    match closest(name, extra.iter().copied()).map(str::to_string) {
        Some(misspelt) => {
            extra.retain(|k| *k != misspelt);
            Fault {
                field: format!("params/{misspelt}"),
                refused,
                code: "UNKNOWN_REFERENCE",
                message: format!("{id} has no parameter {misspelt:?} and does not get {name:?}, {effect}"),
                repair: Some(format!("write {name:?}")),
            }
        }
        None => Fault { field: format!("params/{name}"), refused, code: "MISSING_FIELD", message: format!("{id} does not get {name:?}, {effect}"), repair: None },
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Binding {
    Literal,
    StandIn,
    Performs,
}

impl Binding {
    // Only a whole parameter can supply an integer or bool. Actor and account
    // expansions, interpolation and literal dollar-prefixed words are text.
    // The stand-in host treats {actor} like any other named parameter.
    fn may_supply_typed_value(self, v: &Value) -> bool {
        let Some(name) = v.as_str().and_then(|s| s.strip_prefix('{')).and_then(|s| s.strip_suffix('}')) else { return false };
        match self {
            Self::Literal => false,
            Self::StandIn => !name.is_empty(),
            Self::Performs => !name.is_empty() && name != "actor" && !name.contains(['{', '}']),
        }
    }
}

/// Suggest only nearby names. The edit budget also bounds the part of each
/// row we visit. Three rows suffice for an adjacent transposition.
fn closest<'n>(name: &str, known: impl Iterator<Item = &'n str>) -> Option<&'n str> {
    let a: Vec<char> = name.chars().collect();
    let limit = (a.len() / 4).clamp(1, 3);
    known.filter_map(|k| {
        if a.len().abs_diff(k.chars().count()) > limit {
            return None;
        }
        let d = distance(&a, &k.chars().collect::<Vec<_>>(), limit);
        (d <= limit).then_some((d, k))
    }).min().map(|(_, k)| k)
}

fn distance(a: &[char], b: &[char], limit: usize) -> usize {
    let mut older = vec![limit + 1; b.len() + 1];
    let mut prev: Vec<_> = (0..=b.len()).collect();
    let mut row = older.clone();
    for i in 1..=a.len() {
        let start = i.saturating_sub(limit).max(1);
        let end = (i + limit).min(b.len());
        row[start - 1] = if start == 1 { i } else { limit + 1 };
        for j in start..=end {
            row[j] = (prev[j - 1] + usize::from(a[i - 1] != b[j - 1])).min(prev[j] + 1).min(row[j - 1] + 1);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                row[j] = row[j].min(older[j - 2] + 1);
            }
        }
        if end < b.len() {
            row[end + 1] = limit + 1;
        }
        std::mem::swap(&mut older, &mut prev);
        std::mem::swap(&mut prev, &mut row);
    }
    prev[b.len()]
}

fn params_of(request: &Value) -> Value {
    request.get("params").cloned().unwrap_or_else(|| Value::map([]))
}

impl Requests<'_> {
    /// A scenario step. One that expects the world to refuse a malformed request says so by its code
    /// (`"expect_code": "INVALID_SCHEMA"`), and the run proves it: that is no mistake. One that expects any refusal at
    /// all is warned, because a misspelling would meet it too. `true` when the request is one the world can read.
    pub(super) fn step(&self, step: &Value, path: &str, out: &mut Vec<Diagnostic>) -> bool {
        let faults = self.faults(text(step, "command"), &params_of(step), Binding::Literal);
        let readable = !faults.iter().any(|f| f.refused);
        let refusal_expected = matches!(text(step, "expect"), "failed" | "rejected");
        let code = text(step, "expect_code");
        for mut f in faults {
            let mut severity = if f.refused { Severity::Error } else { Severity::Warning };
            if f.refused && refusal_expected && code == ErrorCode::InvalidSchema.as_str() {
                continue;
            }
            if f.refused && refusal_expected && code.is_empty() {
                severity = Severity::Warning;
                f.message += ". The step expects any refusal, so this mistake would pass for the one it tests";
                f.repair = Some(match f.repair {
                    Some(r) => format!("{r}; or, if a malformed request is the test, give it \"expect_code\": \"INVALID_SCHEMA\""),
                    None => "correct it, or, if a malformed request is the test, give the step \"expect_code\": \"INVALID_SCHEMA\"".into(),
                });
            }
            out.push(f.at(path, severity));
        }
        readable
    }

    /// The living runs' requests, and the world action each actor's action performs. None of them can say it expects to
    /// be malformed: a refused step ends a living run, and an actor's malformed intent is refused every time.
    pub(super) fn rest(&self, doc: &Value, out: &mut Vec<Diagnostic>) {
        let mut wrong_kind = Vec::new();
        let mut check = |request: &Value, binding: Binding, path: &str| {
            for f in self.faults(text(request, "command"), &params_of(request), binding) {
                let severity = if f.refused { Severity::Error } else { Severity::Warning };
                out.push(f.at(path, severity));
            }
        };
        for run in list(doc, "living_runs") {
            let path = format!("living_runs/{}", text(run, "id"));
            for (i, step) in list(run, "steps").iter().enumerate() {
                let path = format!("{path}/steps/#{i}");
                match text(step, "kind") {
                    "" | "command" => check(step, Binding::Literal, &path),
                    "claim" | "release" | "demand" => {}
                    other => wrong_kind.push(Diagnostic::new(Severity::Error, "editor", "INVALID_FIELD", format!("{path}/kind"), format!("a step is a command, claim, release or demand, not {other:?}"))),
                }
            }
            for (action, how) in run.get("host").and_then(|h| h.get("actions")).and_then(Value::as_map).into_iter().flatten() {
                for (i, command) in list(how, "commands").iter().enumerate() {
                    check(command, Binding::StandIn, &format!("{path}/host/actions/{action}/commands/#{i}"));
                }
            }
        }
        if uses(doc, "actors") {
            for a in list(doc, "actions") {
                // Only a project's own action: the actors' view reports an unknown command and a built-in's parameters.
                if let Some(p) = a.get("performs").filter(|p| self.actions.contains_key(text(p, "command"))) {
                    check(p, Binding::Performs, &format!("actions/{}/performs", text(a, "id")));
                }
            }
        }
        out.append(&mut wrong_kind);
        if uses(doc, "narrative") {
            for graph in list(doc, "graphs") {
                for node in list(graph, "nodes") {
                    for (outcome, i, request) in crate::authority::world_requests(node) {
                        let command = text(request, "action");
                        // Registration and choice of executor belong to the authority
                        // check. A game-provided operation can have its own schema.
                        if !self.actions.contains_key(command) && schema::command(command).is_none() {
                            continue;
                        }
                        let mut params = request.get("parameters").cloned().unwrap_or_else(|| Value::map([]));
                        // OMEN passes literals unchanged except for the bound role's
                        // actor_id. Its exact identity is dynamic, its type is text.
                        let role = text(request, "actor");
                        if let Value::Map(m) = &mut params {
                            if !role.is_empty() {
                                m.insert("actor_id".into(), role.into());
                            }
                        }
                        for mut fault in self.faults(command, &params, Binding::Literal) {
                            let at = match outcome {
                                None => format!("start_effects/#{i}"),
                                Some(j) => format!("outcomes/#{j}/effects/#{i}"),
                            };
                            let path = format!("graphs/{}/nodes/{}/{at}", text(graph, "id"), text(node, "id"));
                            let severity = if fault.refused { Severity::Error } else { Severity::Warning };
                            fault.field = fault.field.replacen("params", "parameters", 1);
                            out.push(fault.at(&path, severity));
                        }
                    }
                }
            }
        }
    }
}

impl Fault {
    fn at(self, path: &str, severity: Severity) -> Diagnostic {
        Diagnostic { repair: self.repair, ..Diagnostic::new(severity, "editor", self.code, format!("{path}/{}", self.field), self.message) }
    }
}

#[cfg(test)]
mod tests {
    use super::closest;

    #[test]
    fn repairs_preserve_unicode_transposition_and_tie_order() {
        let names = ["café:bar", "café:bat"];
        for key in ["café:ba", "café:bra", "café:bag", "café:barr"] {
            assert_eq!(closest(key, names.into_iter()), Some("café:bar"));
        }
        assert_eq!(closest("café:boat", names.into_iter()), Some("café:bat"));
        assert_eq!(closest("café:dog", names.into_iter()), None);
        assert_eq!(closest(&"x".repeat(100_000), names.into_iter()), None);
    }
}
