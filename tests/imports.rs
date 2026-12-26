//! Reusable content composition (BA-CAR-001 SC-05; SCRIBE 4, 16; NEXUS 15; guidance AA-011, AA-022, AA-027).
//!
//! A project names the packages it imports in `imports` (package id, the exact version it requires, and the folder
//! inside the project that holds the package's export). The packages and their dependencies are resolved by NEXUS's
//! `ContentRegistry`; the imported symbol files are merged by NEXUS's `Vocabulary::add_file`; an imported definition
//! keeps its owner, its version and its hash. `scribe export` writes the locked set: the packages of the engines the
//! project uses, one symbol file, the project's NEXUS manifest and the lock of its dependencies.
//!
//! The fixture: `shared:base` (a unit, an entity type, a resource), `shared:harvest` and `shared:market`, which both
//! import it, and `local:farm`, which imports those two and uses what all three define in its world, its actors and
//! its narrative.

use nexus::{json, ContentManifest, ContentRegistry, SymbolKind, Value, Vocabulary};
use scribe::imports::{LOCK_FILE, MANIFEST_FILE};
use scribe::workspace::{list, text};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("scribe-imports-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn parse(s: &str) -> Value {
    json::parse(s).unwrap()
}

fn read(path: &Path) -> Value {
    parse(&std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display())))
}

fn set(v: &mut Value, path: &[&str], to: Value) {
    let Some((head, rest)) = path.split_first() else {
        *v = to;
        return;
    };
    match v {
        Value::Map(m) => set(m.entry(head.into()).or_insert(Value::Null), rest, to),
        Value::List(l) => set(&mut l[head.parse::<usize>().unwrap()], rest, to),
        other => panic!("cannot descend into {other:?} at {head}"),
    }
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

fn write_project(dir: &Path, doc: &Value) {
    std::fs::create_dir_all(dir).unwrap();
    std::fs::write(dir.join("project.json"), scribe::workspace::pretty(doc)).unwrap();
}

/// The `scribe` binary, run: `(exit code, stdout, stderr)`.
fn scribe_cli(args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).to_string(), String::from_utf8_lossy(&out.stderr).to_string())
}

/// The names of the files in a folder, in order.
fn files_in(dir: &Path) -> Vec<String> {
    let mut n: Vec<String> = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("{}: {e}", dir.display())).map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
    n.sort();
    n
}

/// A package that only defines shared symbols: no engine module is turned on.
fn symbols_only(id: &str, version: &str, world_id: &str, body: &str) -> Value {
    parse(&format!(
        r#"{{"format": "scribe.project", "format_version": 1,
            "project": {{"id": "{id}", "version": "{version}", "label": "{id}", "world_id": "{world_id}", "seed": 1, "profile": "minimal"}},
            "modules": {{"world": false, "narrative": false, "actors": false}},
            {body}}}"#
    ))
}

fn base(version: &str) -> Value {
    symbols_only(
        "shared:base",
        version,
        "base",
        r#""units": [{"id": "sack", "label": "Sack"}],
           "entity_types": [{"id": "shared:holder", "label": "Holder", "holds_resources": true,
                             "attributes": [{"key": "capacity", "type": "int", "unit": "sack"}]}],
           "resources": [{"id": "shared:grain", "label": "Grain", "unit": "sack", "precision": 1, "allow_debt": false, "max_per_account": null}]"#,
    )
}

const IMPORT_BASE: &str = r#""imports": [{"package": "shared:base", "version": "1.0.0", "path": "packages/base"}],"#;

fn harvest() -> Value {
    symbols_only(
        "shared:harvest",
        "1.0.0",
        "harvest",
        &format!(
            r#"{IMPORT_BASE}
           "event_types": [{{"id": "harvest:gathered", "label": "Gathered",
                            "fields": [{{"name": "account", "kind": "account"}}, {{"name": "amount", "kind": "integer"}}]}}],
           "capabilities": [{{"id": "harvesting", "label": "Harvesting"}}],
           "predicates": [{{"id": "stocked", "label": "Stocked", "type": "bool", "subject": "shared:holder"}}]"#
        ),
    )
}

fn market() -> Value {
    symbols_only(
        "shared:market",
        "1.0.0",
        "market",
        &format!(
            r#"{IMPORT_BASE}
           "entity_types": [{{"id": "market:stall", "label": "Stall", "holds_resources": true, "attributes": []}}],
           "relationship_kinds": [{{"id": "market:supplies", "label": "supplies", "from": "shared:holder", "to": "market:stall"}}],
           "event_types": [{{"id": "market:sold", "label": "Sold", "fields": [{{"name": "account", "kind": "account"}}]}}]"#
        ),
    )
}

/// The importing project: its world, its actors and its narrative each use what the imported packages define, and it
/// defines none of it again.
fn farm() -> Value {
    parse(
        r#"{
  "format": "scribe.project", "format_version": 1,
  "project": {"id": "local:farm", "version": "0.3.0", "label": "Farm", "world_id": "farm", "seed": 1, "profile": "minimal"},
  "modules": {"world": true, "narrative": true, "actors": true},
  "imports": [
    {"package": "shared:harvest", "version": "1.0.0", "path": "packages/harvest"},
    {"package": "shared:market", "version": "1.0.0", "path": "packages/market"}
  ],
  "entity_types": [], "relationship_kinds": [], "resources": [],
  "event_types": [{"id": "local:tallied", "label": "Tallied", "fields": []}],
  "entities": [
    {"id": "farm:north", "type": "shared:holder", "attrs": {"capacity": 40}, "balances": {"shared:grain": 5}},
    {"id": "stall:one", "type": "market:stall", "attrs": {}, "balances": {}}
  ],
  "relationships": [{"id": "rel:north_one", "kind": "market:supplies", "from": "farm:north", "to": "stall:one"}],
  "rules": [
    {"id": "local:sell_what_is_gathered", "label": "Sell what is gathered", "trigger": "harvest:gathered", "priority": 100,
     "effects": [
       {"type": "core:transfer", "args": {"from": "account:farm:north", "to": "account:stall:one", "resource": "shared:grain", "quantity": 2}},
       {"type": "core:emit", "args": {"event_type": "market:sold", "payload": {"map": {"account": {"lit": "account:stall:one"}}}}}]}
  ],
  "checks": [], "scenarios": [],
  "graphs": [
    {"id": "local:sale", "label": "A sale is noticed", "version": 1, "arcs": ["a"], "obligations": [],
     "nodes": [
       {"id": "local:sale_noticed", "label": "Sale noticed", "arc_id": "a", "kind": "observe", "policy": "observational", "priority": 10,
        "eligibility": {"op": "event_occurred", "event_type": "market:sold"},
        "outcomes": [{"id": "noticed", "order": 1,
          "effects": [{"type": "establish_assertion", "proposition": "local:sale_seen", "perspective": "operations"}]}]}
     ],
     "edges": []}
  ],
  "trials": [],
  "needs": [],
  "goals": [{"id": "goal:keep_stocked", "label": "Keep stocked", "wants": {"farm:north.stocked": true}, "urgency": 100}],
  "actions": [
    {"id": "action:gather", "label": "Gather", "requires": {"farm:north.stocked": false}, "produces": {"farm:north.stocked": true},
     "capabilities": ["harvesting"],
     "performs": {"command": "core:emit", "params": {"event_type": "harvest:gathered", "payload": {"account": "$account", "amount": 2}}}}
  ],
  "archetypes": [{"id": "archetype:farmer", "label": "Farmer", "entity_type": "shared:holder", "capabilities": ["harvesting"]}],
  "actors": [{"id": "agent:farmer", "archetype": "archetype:farmer", "entity": "farm:north", "knows": {"farm:north.stocked": false}}],
  "actor_runs": []
}"#,
    )
}

