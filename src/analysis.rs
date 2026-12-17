//! Standalone scenario runner, batch simulator, read-only debug adapter, replay verifier,
//! and counterfactual workbench (spec 19-23, S-10, S-12, S-20..S-26).

use crate::compiler::PortablePackage;
use nexus::{Observer, Result, Tick, Value};
use omen::domain::{CandidateExplanation, DomainConfig, OmenDomain, ReachabilityReport, SelectionExplanation};
use omen::provider::{ReferenceNarrativeWorld, WorldView};
use omen::state::InstanceStatus;
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub enum ScenarioInput {
    EmitEvent { tick: Tick, event_type: String, payload: Value },
    SetFact { tick: Tick, key: String, value: Value },
    SetAvailable { tick: Tick, entity_id: String, available: bool },
    SetRelationship { tick: Tick, src: String, dst: String, dim: String, value: i64 },
    AckAllDisclosures { tick: Tick },
    CompleteWorldRequests { tick: Tick, status: String },
}

#[derive(Clone, Debug)]
pub enum ScenarioAssertion {
    GraphResolved,
    ObligationDisposed { obligation_def_id: String },
    BindingIs { role_id: String, entity_id: String },
    HasAssertion { proposition: String },
    NoDuplicateRequest,
}

#[derive(Clone, Debug)]
pub struct ScenarioSpec {
    pub id: String,
    pub seed: u64,
    pub graph_id: String,
    pub context: BTreeMap<nexus::Text, Value>,
    pub initial_entities: Vec<(String, String, bool)>,
    pub initial_facts: Vec<(String, Value)>,
    pub initial_beliefs: Vec<(String, String, bool)>,
    pub initial_relationships: Vec<(String, String, String, i64)>,
    pub inputs: Vec<ScenarioInput>,
    pub assertions: Vec<ScenarioAssertion>,
    pub max_ticks: Tick,
    pub work_budget: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScenarioOutcome {
    Passed,
    AssertionFailed,
    RuntimeFailed,
    Incomplete,
}

#[derive(Clone, Debug)]
pub struct ScenarioReport {
    pub scenario_id: String,
    pub seed: u64,
    pub outcome: ScenarioOutcome,
    pub state_hash: String,
    pub final_tick: Tick,
    pub failures: Vec<String>,
}

/// Executes a declarative test scenario against a compiled `PortablePackage` using OMEN directly (spec 20, S-17, S-24).
pub fn run_scenario(pkg: &PortablePackage, spec: &ScenarioSpec) -> ScenarioReport {
    let pack = match pkg.lower_to_omen() {
        Ok(p) => p,
        Err(e) => {
            return ScenarioReport {
                scenario_id: spec.id.clone(),
                seed: spec.seed,
                outcome: ScenarioOutcome::RuntimeFailed,
                state_hash: String::new(),
                final_tick: 0,
                failures: vec![e.message],
            };
        }
    };
    let mut world = ReferenceNarrativeWorld::new("scenario_world");
    for (id, ty, avail) in &spec.initial_entities {
        world.add_entity(id, ty, *avail);
    }
    for (k, v) in &spec.initial_facts {
        world.set_fact(k, v.clone());
    }
    for (obs, fact, knows) in &spec.initial_beliefs {
        world.set_belief(obs, fact, *knows);
    }
    for (src, dst, dim, val) in &spec.initial_relationships {
        world.set_relationship(src, dst, dim, *val);
    }

    let mut dom = match OmenDomain::create_domain(
        DomainConfig::new("scribe_scenario", "scenario_world", spec.seed),
        pack,
        &world.capabilities(),
    ) {
        Ok(d) => d,
        Err(e) => {
            return ScenarioReport {
                scenario_id: spec.id.clone(),
                seed: spec.seed,
                outcome: ScenarioOutcome::RuntimeFailed,
                state_hash: String::new(),
                final_tick: 0,
                failures: vec![e.message],
            };
        }
    };
    let inst_id = match dom.instantiate_graph(&spec.graph_id, spec.context.clone(), "scen:inst") {
        Ok(id) => id,
        Err(e) => {
            return ScenarioReport {
                scenario_id: spec.id.clone(),
                seed: spec.seed,
                outcome: ScenarioOutcome::RuntimeFailed,
                state_hash: String::new(),
                final_tick: 0,
                failures: vec![e.message],
            };
        }
    };

    let mut cmd_seq = 1u64;
    let mut hit_work_limit = false;

    for t in 0..=spec.max_ticks {
        world.tick = t;
        for inp in &spec.inputs {
            match inp {
                ScenarioInput::EmitEvent { tick, event_type, payload } if *tick == t => {
                    world.emit_event(event_type, payload.clone());
                }
                ScenarioInput::SetFact { tick, key, value } if *tick == t => {
                    world.set_fact(key, value.clone());
                }
                ScenarioInput::SetAvailable { tick, entity_id, available } if *tick == t => {
                    world.set_available(entity_id, *available);
                }
                ScenarioInput::SetRelationship { tick, src, dst, dim, value } if *tick == t => {
                    world.set_relationship(src, dst, dim, *value);
                }
                ScenarioInput::CompleteWorldRequests { tick, status } if *tick == t => {
                    for req in dom.read_pending_requests(Some("world")) {
                        cmd_seq += 1;
                        let _ = dom.submit_input(
                            &format!("scen:res:{cmd_seq}"),
                            "core:record_task_result",
                            None,
                            Value::map([("request_id", req.request_id.as_str().into()), ("status", status.as_str().into())]),
                        );
                    }
                }
                ScenarioInput::AckAllDisclosures { tick } if *tick == t => {
                    for req in dom.read_pending_requests(Some("disclosure")) {
                        cmd_seq += 1;
                        let _ = dom.submit_input(
                            &format!("scen:ack:{cmd_seq}"),
                            "core:acknowledge_disclosure",
                            None,
                            Value::map([("request_id", req.request_id.as_str().into())]),
                        );
                    }
                }
                _ => {}
            }
        }
        match dom.process_epoch(&world, spec.work_budget) {
            Ok(ep) => {
                if ep.work_limit_reached {
                    hit_work_limit = true;
                }
            }
            Err(e) => {
                return ScenarioReport {
                    scenario_id: spec.id.clone(),
                    seed: spec.seed,
                    outcome: ScenarioOutcome::RuntimeFailed,
                    state_hash: dom.state_hash(),
                    final_tick: t,
                    failures: vec![e.message],
                };
            }
        }
    }

    if spec.work_budget == 0 || hit_work_limit {
        return ScenarioReport {
            scenario_id: spec.id.clone(),
            seed: spec.seed,
            outcome: ScenarioOutcome::Incomplete,
            state_hash: dom.state_hash(),
            final_tick: world.tick,
            failures: vec!["work budget exhausted before completion".into()],
        };
    }

    let inst = &dom.instances[&inst_id];
    let mut failures = Vec::new();
    for a in &spec.assertions {
        match a {
            ScenarioAssertion::GraphResolved => {
                if inst.status != InstanceStatus::Resolved {
                    failures.push(format!("expected graph resolved, got {}", inst.status.as_str()));
                }
            }
            ScenarioAssertion::ObligationDisposed { obligation_def_id } => {
                let ok = inst
                    .obligations
                    .values()
                    .any(|o| o.definition_id == *obligation_def_id && o.status.is_terminal());
                if !ok {
                    failures.push(format!("obligation {obligation_def_id} is not disposed"));
                }
            }
            ScenarioAssertion::BindingIs { role_id, entity_id } => {
                let ok = inst.bindings.get(role_id).map_or(false, |b| b.entities.contains(entity_id));
                if !ok {
                    failures.push(format!("role {role_id} is not bound to {entity_id}"));
                }
            }
            ScenarioAssertion::HasAssertion { proposition } => {
                let ok = inst.assertions.values().any(|a| a.proposition == *proposition && a.active);
                if !ok {
                    failures.push(format!("missing active assertion {proposition}"));
                }
            }
            ScenarioAssertion::NoDuplicateRequest => {
                let mut seen = std::collections::BTreeSet::new();
                for r in dom.outbox.values() {
                    if !seen.insert(&r.request_id) {
                        failures.push(format!("duplicate request {}", r.request_id));
                    }
                }
            }
        }
    }
    let outcome = if failures.is_empty() { ScenarioOutcome::Passed } else { ScenarioOutcome::AssertionFailed };
    ScenarioReport {
        scenario_id: spec.id.clone(),
        seed: spec.seed,
        outcome,
        state_hash: dom.state_hash(),
        final_tick: world.tick,
        failures,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BatchReport {
    pub total: usize,
    pub passed: usize,
    pub failed: usize,
    pub incomplete: usize,
    pub runs: Vec<(u64, ScenarioOutcome, String)>,
}

/// Batch simulation across a seed range keeping passed, failed, and incomplete distinct (spec 23, S-24).
pub fn run_batch(pkg: &PortablePackage, template: &ScenarioSpec, seeds: &[u64]) -> BatchReport {
    let mut passed = 0;
    let mut failed = 0;
    let mut incomplete = 0;
    let mut runs = Vec::new();
    for &seed in seeds {
        let mut s = template.clone();
        s.seed = seed;
        let rep = run_scenario(pkg, &s);
        match rep.outcome {
            ScenarioOutcome::Passed => passed += 1,
            ScenarioOutcome::Incomplete => incomplete += 1,
            ScenarioOutcome::AssertionFailed | ScenarioOutcome::RuntimeFailed => failed += 1,
        }
        runs.push((seed, rep.outcome, rep.state_hash));
    }
    BatchReport { total: seeds.len(), passed, failed, incomplete, runs }
}

/// Read-only debug & inspection adapter over an `OmenDomain` (spec 21, 22, S-20..S-23, S-26).
pub struct DebugAdapter;

impl DebugAdapter {
    /// Read-only candidate explanation at the current frontier (S-20, S-21).
    pub fn explain_candidate(dom: &OmenDomain, instance_id: &str, node_id: &str, world: &dyn WorldView) -> Result<CandidateExplanation> {
        dom.explain_candidate(instance_id, node_id, world)
    }

    pub fn explain_selection<'a>(dom: &'a OmenDomain, occurrence_id: &str) -> Option<&'a SelectionExplanation> {
        dom.explain_selection(occurrence_id)
    }

    /// Observer-scoped timeline export: redacts events outside `observer`'s visibility grant (S-26).
    pub fn export_timeline(dom: &OmenDomain, observer: &Observer) -> Result<Vec<Value>> {
        let evs = dom.read_history(0, 10_000, observer)?;
        Ok(evs
            .into_iter()
            .map(|e| {
                Value::map([
                    ("event_id", e.event_id.as_str().into()),
                    ("sequence", (e.sequence as i64).into()),
                    ("tick", e.tick.into()),
                    ("type", e.event_type.as_str().into()),
                    ("instance_id", e.instance_id.as_str().into()),
                ])
            })
            .collect())
    }

    /// Runs an isolated counterfactual branch without mutating `baseline` or dispatching live requests (S-23).
    pub fn counterfactual_compare(
        baseline: &OmenDomain,
        world: &dyn WorldView,
        mutate_branch: impl FnOnce(&mut OmenDomain),
    ) -> Result<(String, String)> {
        let base_hash = baseline.state_hash();
        let mut branch = baseline.counterfactual_branch();
        mutate_branch(&mut branch);
        branch.process_epoch(world, 32)?;
        Ok((base_hash, branch.state_hash()))
    }

    /// Bounded structural reachability analysis (spec 19, S-25).
    pub fn analyze_reachability(pkg: &PortablePackage, graph_id: &str, target_node: &str, max_states: usize) -> Result<ReachabilityReport> {
        let pack = pkg.lower_to_omen()?;
        let g = pack
            .graphs
            .get(graph_id)
            .ok_or_else(|| nexus::NexusError::new(nexus::ErrorCode::UnknownReference, format!("unknown graph {graph_id}")))?;
        Ok(OmenDomain::analyze_reachability(g, target_node, max_states))
    }
}
