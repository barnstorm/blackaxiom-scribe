//! A promotion rule is one definition, the host's (blackaxiom_host::PromotionRule): the data the session answers
//! "who becomes an actor" from. SCRIBE reads the project's promotions with it and checks their references, so a
//! mistake is reported at the rule's path as before.

use blackaxiom_host::session::{PromotionRule, WhenFull};
use nexus::{json, Value};

fn rule(body: &str) -> Value {
    json::parse(body).unwrap()
}

#[test]
fn a_rule_reads_as_declared_and_with_its_defaults() {
    let bare = PromotionRule::from_value(&rule(r#"{"id":"promotion:witness","label":"Whoever sees it","note":"for the author","event_type":"example:brawl","archetype":"archetype:resident"}"#)).unwrap();
    assert_eq!((bare.id.as_str(), bare.event_type.as_str(), bare.individual.as_str(), bare.archetype.as_str()), ("promotion:witness", "example:brawl", "$subject", "archetype:resident"));
    assert_eq!((bare.agent_prefix.as_deref(), bare.cap, bare.when_full), (None, 0, WhenFull::Refuse));
    assert!(bare.needs.is_empty() && bare.beliefs.is_empty() && bare.capabilities.is_empty() && bare.policies.is_empty(), "{bare:?}");
    let full = PromotionRule::from_value(&rule(
        r#"{"id":"promotion:stone","event_type":"corvasse:townsfolk_helped","individual":"helper","archetype":"archetype:townsperson",
            "agent_prefix":"agent","cap":3,"when_full":"retire_oldest","needs":{"hunger":400,"rest":"nought"},
            "capabilities":["c:fight"],"policies":["belief:individual:pell"],
            "beliefs":[{"subject":"{individual}","predicate":"helped","value":"{place}"},{"subject":"town:x","predicate":"raided"}]}"#,
    ))
    .unwrap();
    assert_eq!((full.agent_prefix.as_deref(), full.cap, full.when_full), (Some("agent"), 3, WhenFull::RetireOldest));
    // A need's level that is not a number is not a need level; a belief without a value is held as true.
    assert_eq!(full.needs.get("hunger"), Some(&400));
    assert!(full.needs.get("rest").is_none(), "{:?}", full.needs);
    assert_eq!(full.beliefs.len(), 2);
    assert_eq!(full.beliefs[1], ("town:x".to_string(), "raided".to_string(), Value::Bool(true)));
    assert_eq!((full.capabilities.len(), full.policies.len()), (1, 1));
    // The id a promoted actor gets, and who an event names.
    assert_eq!(full.agent_id("individual:pell"), "agent:pell");
    assert_eq!(bare.agent_id("individual:dee"), "individual:dee");
    // A negative cap is no cap; no when_full is refuse.
    assert_eq!(PromotionRule::from_value(&rule(r#"{"id":"p:x","event_type":"e:x","archetype":"a:x","cap":-2}"#)).unwrap().cap, 0);
}

/// Every mistake is reported at the rule's path with the words the reader gives, and the references as before.
#[test]
fn a_mistaken_rule_is_reported_at_its_path_as_before() {
    let base = json::parse(&std::fs::read_to_string("examples/alife/project.json").unwrap()).unwrap();
    let with = |promotions: &str| {
        let mut doc = base.clone();
        if let Value::Map(m) = &mut doc {
            m.insert("promotions".into(), json::parse(promotions).unwrap());
        }
        doc
    };
    let says = |doc: &Value, path: &str, part: &str| {
        let d = scribe::build(doc).diagnostics();
        d.iter().any(|x| x.path == path && x.message.contains(part)) || panic!("no {part:?} at {path:?}: {d:#?}")
    };
    let good = r#""event_type":"example:brawl","archetype":"archetype:resident""#;
    // The rule's own shape: an error from the runtime at the rule.
    assert!(says(&with(r#"[{"event_type":"example:brawl","archetype":"archetype:resident"}]"#), "promotions/", "a promotion needs an id"));
    assert!(scribe::build(&with(r#"[{"event_type":"example:brawl","archetype":"archetype:resident"}]"#)).diagnostics().iter().any(|x| x.path == "promotions/" && x.source == "runtime" && x.severity == scribe::world::Severity::Error));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x","archetype":"archetype:resident"}}]"#)), "promotions/promotion:x", "promotion promotion:x names no event type"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x","event_type":"example:brawl"}}]"#)), "promotions/promotion:x", "promotion promotion:x names no archetype"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x",{good},"beliefs":[{{"subject":"a"}}]}}]"#)), "promotions/promotion:x", "promotion promotion:x: a belief needs a predicate"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x",{good},"beliefs":[{{"predicate":"p"}}]}}]"#)), "promotions/promotion:x", "a belief needs a subject"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x",{good},"when_full":"evict"}}]"#)), "promotions/promotion:x", "when_full is refuse or retire_oldest, not \"evict\""));
    // Its references: the editor at the rule.
    assert!(says(&with(r#"[{"id":"promotion:x","event_type":"example:brawl","archetype":"archetype:nobody"}]"#), "promotions/promotion:x", "archetype \"archetype:nobody\" does not exist"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x","event_type":"example:noclub","archetype":"archetype:resident"}}]"#)), "promotions/promotion:x", "event type \"example:noclub\" is not declared"));
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x",{good},"needs":{{"hunger":4}}}}]"#)), "promotions/promotion:x", "starting level for \"hunger\", which is not a defined need"));
    // A rule twice is an error at the rule.
    assert!(says(&with(&format!(r#"[{{"id":"promotion:x",{good}}},{{"id":"promotion:x",{good}}}]"#)), "promotions/promotion:x", "is defined more than once"));
    // The example's own rule is sound.
    assert!(!scribe::build(&base).diagnostics().iter().any(|d| d.path.starts_with("promotions")), "{:?}", scribe::build(&base).diagnostics());
}