/// Exports `doc` from `dir` and returns its `dist` folder.
fn exported(dir: &Path, doc: &Value) -> PathBuf {
    write_project(dir, doc);
    let b = scribe::build_in(Some(dir), doc);
    assert_eq!(b.errors(), 0, "{}: {:?}", dir.display(), b.diagnostics());
    assert!(b.unresolved.is_empty(), "{}: {:?}", dir.display(), b.unresolved);
    scribe::export(dir, doc).unwrap_or_else(|e| panic!("{}: {e}", dir.display()));
    dir.join("dist")
}

/// The three shared packages exported under `root`, each importing what it uses: `(base, harvest, market)` dist folders.
fn shared_packages(root: &Path) -> (PathBuf, PathBuf, PathBuf) {
    let base_dist = exported(&root.join("base"), &base("1.0.0"));
    copy_dir(&base_dist, &root.join("harvest/packages/base"));
    let harvest_dist = exported(&root.join("harvest"), &harvest());
    copy_dir(&base_dist, &root.join("market/packages/base"));
    let market_dist = exported(&root.join("market"), &market());
    (base_dist, harvest_dist, market_dist)
}

/// The farm project under `root/farm` with its two imports in place.
fn farm_project(root: &Path) -> PathBuf {
    let (_, harvest_dist, market_dist) = shared_packages(root);
    let dir = root.join("farm");
    copy_dir(&harvest_dist, &dir.join("packages/harvest"));
    copy_dir(&market_dist, &dir.join("packages/market"));
    write_project(&dir, &farm());
    dir
}

fn manifest_of(folder: &Path) -> ContentManifest {
    ContentManifest::from_value(&read(&folder.join(MANIFEST_FILE))).unwrap()
}

fn finding<'a>(b: &'a scribe::Build, code: &str) -> &'a Value {
    b.imports.findings.iter().find(|f| text(f, "code") == code).unwrap_or_else(|| panic!("no {code} finding in {:?}", b.imports.findings))
}

fn has_error_at(b: &scribe::Build, path: &str) -> bool {
    b.diagnostics().iter().any(|d| d.severity == scribe::world::Severity::Error && d.path == path)
}

/// Every definition file a manifest names, read from its folder.
fn definitions(folder: &Path, m: &ContentManifest) -> BTreeMap<nexus::Text, Value> {
    m.definitions.keys().map(|p| (p.into(), read(&folder.join(p)))).collect()
}

// ----------------------------------------------------------------------------------------------------- SC-05.T1

/// SC-05.T1: "A project imports two compatible packages with shared dependencies and exports a valid locked package
/// set."
#[test]
fn a_project_imports_two_packages_with_shared_dependencies_and_exports_a_locked_set() {
    let root = temp_dir("t1");
    let dir = farm_project(&root);
    let doc = farm();
    let b = scribe::build_in(Some(&dir), &doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert!(b.unresolved.is_empty(), "every name the three engines use resolves: {:?}", b.unresolved);
    assert!(b.imports.findings.is_empty(), "{:?}", b.imports.findings);
    // NEXUS's registry resolved the set: the shared dependency once, before the two packages that need it.
    let order: Vec<&str> = b.imports.packages.iter().map(|m| m.pack_id.as_str()).collect();
    assert_eq!(order, ["shared:base", "shared:harvest", "shared:market"]);

    let files = scribe::export(&dir, &doc).unwrap();
    let dist = dir.join("dist");
    for f in ["farm.edictpack.json", "farm.symbols.json", "farm.cngpack.json", "farm.animuspack.json", MANIFEST_FILE, LOCK_FILE] {
        assert!(files.iter().any(|p| p.ends_with(f)) && dist.join(f).exists(), "{f} is written: {files:?}");
    }

    // The lock has the one name SCRIBE 4 gives it ("Pin dependency versions and hashes in `cng.lock`"; the project
    // tree lists `cng.lock` beside the project's document), in the export and beside the project.
    assert_eq!(LOCK_FILE, "cng.lock");
    assert!(dist.join("cng.lock").exists() && dir.join("cng.lock").exists(), "the lock is cng.lock");
    assert!(!dist.join("blackaxiom.lock.json").exists() && !dir.join("blackaxiom.lock.json").exists(), "no lock under a second name");

    // The lock: each dependency pinned by version and content hash, as its own manifest states them.
    let lock = read(&dist.join(LOCK_FILE));
    assert_eq!(text(&lock, "format"), "blackaxiom.lock");
    let pinned: Vec<(String, String, String)> = list(&lock, "packages").iter().map(|p| (text(p, "pack_id").into(), text(p, "version").into(), text(p, "content_hash").into())).collect();
    let stated = |folder: &str| {
        let m = manifest_of(&root.join(folder).join("dist"));
        (m.pack_id.clone(), m.version.clone(), m.content_hash.clone())
    };
    assert_eq!(pinned, vec![stated("base"), stated("harvest"), stated("market")]);
    assert_eq!(read(&dir.join(LOCK_FILE)), lock, "the project keeps the same lock beside its document");

    // The set is valid by NEXUS alone: the locked packages and the project's manifest resolve, the lock hash is the
    // registry's, and every definition file is the one the manifest pins.
    let manifest = manifest_of(&dist);
    assert_eq!((manifest.pack_id.as_str(), manifest.version.as_str()), ("local:farm", "0.3.0"));
    let wanted: BTreeMap<String, String> = [("shared:harvest", "1.0.0"), ("shared:market", "1.0.0")].iter().map(|(k, v)| (k.to_string(), v.to_string())).collect();
    assert_eq!(manifest.dependencies, wanted);
    for section in ["edict", "animus", "omen", "nexus"] {
        assert!(manifest.engine_sections.contains_key(section), "an engine section for {section}: {:?}", manifest.engine_sections.keys());
    }
    let mut deps = ContentRegistry::new();
    for p in list(&lock, "packages") {
        deps.add(ContentManifest::from_value(p).unwrap()).unwrap();
    }
    assert_eq!(deps.lockfile_hash().unwrap(), text(&lock, "lockfile_hash"), "the lock hash is NEXUS's over the locked packages");
    let mut set = deps.clone();
    set.add(manifest.clone()).unwrap();
    let resolved: Vec<String> = set.resolve().unwrap().iter().map(|m| m.pack_id.clone()).collect();
    assert_eq!(resolved, ["shared:base", "shared:harvest", "shared:market", "local:farm"]);
    set.validate_definitions("local:farm", &definitions(&dist, &manifest)).unwrap();
    assert!(manifest.definitions.len() >= 4, "{:?}", manifest.definitions);

    // One symbol file, each name once, each imported definition under its owner, version and hash.
    let symbols = read(&dist.join("farm.symbols.json"));
    let mut vocab = Vocabulary::new();
    vocab.add_file(&symbols).unwrap();
    let mut names: Vec<(String, String)> = list(&symbols, "symbols").iter().map(|s| (text(s, "kind").into(), text(s, "id").into())).collect();
    let count = names.len();
    names.sort();
    names.dedup();
    assert_eq!(names.len(), count, "no symbol identity is written twice");
    let mut owners = Vocabulary::new();
    owners.add_file(&read(&root.join("base/dist/base.symbols.json"))).unwrap();
    let grain = vocab.get(SymbolKind::Resource, "shared:grain").expect("the shared dependency's resource");
    let own = owners.get(SymbolKind::Resource, "shared:grain").unwrap();
    assert_eq!((grain.owner.as_str(), grain.version.as_str(), &grain.hash), ("shared:base", "1.0.0", &own.hash));
    assert_eq!(vocab.get(SymbolKind::Event, "harvest:gathered").map(|s| s.owner.as_str()), Some("shared:harvest"));
    assert_eq!(vocab.get(SymbolKind::Relationship, "market:supplies").map(|s| s.owner.as_str()), Some("shared:market"));
    assert_eq!(vocab.get(SymbolKind::Event, "local:tallied").map(|s| s.owner.as_str()), Some("local:farm"));
    let imported: Vec<&str> = vocab.imported("local:farm").map(|s| s.id.as_str()).collect();
    for id in ["shared:holder", "shared:grain", "sack", "capacity", "harvest:gathered", "harvesting", "stocked", "market:stall", "market:supplies", "market:sold"] {
        assert!(imported.contains(&id), "{id} is imported, not local: {imported:?}");
    }
    // The studio tells an imported definition from a local one (AA-022).
    let index = scribe::symbols::index(&b.composed);
    let defined = |id: &str| list(&index, "defined").iter().find(|d| text(d, "id") == id).cloned().unwrap_or_else(|| panic!("{id} is not in the index"));
    assert_eq!(defined("shared:grain").get("owner"), Some(&"shared:base".into()));
    assert_eq!(defined("shared:grain").get("imported"), Some(&Value::Bool(true)));
    assert_eq!(defined("local:tallied").get("imported"), Some(&Value::Bool(false)));

    // The world package holds what the imported definitions say exists: EDICT alone gives the farm its grain.
    let world = edict::WorldPackage::from_value(&read(&dist.join("farm.edictpack.json"))).unwrap().instantiate(false).unwrap();
    assert_eq!(world.state().balance("account:farm:north", "shared:grain"), 5);

    // The same through the command line, which is how a project is built without the studio: `scribe validate`,
    // `scribe export` and `scribe lock` on the same document and import folders in another place give the same
    // package hashes, the same files byte for byte, and the same lock.
    let cli = root.join("cli/farm");
    copy_dir(&dir.join("packages"), &cli.join("packages"));
    std::fs::copy(dir.join("project.json"), cli.join("project.json")).unwrap();
    let at = cli.to_str().unwrap();
    let (code, out, err) = scribe_cli(&["validate", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(out.lines().any(|l| l == format!("world valid, package {}", b.world.as_ref().unwrap().package.as_ref().unwrap().package_hash())), "{out}");
    assert!(out.lines().any(|l| l == format!("narrative valid, package {}", b.narrative.as_ref().unwrap().package.as_ref().unwrap().package_hash)), "{out}");
    assert!(out.lines().any(|l| l == format!("actors valid, package {}", b.actors.as_ref().unwrap().package.as_ref().unwrap().package_hash())), "{out}");
    assert!(!out.lines().any(|l| l.starts_with("error")), "{out}");
    assert!(!cli.join("dist").exists() && !cli.join(LOCK_FILE).exists(), "validating writes nothing");
    let (code, out, err) = scribe_cli(&["export", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    let written = files_in(&dist);
    assert!(written.len() >= 7, "{written:?}");
    assert_eq!(files_in(&cli.join("dist")), written);
    for f in &written {
        assert!(out.lines().any(|l| l.starts_with("wrote ") && l.ends_with(f.as_str())), "{f} is reported: {out}");
        assert_eq!(std::fs::read(cli.join("dist").join(f)).unwrap(), std::fs::read(dist.join(f)).unwrap(), "{f} is the file the library wrote");
    }
    assert_eq!(read(&cli.join(LOCK_FILE)), lock, "the command line pins the project to the same lock");
    let (code, out, err) = scribe_cli(&["lock", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(out.lines().collect::<Vec<_>>(), [format!("locked 3 package(s), lock {}", text(&lock, "lockfile_hash")).as_str()], "nothing changed under the lock: {out}");
    assert_eq!(read(&cli.join(LOCK_FILE)), lock);
    let _ = std::fs::remove_dir_all(&root);
}

// ----------------------------------------------------------------------------------------------------- SC-05.T2

/// SC-05.T2: "Missing dependencies, incompatible versions and conflicting definitions produce diagnostics without
/// silent replacement."
#[test]
fn missing_incompatible_and_conflicting_imports_produce_diagnostics_without_replacement() {
    let root = temp_dir("t2");
    let dir = farm_project(&root);
    let good = farm();
    let refused = |doc: &Value, why: &str| {
        let err = scribe::export(&dir, doc).err().unwrap_or_else(|| panic!("{why}: the export is refused"));
        assert!(!dir.join("dist").exists(), "{why}: nothing is written ({err})");
        let b = scribe::build_in(Some(&dir), doc);
        assert!(scribe::bundle::export(&b, doc, None).is_err(), "{why}: no bundle either");
    };

    // A missing dependency: the harvest package is there, the lock that carries its dependency is not, and nothing
    // else supplies shared:base.
    let lock_path = dir.join("packages/harvest").join(LOCK_FILE);
    let kept = std::fs::read_to_string(&lock_path).unwrap();
    std::fs::remove_file(&lock_path).unwrap();
    let mut only_harvest = good.clone();
    set(&mut only_harvest, &["imports"], parse(r#"[{"package": "shared:harvest", "version": "1.0.0", "path": "packages/harvest"}]"#));
    let b = scribe::build_in(Some(&dir), &only_harvest);
    let f = finding(&b, "MISSING_DEPENDENCY");
    assert_eq!((text(f, "package"), text(f, "requires")), ("shared:harvest", "shared:base"), "{f:?}");
    assert!(has_error_at(&b, "imports/shared:harvest"), "{:?}", b.diagnostics());
    refused(&only_harvest, "a missing dependency");
    std::fs::write(&lock_path, kept).unwrap();
    // A package whose folder is not there is missing too.
    let mut nowhere = good.clone();
    set(&mut nowhere, &["imports", "1", "path"], "packages/nowhere".into());
    let b = scribe::build_in(Some(&dir), &nowhere);
    assert_eq!(text(finding(&b, "MISSING_PACKAGE"), "package"), "shared:market");
    assert!(has_error_at(&b, "imports/shared:market"));
    refused(&nowhere, "a missing package");

    // An incompatible version: the project requires 2.0.0 of a package whose folder holds 1.0.0.
    let mut wants_two = good.clone();
    set(&mut wants_two, &["imports", "0", "version"], "2.0.0".into());
    let b = scribe::build_in(Some(&dir), &wants_two);
    let f = finding(&b, "INCOMPATIBLE_VERSION");
    assert_eq!((text(f, "package"), text(f, "requires"), text(f, "required_version"), text(f, "found_version")), ("local:farm", "shared:harvest", "2.0.0", "1.0.0"), "{f:?}");
    assert!(has_error_at(&b, "imports/shared:harvest"));
    refused(&wants_two, "an incompatible version");

    // Two packages built against two versions of the shared dependency: both are named, neither is chosen.
    let other = temp_dir("t2-other");
    let base_two = exported(&other.join("base"), &{
        let mut d = base("1.1.0");
        set(&mut d, &["resources", "0", "precision"], 10.into());
        d
    });
    copy_dir(&base_two, &other.join("market/packages/base"));
    let market_two = exported(&other.join("market"), &{
        let mut d = market();
        set(&mut d, &["imports", "0", "version"], "1.1.0".into());
        d
    });
    let market_kept = root.join("market-kept");
    copy_dir(&dir.join("packages/market"), &market_kept);
    std::fs::remove_dir_all(dir.join("packages/market")).unwrap();
    copy_dir(&market_two, &dir.join("packages/market"));
    let b = scribe::build_in(Some(&dir), &good);
    let f = finding(&b, "CONFLICTING_PACKAGE");
    let (one, two) = (manifest_of(&root.join("base/dist")), manifest_of(&base_two));
    assert_eq!(text(f, "package"), "shared:base", "{f:?}");
    assert_eq!((text(f, "known_version"), text(f, "known_hash"), text(f, "known_from")), ("1.0.0", one.content_hash.as_str(), "shared:harvest"), "{f:?}");
    assert_eq!((text(f, "offered_version"), text(f, "offered_hash"), text(f, "offered_from")), ("1.1.0", two.content_hash.as_str(), "shared:market"), "{f:?}");
    let f = finding(&b, "INCOMPATIBLE_VERSION");
    assert_eq!((text(f, "package"), text(f, "requires"), text(f, "required_version"), text(f, "found_version")), ("shared:market", "shared:base", "1.1.0", "1.0.0"), "{f:?}");
    // The symbol the two copies disagree on is named with both owners' versions and hashes, and the first stays.
    let f = finding(&b, "CONFLICTING_DEFINITION");
    assert_eq!((text(f, "kind"), text(f, "id")), ("resource", "shared:grain"), "{f:?}");
    assert_eq!((text(f, "known_owner"), text(f, "known_version"), text(f, "offered_owner"), text(f, "offered_version")), ("shared:base", "1.0.0", "shared:base", "1.1.0"), "{f:?}");
    assert!(!text(f, "known_hash").is_empty() && text(f, "known_hash") != text(f, "offered_hash"), "{f:?}");
    let kept_grain = b.imports.vocabulary.get(SymbolKind::Resource, "shared:grain").unwrap();
    assert_eq!((kept_grain.version.as_str(), kept_grain.hash.as_str()), ("1.0.0", text(f, "known_hash")), "nothing is replaced");
    refused(&good, "two versions of one dependency");
    std::fs::remove_dir_all(dir.join("packages/market")).unwrap();
    copy_dir(&market_kept, &dir.join("packages/market"));

    // A conflicting definition: the project defines a name an imported package owns, differently.
    let mut redefines = good.clone();
    set(&mut redefines, &["resources"], parse(r#"[{"id": "shared:grain", "label": "Grain", "unit": "sack", "precision": 100, "allow_debt": true, "max_per_account": null}]"#));
    let b = scribe::build_in(Some(&dir), &redefines);
    let f = finding(&b, "CONFLICTING_DEFINITION");
    assert_eq!((text(f, "kind"), text(f, "id"), text(f, "known_owner"), text(f, "known_version"), text(f, "offered_owner"), text(f, "offered_version")), ("resource", "shared:grain", "shared:base", "1.0.0", "local:farm", "0.3.0"), "{f:?}");
    assert!(has_error_at(&b, "resources/shared:grain"), "reported at the place that defines it again: {:?}", b.diagnostics());
    let written = list(&b.symbols, "symbols").iter().find(|s| text(s, "id") == "shared:grain").cloned().unwrap();
    assert_eq!((text(&written, "owner"), text(&written, "hash")), ("shared:base", text(f, "known_hash")), "the imported definition is not replaced");
    refused(&redefines, "a conflicting definition");

    // An import folder whose content is not what its manifest pins is refused as it stands.
    let sym_path = dir.join("packages/market/market.symbols.json");
    let sym = std::fs::read_to_string(&sym_path).unwrap();
    std::fs::write(&sym_path, sym.replace("\"Sold\"", "\"Sold on\"")).unwrap();
    let b = scribe::build_in(Some(&dir), &good);
    assert_eq!(text(finding(&b, "CONTENT_MISMATCH"), "package"), "shared:market");
    refused(&good, "a changed import");
    std::fs::write(&sym_path, sym).unwrap();

    // With everything back in place the same project exports, and the lock it wrote then holds the next build to it:
    // a dependency that changes under the lock is named with both hashes and nothing is exported over it.
    scribe::export(&dir, &good).unwrap();
    let exported_manifest = std::fs::read_to_string(dir.join("dist").join(MANIFEST_FILE)).unwrap();
    let changed = exported(&other.join("harvest"), &{
        copy_dir(&root.join("base/dist"), &other.join("harvest/packages/base"));
        let mut d = harvest();
        set(&mut d, &["capabilities"], parse(r#"[{"id": "harvesting", "label": "Harvesting"}, {"id": "threshing", "label": "Threshing"}]"#));
        d
    });
    std::fs::remove_dir_all(dir.join("packages/harvest")).unwrap();
    copy_dir(&changed, &dir.join("packages/harvest"));
    let b = scribe::build_in(Some(&dir), &good);
    let f = finding(&b, "LOCK_MISMATCH");
    assert_eq!((text(f, "package"), text(f, "found_hash")), ("shared:harvest", manifest_of(&changed).content_hash.as_str()), "{f:?}");
    assert_eq!(text(f, "locked_hash"), manifest_of(&root.join("harvest/dist")).content_hash, "{f:?}");
    assert!(scribe::export(&dir, &good).is_err(), "a dependency changed under the lock");
    assert_eq!(std::fs::read_to_string(dir.join("dist").join(MANIFEST_FILE)).unwrap(), exported_manifest, "the export made under the lock is left as it was");

    // The command line reports the same findings at the same places and replaces nothing. A changed dependency:
    // `scribe validate` names it with both hashes and fails, `scribe export` writes nothing over the export made
    // under the lock, and `scribe lock` is the explicit acceptance (AA-027), after which the project builds again.
    let cli = root.join("cli-farm");
    copy_dir(&dir, &cli);
    let at = cli.to_str().unwrap();
    let (code, out, err) = scribe_cli(&["validate", at]);
    assert_eq!(code, Some(1), "{out}{err}");
    let line = out.lines().find(|l| l.starts_with("error [imports] imports/shared:harvest: ")).unwrap_or_else(|| panic!("the finding is printed at its place: {out}"));
    assert!(line.contains(text(f, "locked_hash")) && line.contains(text(f, "found_hash")), "both hashes are named: {line}");
    assert!(out.lines().any(|l| l == "1 error(s)"), "{out}");
    let dist_before: Vec<(String, Vec<u8>)> = files_in(&cli.join("dist")).into_iter().map(|n| (n.clone(), std::fs::read(cli.join("dist").join(&n)).unwrap())).collect();
    let lock_before = std::fs::read(cli.join(LOCK_FILE)).unwrap();
    let (code, out, err) = scribe_cli(&["export", at]);
    assert!(code != Some(0) && err.starts_with("error: "), "the export is refused: {code:?} {out}{err}");
    let dist_after: Vec<(String, Vec<u8>)> = files_in(&cli.join("dist")).into_iter().map(|n| (n.clone(), std::fs::read(cli.join("dist").join(&n)).unwrap())).collect();
    assert!(dist_after == dist_before, "the export made under the lock is left as it was");
    assert_eq!(std::fs::read(cli.join(LOCK_FILE)).unwrap(), lock_before, "a refused export does not move the lock");
    let (code, out, err) = scribe_cli(&["lock", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    let changed_line = format!("changed shared:harvest: 1.0.0 {} -> 1.0.0 {}", text(f, "locked_hash"), text(f, "found_hash"));
    assert_eq!(out.lines().next(), Some(changed_line.as_str()), "{out}");
    let relocked = read(&cli.join(LOCK_FILE));
    assert_eq!(out.lines().nth(1), Some(format!("locked 3 package(s), lock {}", text(&relocked, "lockfile_hash")).as_str()), "{out}");
    let pinned = list(&relocked, "packages").iter().find(|p| text(p, "pack_id") == "shared:harvest").map(|p| text(p, "content_hash").to_string());
    assert_eq!(pinned.as_deref(), Some(text(f, "found_hash")), "the lock now pins what the import holds");
    assert_ne!(std::fs::read(cli.join(LOCK_FILE)).unwrap(), lock_before);
    let (code, out, err) = scribe_cli(&["validate", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert!(!out.lines().any(|l| l.starts_with("error")), "{out}");
    let (code, out, err) = scribe_cli(&["export", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(read(&cli.join("dist").join(LOCK_FILE)), relocked, "the export carries the accepted lock");
    // A package that is not there, and a version that is not the one required: each is printed at its import, the
    // command fails, nothing is exported, and no lock is written over imports that do not resolve.
    for (tag, doc, place, says) in [
        ("cli-nowhere", &nowhere, "imports/shared:market", "shared:market 1.0.0 is not in packages/nowhere"),
        ("cli-wants-two", &wants_two, "imports/shared:harvest", "2.0.0"),
    ] {
        let at_dir = root.join(tag);
        copy_dir(&dir.join("packages"), &at_dir.join("packages"));
        write_project(&at_dir, doc);
        let at = at_dir.to_str().unwrap();
        let (code, out, err) = scribe_cli(&["validate", at]);
        assert_eq!(code, Some(1), "{tag}: {out}{err}");
        let line = out.lines().find(|l| l.starts_with(&format!("error [imports] {place}: "))).unwrap_or_else(|| panic!("{tag}: the finding is printed at its place: {out}"));
        assert!(line.contains(says), "{tag}: {line}");
        let (code, out, err) = scribe_cli(&["export", at]);
        assert!(code != Some(0) && err.starts_with("error: "), "{tag}: the export is refused: {code:?} {out}{err}");
        assert!(!at_dir.join("dist").exists(), "{tag}: nothing is written");
        let (code, out, err) = scribe_cli(&["lock", at]);
        assert!(code != Some(0) && err.starts_with("error: "), "{tag}: no lock over imports that do not resolve: {code:?} {out}{err}");
        assert!(!at_dir.join(LOCK_FILE).exists(), "{tag}: no lock is written");
        let (code, out, err) = scribe_cli(&["bundle", at, at_dir.join("bundle.json").to_str().unwrap()]);
        assert!(code != Some(0) && !at_dir.join("bundle.json").exists(), "{tag}: no bundle either: {code:?} {out}{err}");
    }
    // The studio shows the same finding, and accepting the change is an explicit act there (as `scribe lock` is
    // headless): the lock is written again, what changed is listed, and the project builds against it.
    let mut studio = scribe::studio::StudioState::new(scribe::Project::load(&dir).unwrap());
    let shown = studio.state_json().get("imports").cloned().unwrap();
    assert_eq!(list(&shown, "findings").iter().map(|f| text(f, "code")).collect::<Vec<_>>(), ["LOCK_MISMATCH"], "{shown:?}");
    assert_eq!(shown.get("locked"), Some(&Value::Bool(true)));
    let (status, accepted) = studio.handle("POST", "/api/lock", "");
    assert_eq!(status, 200, "{accepted:?}");
    assert_eq!(list(&accepted, "changed").len(), 1, "{accepted:?}");
    assert_eq!(text(&list(&accepted, "changed")[0], "package"), "shared:harvest");
    let after = studio.state_json();
    assert!(list(after.get("imports").unwrap(), "findings").is_empty(), "{after:?}");
    assert_eq!(list(after.get("imports").unwrap(), "packages").len(), 3);
    let b = scribe::build_in(Some(&dir), &good);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    // A lock is not written over imports that do not resolve.
    assert!(scribe::imports::write_lock(&dir, &wants_two).is_err());
    let _ = std::fs::remove_dir_all(&root);
    let _ = std::fs::remove_dir_all(&other);
}

/// SC-05.T2 for an entity type and its attributes (guidance AA-022: "Editing an imported definition shall require an
/// explicit operation on its owner or an explicit fork"; AA-024; NEXUS 15: "Reject conflicts and undeclared
/// overrides"). An entity type's attributes are symbols of their own, each naming its type, so the type's own symbol
/// is the same whatever attributes a second definition lists. A project that defines an imported entity type again
/// with fewer attributes, or with one more, holds a second definition under the name all the same: it is refused at
/// the place that defines it again, with both sides named, the imported definition stays and nothing is exported. The
/// same definition again is the same symbol, the import's, and is no finding.
#[test]
fn a_local_definition_of_an_imported_entity_type_with_another_attribute_list_is_refused() {
    let root = temp_dir("types");
    let dir = farm_project(&root);
    const CAPACITY: &str = r#"{"key": "capacity", "type": "int", "unit": "sack"}"#;
    // The farm with `shared:holder`, which `shared:base` owns, defined again in its own entity types.
    let redefining = |attributes: &str| {
        let mut doc = farm();
        set(&mut doc, &["entity_types"], parse(&format!(r#"[{{"id": "shared:holder", "label": "Holder", "holds_resources": true, "attributes": {attributes}}}]"#)));
        doc
    };
    let names = |f: &Value, key: &str| -> Vec<String> { list(f, key).iter().filter_map(Value::as_str).map(str::to_string).collect() };
    // What the build's symbol file says the holder is: the owner and hash of the type, and each attribute of it with
    // its owner.
    let holder = |b: &scribe::Build| {
        let symbols = list(&b.symbols, "symbols");
        let ty = symbols.iter().find(|s| text(s, "kind") == "entity_type" && text(s, "id") == "shared:holder").cloned().unwrap();
        let of_holder = |s: &&Value| text(s, "kind") == "attribute" && s.get("definition").and_then(|d| d.get("of")) == Some(&"shared:holder".into());
        let attributes: Vec<(String, String)> = symbols.iter().filter(of_holder).map(|s| (text(s, "id").to_string(), text(s, "owner").to_string())).collect();
        (text(&ty, "owner").to_string(), text(&ty, "hash").to_string(), attributes)
    };
    let imported = (String::from("capacity"), String::from("shared:base"));

    for (tag, why, attributes, offered) in [
        ("fewer", "fewer attributes", "[]".to_string(), vec![]),
        ("more", "one more attribute", format!(r#"[{CAPACITY}, {{"key": "sealed", "type": "bool"}}]"#), vec!["capacity", "sealed"]),
    ] {
        let doc = redefining(&attributes);
        let b = scribe::build_in(Some(&dir), &doc);
        let known = b.imports.vocabulary.get(SymbolKind::EntityType, "shared:holder").unwrap().clone();
        assert_eq!(b.imports.findings.len(), 1, "{why}: {:?}", b.imports.findings);
        let f = finding(&b, "CONFLICTING_DEFINITION");
        assert_eq!((text(f, "kind"), text(f, "id"), text(f, "path")), ("entity_type", "shared:holder", "entity_types/shared:holder"), "{why}: {f:?}");
        assert_eq!((text(f, "known_owner"), text(f, "known_version"), text(f, "known_hash")), ("shared:base", "1.0.0", known.hash.as_str()), "{why}: {f:?}");
        assert_eq!((text(f, "offered_owner"), text(f, "offered_version")), ("local:farm", "0.3.0"), "{why}: {f:?}");
        assert_eq!((names(f, "known_attributes"), names(f, "offered_attributes")), (vec!["capacity".to_string()], offered.iter().map(|s| s.to_string()).collect()), "{why}: {f:?}");
        assert!(has_error_at(&b, "entity_types/shared:holder"), "{why}: reported at the place that defines it again: {:?}", b.diagnostics());
        assert_eq!(b.errors(), 1, "{why}: {:?}", b.diagnostics());
        assert_eq!(holder(&b), ("shared:base".to_string(), known.hash.clone(), vec![imported.clone()]), "{why}: the imported definition is not replaced");
        assert!(scribe::export(&dir, &doc).is_err(), "{why}: the export is refused");
        assert!(!dir.join("dist").exists() && !dir.join(LOCK_FILE).exists(), "{why}: nothing is written");
        assert!(scribe::bundle::export(&b, &doc, None).is_err(), "{why}: no bundle either");

        // The command line says the same at the same place, fails and writes nothing.
        let cli = root.join(format!("cli-{tag}"));
        copy_dir(&dir.join("packages"), &cli.join("packages"));
        write_project(&cli, &doc);
        let at = cli.to_str().unwrap();
        let (code, out, err) = scribe_cli(&["validate", at]);
        assert_eq!(code, Some(1), "{why}: {out}{err}");
        let line = out.lines().find(|l| l.starts_with("error [vocabulary] entity_types/shared:holder: ")).unwrap_or_else(|| panic!("{why}: the finding is printed at its place: {out}"));
        assert!(line.contains(text(f, "message")) && line.contains("[CONFLICTING_DEFINITION]"), "{why}: {line}");
        assert!(line.contains("shared:base version 1.0.0") && line.contains("local:farm version 0.3.0") && line.contains(&known.hash), "{why}: both sides are named: {line}");
        assert!(out.lines().any(|l| l == "1 error(s)"), "{why}: {out}");
        let (code, out, err) = scribe_cli(&["export", at]);
        assert!(code != Some(0) && err.starts_with("error: "), "{why}: the export is refused: {code:?} {out}{err}");
        assert!(!cli.join("dist").exists() && !cli.join(LOCK_FILE).exists(), "{why}: nothing is written");
    }

    // An attribute of the same name and another type was refused already, at the attribute: that finding is as it
    // was, and it is the only one (the two definitions list the same attributes).
    let retyped = redefining(r#"[{"key": "capacity", "type": "string", "unit": "sack"}]"#);
    let b = scribe::build_in(Some(&dir), &retyped);
    assert_eq!(b.imports.findings.len(), 1, "{:?}", b.imports.findings);
    let f = finding(&b, "CONFLICTING_DEFINITION");
    assert_eq!((text(f, "kind"), text(f, "id"), text(f, "known_owner"), text(f, "offered_owner")), ("attribute", "capacity", "shared:base", "local:farm"), "{f:?}");
    assert_eq!(holder(&b).2, vec![imported.clone()], "the imported attribute is not replaced");
    assert!(scribe::export(&dir, &retyped).is_err() && !dir.join("dist").exists());

    // The same definition again is the same symbol (NEXUS's vocabulary: "The same definition again is the same
    // symbol"): no finding, the type and its attribute stay the import's, and the project exports.
    let same = redefining(&format!("[{CAPACITY}]"));
    let b = scribe::build_in(Some(&dir), &same);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert!(b.imports.findings.is_empty(), "{:?}", b.imports.findings);
    let known = b.imports.vocabulary.get(SymbolKind::EntityType, "shared:holder").unwrap().hash.clone();
    assert_eq!(holder(&b), ("shared:base".to_string(), known, vec![imported]));
    scribe::export(&dir, &same).unwrap();
    assert!(dir.join("dist").join(MANIFEST_FILE).exists());
    let _ = std::fs::remove_dir_all(&root);
}

/// Guidance AA-021: "Use of a definition by another application shall not transfer ownership"; AA-022: an imported
/// definition is told from a local one. A project that writes out again, exactly, a definition one of its imports
/// gives (here the unit and the resource of `shared:base`, which the farm has through the two packages it imports)
/// has the same symbol, and the symbol stays its owner's, at its owner's version: in the symbol file the project
/// exports and in the studio's index. The project does not become the owner by repeating the definition.
#[test]
fn the_same_definition_again_leaves_an_imported_symbol_with_its_owner() {
    let root = temp_dir("same");
    let dir = farm_project(&root);
    let mut doc = farm();
    set(&mut doc, &["units"], parse(r#"[{"id": "sack", "label": "Sack"}]"#));
    set(&mut doc, &["resources"], parse(r#"[{"id": "shared:grain", "label": "Grain", "unit": "sack", "precision": 1, "allow_debt": false, "max_per_account": null}]"#));
    let b = scribe::build_in(Some(&dir), &doc);
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    assert!(b.imports.findings.is_empty(), "{:?}", b.imports.findings);
    scribe::export(&dir, &doc).unwrap();
    let symbols = read(&dir.join("dist/farm.symbols.json"));
    assert_eq!(symbols, b.symbols);
    for (kind, id) in [(SymbolKind::Unit, "sack"), (SymbolKind::Resource, "shared:grain")] {
        let known = b.imports.vocabulary.get(kind, id).unwrap();
        let written = list(&symbols, "symbols").iter().find(|s| text(s, "kind") == kind.as_str() && text(s, "id") == id).cloned().unwrap();
        assert_eq!((text(&written, "owner"), text(&written, "version"), text(&written, "hash")), ("shared:base", "1.0.0", known.hash.as_str()), "{id} stays its owner's");
    }
    let index = scribe::symbols::index(&b.composed);
    let grain = list(&index, "defined").iter().find(|d| text(d, "id") == "shared:grain").cloned().unwrap();
    assert_eq!((grain.get("owner"), grain.get("imported")), (Some(&"shared:base".into()), Some(&Value::Bool(true))), "the studio still shows it as imported");
    let _ = std::fs::remove_dir_all(&root);
}

// ----------------------------------------------------------------------------------------------------- SC-05.T3

/// SC-05.T3: "Rebuilding from identical content and dependency locks produces equivalent package hashes. The exported
/// packages load without SCRIBE."
#[test]
fn rebuilding_from_identical_content_and_lock_produces_identical_hashes_and_loads_alone() {
    let root = temp_dir("t3");
    let dir = farm_project(&root);
    let doc = farm();
    scribe::export(&dir, &doc).unwrap();

    // The same document, the same lock and the same import folders, in another place.
    let again = root.join("elsewhere/farm");
    copy_dir(&dir.join("packages"), &again.join("packages"));
    std::fs::copy(dir.join("project.json"), again.join("project.json")).unwrap();
    std::fs::copy(dir.join(LOCK_FILE), again.join(LOCK_FILE)).unwrap();
    let reloaded = scribe::Project::load(&again).unwrap();
    assert_eq!(reloaded.doc, doc);
    scribe::export(&again, &reloaded.doc).unwrap();
    let names: Vec<String> = {
        let mut n: Vec<String> = std::fs::read_dir(dir.join("dist")).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        n.sort();
        n
    };
    assert!(names.len() >= 7, "{names:?}");
    for n in &names {
        assert_eq!(std::fs::read(dir.join("dist").join(n)).unwrap(), std::fs::read(again.join("dist").join(n)).unwrap(), "{n} is the same file from the same content and lock");
    }
    let (a, b) = (scribe::build_in(Some(&dir), &doc), scribe::build_in(Some(&again), &doc));
    let hashes = |b: &scribe::Build| {
        (
            b.world.as_ref().unwrap().package.as_ref().unwrap().package_hash(),
            b.actors.as_ref().unwrap().package.as_ref().unwrap().package_hash(),
            b.narrative.as_ref().unwrap().package.as_ref().unwrap().package_hash.clone(),
            text(&b.symbols, "hash").to_string(),
            b.imports.lockfile_hash.clone(),
        )
    };
    assert_eq!(hashes(&a), hashes(&b));
    assert_eq!(scribe::bundle::export(&a, &doc, None).unwrap().get("hash"), scribe::bundle::export(&b, &doc, None).unwrap().get("hash"));
    // The bundle carries the same manifest and lock the export wrote.
    let bundle = scribe::bundle::export(&a, &doc, None).unwrap();
    assert_eq!(bundle.get("manifest"), Some(&read(&dir.join("dist").join(MANIFEST_FILE))));
    assert_eq!(bundle.get("lock"), Some(&read(&dir.join("dist").join(LOCK_FILE))));
    // `scribe bundle` on the rebuilt project writes that same bundle.
    let bundle_file = root.join("farm.bundle.json");
    let (code, out, err) = scribe_cli(&["bundle", again.to_str().unwrap(), bundle_file.to_str().unwrap()]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(read(&bundle_file), bundle, "the command line's bundle is the library's, from the other folder");
    assert!(out.contains(&format!("bundle {}", text(&bundle, "hash"))), "{out}");

    // From here on no SCRIBE code takes part: NEXUS reads the manifest, the lock and the symbol file; each engine
    // loads its own package; and the host session runs the three together on the exported folder.
    let dist = again.join("dist");
    let manifest = manifest_of(&dist);
    let mut set = ContentRegistry::new();
    for p in list(&read(&dist.join(LOCK_FILE)), "packages") {
        set.add(ContentManifest::from_value(p).unwrap()).unwrap();
    }
    set.add(manifest.clone()).unwrap();
    set.resolve().unwrap();
    set.validate_definitions(&manifest.pack_id, &definitions(&dist, &manifest)).unwrap();
    let mut vocab = Vocabulary::new();
    vocab.add_file(&read(&dist.join("farm.symbols.json"))).unwrap();
    let world_pkg = edict::WorldPackage::from_value(&read(&dist.join("farm.edictpack.json"))).unwrap();
    assert_eq!(world_pkg.package_hash(), hashes(&a).0);
    world_pkg.check_vocabulary(&{
        let mut v = nexus::builtin_vocabulary();
        for s in edict::builtin_vocabulary().symbols().chain(vocab.symbols()) {
            v.define(s.clone()).unwrap();
        }
        v
    })
    .unwrap();
    world_pkg.instantiate(false).unwrap();
    let agents = animus::content::AgentPackage::from_value(&read(&dist.join("farm.animuspack.json"))).unwrap();
    assert_eq!(agents.package_hash(), hashes(&a).1);
    assert!(agents.instantiate().unwrap().agents.contains_key("agent:farmer"));
    let pack = omen::load::content_pack(&read(&dist.join("farm.cngpack.json"))).unwrap();
    assert!(pack.graphs.contains_key("local:sale"));

    let mut s = blackaxiom_host::Session::open(dist.to_str().unwrap(), "farm", 1, None, &["local:sale".to_string()]).unwrap();
    s.set_action_route("performs").unwrap();
    for tick in 2..=5 {
        s.step_tick(tick, 1000).unwrap();
    }
    // The farmer gathers (an imported capability, an imported event type), the rule sells two sacks of the imported
    // resource each time, and nothing is made or lost.
    let st = s.edict_world().unwrap().state();
    let (farm, stall) = (st.balance("account:farm:north", "shared:grain"), st.balance("account:stall:one", "shared:grain"));
    assert!(stall >= 2 && stall % 2 == 0 && farm + stall == 5, "the farmer gathered and the rule sold it: farm {farm}, stall {stall}");
    let narrative = s.query("narrative", &Value::map([])).unwrap();
    let instances = list(&narrative, "items")[0].get("instances").and_then(Value::as_map).cloned().unwrap();
    let seen = instances.values().any(|i| list(i, "assertions").iter().any(|a| text(a, "proposition") == "local:sale_seen"));
    assert!(seen, "the narrative noticed the sale the imported event type names: {instances:?}");
    let _ = std::fs::remove_dir_all(&root);
}

// ------------------------------------------------------------------------------------------------ the page's form

/// Runs the studio page's script under Node (`tests/page/harness.js`) on the studio's current state, does `steps` on
/// its controls, and posts the document the page ended with to the studio (`POST /api/doc`, as the page does).
fn drive(studio: &mut scribe::studio::StudioState, tag: &str, steps: Vec<Value>) -> Value {
    let (_, state) = studio.handle("GET", "/api/state", "");
    let dir = temp_dir(&format!("page-{tag}"));
    let (state_path, steps_path, out_path) = (dir.join("state.json"), dir.join("steps.json"), dir.join("out.json"));
    std::fs::write(&state_path, json::encode(&state)).unwrap();
    std::fs::write(&steps_path, json::encode(&Value::List(steps))).unwrap();
    let root = env!("CARGO_MANIFEST_DIR");
    let out = std::process::Command::new("node")
        .arg(format!("{root}/tests/page/harness.js"))
        .arg(format!("{root}/src/studio_ui.html"))
        .args([&state_path, &steps_path, &out_path])
        .output()
        .expect("the page tests run the studio page under Node.js, which must be on the PATH");
    let result = std::fs::read_to_string(&out_path).ok().and_then(|t| json::parse(&t).ok()).unwrap_or(Value::Null);
    assert!(out.status.success(), "the page could not do a step: {}\n{}", String::from_utf8_lossy(&out.stderr), json::encode(&result));
    assert!(list(&result, "toasts").is_empty(), "the page refused something: {:?}", list(&result, "toasts"));
    let (status, state) = studio.handle("POST", "/api/doc", &json::encode(&Value::map([("doc", result.get("doc").cloned().unwrap())])));
    assert_eq!(status, 200, "{state:?}");
    let _ = std::fs::remove_dir_all(&dir);
    state
}

fn step(pairs: &[(&str, &str)]) -> Value {
    Value::Map(pairs.iter().map(|(k, v)| (k.into(), Value::from(*v))).collect())
}

/// SC-01.T1 for the project's imports (guidance AA-011: "Each editor shall support compatible external definitions
/// through imports or bindings"; AA-027; SCRIBE 4): the list is made and edited in the page's project settings, and the
/// page lists what resolved and every finding. A farm whose content uses what two shared packages define has nothing
/// to resolve its names with until its two imports are added in the page; then NEXUS resolves the set, with the shared
/// dependency once, and the page lists each package with its version and hash. An import edited in the page to a
/// version its folder does not hold is reported (`INCOMPATIBLE_VERSION`, with both versions) and listed in the page,
/// and the export is refused; edited back, the project exports its locked set. Removing an import in the page
/// removes it from the document.
#[test]
fn the_imports_are_made_and_edited_in_the_page_and_their_findings_listed_there() {
    use scribe::studio::StudioState;
    use scribe::workspace::Project;
    let root = temp_dir("page");
    let dir = farm_project(&root);
    let mut doc = farm();
    set(&mut doc, &["imports"], Value::List(vec![]));
    write_project(&dir, &doc);
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert!(list(&state, "diagnostics").iter().any(|d| text(d, "severity") == "error"), "without its imports the farm's names do not resolve");

    let set_step = |fk: &str, value: &str| step(&[("do", "set"), ("fk", fk), ("value", value)]);
    let click = |fk: &str| step(&[("do", "click"), ("fk", fk)]);
    let package = step(&[("do", "package")]);
    let steps = vec![
        package.clone(),
        click("pk.imports.add"),
        set_step("pk.imports.0.package", "shared:harvest"),
        set_step("pk.imports.0.version", "1.0.0"),
        set_step("pk.imports.0.path", "packages/harvest"),
        click("pk.imports.add"),
        set_step("pk.imports.1.package", "shared:market"),
        set_step("pk.imports.1.version", "1.0.0"),
        set_step("pk.imports.1.path", "packages/market"),
    ];
    let state = drive(&mut studio, "add", steps);
    assert_eq!(
        state.get("doc").and_then(|d| d.get("imports")),
        Some(&parse(r#"[{"package": "shared:harvest", "version": "1.0.0", "path": "packages/harvest"}, {"package": "shared:market", "version": "1.0.0", "path": "packages/market"}]"#)),
        "the page wrote the imports"
    );
    let imports = state.get("imports").unwrap();
    assert!(list(imports, "findings").is_empty(), "{imports:?}");
    let resolved: Vec<&str> = list(imports, "packages").iter().map(|p| text(p, "pack_id")).collect();
    assert_eq!(resolved, ["shared:base", "shared:harvest", "shared:market"], "NEXUS resolved the set, the shared dependency once");
    let errors: Vec<&Value> = list(&state, "diagnostics").iter().filter(|d| text(d, "severity") == "error").collect();
    assert!(errors.is_empty(), "{errors:?}");
    // The page lists what resolved, by version and hash.
    let base_hash = text(&list(imports, "packages")[0], "content_hash")[..12].to_string();
    drive(&mut studio, "listed", vec![package.clone(), step(&[("do", "see"), ("text", &format!("shared:base 1.0.0 · {base_hash}"))]), step(&[("do", "see"), ("text", "shared:market 1.0.0")])]);

    // Edited in the page to a version the folder does not hold: a finding, listed in the page, and no export.
    let state = drive(&mut studio, "edit", vec![package.clone(), set_step("pk.imports.0.version", "2.0.0")]);
    let f = list(state.get("imports").unwrap(), "findings").iter().find(|f| text(f, "code") == "INCOMPATIBLE_VERSION").cloned().unwrap_or_else(|| panic!("{:?}", state.get("imports")));
    assert_eq!((text(&f, "required_version"), text(&f, "found_version")), ("2.0.0", "1.0.0"));
    drive(&mut studio, "finding", vec![package.clone(), step(&[("do", "see"), ("text", "INCOMPATIBLE_VERSION")]), step(&[("do", "see"), ("text", text(&f, "message"))])]);
    let (status, _) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 400, "a project with an import finding is not exported");
    assert!(!dir.join("dist").exists());

    // Edited back: the set resolves and exports with its lock.
    let state = drive(&mut studio, "back", vec![package.clone(), set_step("pk.imports.0.version", "1.0.0")]);
    assert!(list(state.get("imports").unwrap(), "findings").is_empty());
    let (status, reply) = studio.handle("POST", "/api/export", "");
    assert_eq!(status, 200, "{reply:?}");
    assert!(dir.join("dist").join(LOCK_FILE).exists() && dir.join(LOCK_FILE).exists());

    // Removed in the page: gone from the document, and the farm's names it supplied are unresolved again.
    let state = drive(&mut studio, "remove", vec![package, click("pk.imports.1.remove")]);
    assert_eq!(list(state.get("doc").unwrap(), "imports").len(), 1);
    assert!(list(&state, "diagnostics").iter().any(|d| text(d, "severity") == "error"));
    let _ = std::fs::remove_dir_all(&root);
}

/// SC-05.T2 ("Missing dependencies, incompatible versions and conflicting definitions produce diagnostics without
/// silent replacement"; guidance AA-027: "Pin compatible imported definitions by version and integrity hash
/// according to the package contract. Display changes before applying dependency upgrades"; GEN-05, GEN-06
/// README.md:148). Clearing `imports` to `[]` on a locked project without running `scribe lock` must report
/// `LOCK_MISMATCH` for every removed locked package and refuse `scribe validate` and `scribe export` until
/// `scribe lock` / `POST /api/lock` explicitly accepts the removal.
#[test]
fn clearing_all_imports_of_a_locked_project_reports_lock_mismatch_until_relocked() {
    use scribe::studio::StudioState;
    use scribe::workspace::Project;

    // ---- Single-import standalone-capable project: clearing imports leaves zero other errors, isolating LOCK_MISMATCH.
    let root = temp_dir("clear-lock");
    let base_dir = root.join("base_src");
    let base_doc = base("1.0.0");
    write_project(&base_dir, &base_doc);
    scribe::export(&base_dir, &base_doc).unwrap();

    let dir = root.join("app");
    copy_dir(&base_dir.join("dist"), &dir.join("packages/base"));
    let doc = symbols_only(
        "local:app",
        "0.1.0",
        "app",
        &format!(r#"{IMPORT_BASE} "units": [{{"id": "box", "label": "Box"}}]"#),
    );
    write_project(&dir, &doc);
    scribe::export(&dir, &doc).unwrap();
    assert!(dir.join(LOCK_FILE).exists(), "export wrote project cng.lock");
    assert_eq!(list(&read(&dir.join(LOCK_FILE)), "packages").len(), 1);

    // Clear imports to [] without running `scribe lock`.
    std::fs::remove_dir_all(dir.join("dist")).unwrap();
    let mut cleared = doc.clone();
    set(&mut cleared, &["imports"], Value::List(vec![]));
    write_project(&dir, &cleared);

    // Library build reports LOCK_MISMATCH and export refuses without writing dist/.
    let b = scribe::build_in(Some(&dir), &cleared);
    assert_eq!(b.errors(), 1, "clearing imports on a locked project must report LOCK_MISMATCH: {:?}", b.diagnostics());
    assert_eq!(b.imports.findings.len(), 1, "{:?}", b.imports.findings);
    let f = &b.imports.findings[0];
    assert_eq!(
        (text(f, "code"), text(f, "package"), text(f, "locked_version"), text(f, "found_version"), text(f, "found_hash")),
        ("LOCK_MISMATCH", "shared:base", "1.0.0", "", ""),
        "{f:?}"
    );
    assert!(scribe::export(&dir, &cleared).is_err(), "export must be refused while cng.lock pins removed import");
    assert!(!dir.join("dist").exists(), "no dist/ written on refused export");

    // CLI validate exits 1 and CLI export exits 2 without writing dist/.
    let at = dir.to_str().unwrap();
    let (code, out, err) = scribe_cli(&["validate", at]);
    assert_eq!(code, Some(1), "scribe validate must fail on empty imports vs lock: out={out} err={err}");
    assert!(out.contains("error [imports] imports/shared:base:") && out.contains("locked at version 1.0.0"), "{out}");
    let (code, out, err) = scribe_cli(&["export", at]);
    assert_eq!(code, Some(2), "scribe export must refuse on empty imports vs lock: out={out} err={err}");
    assert!(!dir.join("dist").exists());

    // Studio surfaces LOCK_MISMATCH in state and page UI, and refuses POST /api/export.
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let (_, state) = studio.handle("GET", "/api/state", "");
    assert_eq!(list(state.get("imports").unwrap(), "findings").iter().map(|x| text(x, "code")).collect::<Vec<_>>(), ["LOCK_MISMATCH"]);
    drive(&mut studio, "clear-lock-ui", vec![step(&[("do", "package")]), step(&[("do", "see"), ("text", "LOCK_MISMATCH")])]);
    assert_eq!(studio.handle("POST", "/api/export", "").0, 400);

    // Explicit `scribe lock` accepts the removal, reports what changed, and rewrites cng.lock empty.
    let (code, out, err) = scribe_cli(&["lock", at]);
    assert_eq!(code, Some(0), "scribe lock must accept clearing imports: {out}{err}");
    assert!(out.contains("changed shared:base: 1.0.0") && out.contains("locked 0 package(s)"), "{out}");
    let project_lock = read(&dir.join(LOCK_FILE));
    assert!(list(&project_lock, "packages").is_empty(), "project cng.lock now empty: {project_lock:?}");

    // Now build, CLI validate, and CLI export succeed with matching empty locks.
    let b2 = scribe::build_in(Some(&dir), &cleared);
    assert_eq!(b2.errors(), 0, "{:?}", b2.diagnostics());
    assert!(b2.imports.findings.is_empty());
    let (code, out, err) = scribe_cli(&["validate", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    let (code, out, err) = scribe_cli(&["export", at]);
    assert_eq!(code, Some(0), "{out}{err}");
    assert_eq!(read(&dir.join(LOCK_FILE)), read(&dir.join("dist").join(LOCK_FILE)), "project lock and dist lock match");

    // ---- Diamond multi-package case: clearing all imports reports every locked package and write_lock lists all three.
    let farm_dir = farm_project(&root);
    let farm_doc = farm();
    scribe::export(&farm_dir, &farm_doc).unwrap();
    let mut farm_cleared = farm_doc.clone();
    set(&mut farm_cleared, &["imports"], Value::List(vec![]));
    let fb = scribe::build_in(Some(&farm_dir), &farm_cleared);
    let mismatched: Vec<&str> = fb.imports.findings.iter().filter(|x| text(x, "code") == "LOCK_MISMATCH").map(|x| text(x, "package")).collect();
    assert_eq!(mismatched, ["shared:base", "shared:harvest", "shared:market"], "{:?}", fb.imports.findings);
    let relocked = scribe::imports::write_lock(&farm_dir, &farm_cleared).unwrap();
    let changed_pkgs: Vec<&str> = list(&relocked, "changed").iter().map(|c| text(c, "package")).collect();
    assert_eq!(changed_pkgs, ["shared:base", "shared:harvest", "shared:market"], "{relocked:?}");

    let _ = std::fs::remove_dir_all(&root);
}
