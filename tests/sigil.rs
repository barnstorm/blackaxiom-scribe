//! SIGIL S08: SCRIBE's mark and association authoring (acceptance T14, and the public-surface rule of T06 on
//! the exported catalog).
//!
//! A catalog-only route: a project that turns no engine module on still declares marks, registers references and
//! attaches associations; the CLI and the studio author the same document, an edit is undone as one operation, and
//! `scribe export` writes `sigil.json` beside the other packages. The export reopens independently and validates
//! through NEXUS alone: no SIGIL crate takes part, and the contract is the NEXUS vocabulary, the record reference
//! and the symbol kinds.

use nexus::{json, SymbolKind, Value};
use scribe::studio::StudioState;
use scribe::workspace::{pretty, text, Project};
use std::path::{Path, PathBuf};

fn temp_dir(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("scribe-sigil-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

fn parse(s: &str) -> Value {
    json::parse(s).unwrap()
}

fn write_project(dir: &Path, doc: &Value) {
    std::fs::write(dir.join("project.json"), pretty(doc)).unwrap();
}

/// A project that uses no engine module: the catalog is the whole project.
fn catalog_project() -> Value {
    parse(
        r#"{
      "format": "scribe.project", "format_version": 1,
      "project": {"id": "coast:pack", "version": "1", "label": "Coast", "world_id": "coast", "seed": 1, "profile": "minimal"},
      "modules": {"world": false, "narrative": false, "actors": false},
      "entity_types": [], "resources": [], "event_types": [{"id": "coast:low_tide", "label": "Low tide"}],
      "graphs": [], "trials": [], "needs": [], "goals": [], "actions": [], "archetypes": [], "actors": [], "actor_runs": [],
      "marks": [], "references": [], "associations": [], "private_scopes": []
    }"#,
    )
}

/// Replaces the value at `path` (map keys, or list positions as numbers) inside a document.
fn set(doc: &mut Value, path: &[&str], value: Value) {
    let Some((head, rest)) = path.split_first() else {
        *doc = value;
        return;
    };
    match doc {
        Value::Map(m) => set(m.entry(head.into()).or_insert(Value::Null), rest, value),
        Value::List(l) => set(&mut l[head.parse::<usize>().unwrap()], rest, value),
        other => panic!("cannot descend into {other:?} at {head}"),
    }
}

/// The `scribe` binary, run: `(exit code, stdout, stderr)`.
fn scribe_cli(args: &[&str]) -> (Option<i32>, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_scribe")).args(args).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned(), String::from_utf8_lossy(&out.stderr).into_owned())
}

fn dstr(d: &Path) -> String {
    d.to_string_lossy().into_owned()
}

fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.path().is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), &to.join(e.file_name())).unwrap();
        }
    }
}

const MARK: &str = r#"[{"id": "coast:net_repair"}]"#;
const EDGE: &str = r#"{"reference": {"instance_id": "port", "namespace": "placement", "local_id": "p1"}, "scope": "coast:scene", "symbol": {"kind": "mark", "id": "coast:net_repair"}}"#;

#[test]
fn a_catalog_only_project_authors_inspects_undoes_reloads_and_exports() {
    let dir = temp_dir("t14");
    write_project(&dir, &catalog_project());
    let d = dstr(&dir);

    // Author through the CLI: marks, references, associations. No engine module is on.
    for args in [
        vec!["sigil", "mark", &d, "coast:net_repair", "--label", "Net repair"],
        vec!["sigil", "mark", &d, "coast:waterfront"],
        vec!["sigil", "register", &d, "art", "asset", "bench7"],
        vec!["sigil", "register", &d, "inland", "placement", "p1", "--scope", "inland:scene"],
        vec!["sigil", "register", &d, "port", "placement", "p1", "--scope", "coast:scene"],
        vec!["sigil", "register", &d, "port", "placement", "p2", "--scope", "coast:scene"],
        vec!["sigil", "register", &d, "port", "region", "quay"],
        vec!["sigil", "attach", &d, "art", "asset", "bench7", "mark", "coast:net_repair"],
        vec!["sigil", "attach", &d, "inland", "placement", "p1", "mark", "coast:net_repair", "--scope", "inland:scene"],
        vec!["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:net_repair", "--scope", "coast:scene"],
        vec!["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:waterfront", "--scope", "coast:scene"],
        vec!["sigil", "attach", &d, "port", "placement", "p2", "mark", "coast:net_repair", "--scope", "coast:scene"],
    ] {
        let (code, out, err) = scribe_cli(&args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{} failed: {err}", args.join(" "));
        assert!(!out.is_empty());
    }

    // Inspect, both directions, in the canonical orders: symbols by serialized kind then id, references by their
    // three fields.
    let (code, out, _) = scribe_cli(&["sigil", "labels", &d, "port", "placement", "p1"]);
    assert_eq!(code, Some(0));
    assert_eq!(out.lines().collect::<Vec<_>>(), vec!["mark coast:net_repair", "mark coast:waterfront"], "{out}");
    let (code, out, _) = scribe_cli(&["sigil", "find", &d, "mark", "coast:net_repair"]);
    assert_eq!(code, Some(0));
    assert_eq!(
        out.lines().map(str::to_string).collect::<Vec<_>>(),
        vec![
            "art/asset:bench7  (scope coast:pack)",
            "inland/placement:p1  (scope inland:scene)",
            "port/placement:p1  (scope coast:scene)",
            "port/placement:p2  (scope coast:scene)"
        ],
        "{out}"
    );
    // An unknown reference answers as an unmarked one: nothing, not a refusal.
    let (code, out, _) = scribe_cli(&["sigil", "labels", &d, "nowhere", "placement", "p9"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("no symbols"), "{out}");

    // The studio sees the same catalog, and its edit is one operation, undone and redone as one.
    let mut studio = StudioState::new(Project::load(&dir).unwrap());
    let counts = |s: &StudioState| {
        let c = s.state_json().get("sigil").and_then(|v| v.get("counts")).cloned().unwrap_or(Value::Null);
        (c.get("marks").and_then(Value::as_int), c.get("references").and_then(Value::as_int), c.get("associations").and_then(Value::as_int))
    };
    assert_eq!(counts(&studio), (Some(2), Some(5), Some(5)));
    // A non-mark endpoint: an event type the project defines, attached through the studio.
    let body = json::encode(&Value::map([(
        "edit",
        Value::map([
            ("op", "attach".into()),
            ("reference", Value::map([("instance_id", "port".into()), ("namespace", "region".into()), ("local_id", "quay".into())])),
            ("symbol", Value::map([("kind", "event".into()), ("id", "coast:low_tide".into())])),
        ]),
    )]));
    let (status, answer) = studio.handle("POST", "/api/sigil", &body);
    assert_eq!(status, 200, "{}", json::encode(&answer));
    assert_eq!(counts(&studio), (Some(2), Some(5), Some(6)));
    studio.handle("POST", "/api/undo", "");
    assert_eq!(counts(&studio), (Some(2), Some(5), Some(5)));
    studio.handle("POST", "/api/redo", "");
    assert_eq!(counts(&studio), (Some(2), Some(5), Some(6)));
    // Save and reload: what is on disk is what the studio holds.
    let p = Project::load(&dir).unwrap();
    assert_eq!(p.doc, studio.project.doc);

    // Validate, then export: the locked package set with the catalog in it and no engine package beside it.
    let b = p.build();
    assert_eq!(b.errors(), 0, "{:?}", b.diagnostics());
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    let names: Vec<String> = files.iter().map(|f| f.file_name().unwrap().to_string_lossy().into_owned()).collect();
    assert_eq!(names, vec!["coast.symbols.json", "coast.sigil.json", "blackaxiom.manifest.json", "cng.lock"], "{:?}", files);
    // The manifest pins the catalog as a definition file, with a sigil section and its schema version.
    let manifest = std::fs::read_to_string(dir.join("dist/blackaxiom.manifest.json")).unwrap();
    assert!(manifest.contains("coast.sigil.json"), "{manifest}");
    assert!(manifest.contains("blackaxiom.sigil"), "{manifest}");
    // A project that declares marks carries a version 3 symbol file.
    let symbols = parse(&std::fs::read_to_string(dir.join("dist/coast.symbols.json")).unwrap());
    assert_eq!(symbols.get("format_version").and_then(Value::as_int), Some(3));

    // Reopen the export independently: valid through NEXUS alone, with the same answers (T14).
    let file = parse(&std::fs::read_to_string(dir.join("dist/coast.sigil.json")).unwrap());
    assert_eq!((text(&file, "format"), file.get("format_version").and_then(Value::as_int)), ("blackaxiom.sigil", Some(1)));
    let read = scribe::catalog::read_file(&file).unwrap();
    assert_eq!(read.catalog.marks.len(), 2);
    assert_eq!(read.catalog.references.len(), 5);
    assert_eq!(read.catalog.associations.len(), 6);
    assert_eq!(read.imports.len(), 1);
    assert!(read.vocabulary.contains(SymbolKind::Mark, "coast:net_repair"));
    assert!(read.vocabulary.contains(SymbolKind::Mark, "coast:waterfront"));
    assert!(read.vocabulary.contains(SymbolKind::Event, "coast:low_tide"));
    assert_eq!(
        read.catalog.labels(("port", "placement", "p1")),
        vec![(SymbolKind::Mark, "coast:net_repair".into()), (SymbolKind::Mark, "coast:waterfront".into())]
    );
    let found: Vec<String> = read.catalog.find(SymbolKind::Mark, "coast:net_repair").iter().map(|r| r.name()).collect();
    assert_eq!(found, vec!["art/asset:bench7", "inland/placement:p1", "port/placement:p1", "port/placement:p2"]);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unresolved_endpoint_is_a_warning_in_the_draft_and_refuses_the_export_at_the_field() {
    let dir = temp_dir("strict");
    let mut doc = catalog_project();
    set(&mut doc, &["marks"], parse(MARK));
    set(
        &mut doc,
        &["references"],
        parse(r#"[{"instance_id": "port", "namespace": "placement", "local_id": "p1", "scope": "coast:scene"}]"#),
    );
    set(
        &mut doc,
        &["associations"],
        parse(
            r#"[{"reference": {"instance_id": "port", "namespace": "placement", "local_id": "p1"}, "scope": "coast:scene", "symbol": {"kind": "mark", "id": "coast:missing"}}]"#,
        ),
    );
    write_project(&dir, &doc);
    let p = Project::load(&dir).unwrap();
    let b = p.build();
    // The draft keeps the association, and the finding is at the field that names the missing symbol (AA-026).
    let diagnostics=b.diagnostics();
    let found: Vec<&scribe::world::Diagnostic> =
        diagnostics.iter().filter(|x| x.code == "UNRESOLVED_REFERENCE" && x.path.starts_with("associations/")).collect();
    assert_eq!(found.len(), 1, "{:?}", b.diagnostics());
    assert!(found[0].message.contains("coast:missing"));
    assert_eq!(b.errors(), 0);
    assert_eq!(b.unresolved.len(), 1);
    // Strict export refuses it and points at the failing field.
    let refusal = scribe::export(&p.dir, &p.doc).unwrap_err();
    assert!(refusal.contains("coast:missing"), "{refusal}");
    assert!(refusal.contains("associations/port/placement:p1"), "{refusal}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn duplicates_and_unknown_references_are_refused_as_edits_and_as_findings() {
    let dir = temp_dir("dup");
    write_project(&dir, &catalog_project());
    let d = dstr(&dir);
    scribe_cli(&["sigil", "register", &d, "port", "placement", "p1", "--scope", "coast:scene"]);
    scribe_cli(&["sigil", "mark", &d, "coast:net_repair"]);

    // A registered ID is reserved: registering the same triple again is refused, and nothing is written.
    let before = std::fs::read_to_string(dir.join("project.json")).unwrap();
    let (code, _, err) = scribe_cli(&["sigil", "register", &d, "port", "placement", "p1"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("DUPLICATE_ID") && err.contains("already registered"), "{err}");
    assert_eq!(std::fs::read_to_string(dir.join("project.json")).unwrap(), before);

    // An attach the project cannot satisfy is refused, with the repair in the message.
    let (code, _, err) = scribe_cli(&["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:missing"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("UNRESOLVED_REFERENCE") && err.contains("scribe sigil mark coast:missing"), "{err}");
    // An attach to a reference that is not registered is refused.
    let (code, _, err) = scribe_cli(&["sigil", "attach", &d, "nowhere", "placement", "p9", "mark", "coast:net_repair"]);
    assert_eq!(code, Some(2));
    assert!(err.contains("UNKNOWN_REFERENCE"), "{err}");

    // A repeat of an already satisfied attach is not a new membership event: exit 0, nothing written.
    scribe_cli(&["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:net_repair", "--scope", "coast:scene"]);
    let before = std::fs::read_to_string(dir.join("project.json")).unwrap();
    let (code, out, _) = scribe_cli(&["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:net_repair", "--scope", "coast:scene"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("already so"), "{out}");
    assert_eq!(std::fs::read_to_string(dir.join("project.json")).unwrap(), before);

    // What is written by hand is found by the build: a duplicate same-scope edge, and an association on a
    // reference nothing registered.
    let mut doc = catalog_project();
    set(&mut doc, &["marks"], parse(MARK));
    set(
        &mut doc,
        &["references"],
        parse(r#"[{"instance_id": "port", "namespace": "placement", "local_id": "p1", "scope": "coast:scene"}]"#),
    );
    set(&mut doc, &["associations"], parse(&format!("[{EDGE}, {EDGE}]")));
    let b = scribe::build(&doc);
    assert!(
        b.diagnostics().iter().any(|x| x.code == "DUPLICATE_CONFLICT" && x.path.starts_with("associations/port")),
        "{:?}",
        b.diagnostics()
    );
    let mut doc = catalog_project();
    set(&mut doc, &["marks"], parse(MARK));
    set(&mut doc, &["associations"], Value::List(vec![parse(EDGE)]));
    let b = scribe::build(&doc);
    assert!(
        b.diagnostics().iter().any(|x| x.code == "UNKNOWN_REFERENCE" && x.path.starts_with("associations/port")),
        "{:?}",
        b.diagnostics()
    );
    assert!(b.catalog.as_ref().is_some_and(|c| c.associations.len() == 1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_retired_reference_keeps_its_id_and_suppresses_its_associations() {
    let dir = temp_dir("retire");
    write_project(&dir, &catalog_project());
    let d = dstr(&dir);
    for args in [
        vec!["sigil", "mark", &d, "coast:waterfront"],
        vec!["sigil", "register", &d, "port", "region", "quay"],
        vec!["sigil", "register", &d, "port", "placement", "p1"],
        vec!["sigil", "attach", &d, "port", "region", "quay", "mark", "coast:waterfront"],
        vec!["sigil", "attach", &d, "port", "placement", "p1", "mark", "coast:waterfront"],
    ] {
        let (code, _, err) = scribe_cli(&args);
        assert_eq!(code, Some(0), "{} failed: {err}", args.join(" "));
    }
    let (code, out, _) = scribe_cli(&["sigil", "retire", &d, "port", "region", "quay"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("retired"), "{out}");

    // Suppressed: labels of the retired reference and finds over it answer with nothing.
    let (_, out, _) = scribe_cli(&["sigil", "labels", &d, "port", "region", "quay"]);
    assert!(out.contains("no symbols"), "{out}");
    let (_, out, _) = scribe_cli(&["sigil", "find", &d, "mark", "coast:waterfront"]);
    assert_eq!(out.lines().count(), 1, "{out}");
    assert!(out.contains("port/placement:p1"), "{out}");
    // The document keeps the reference and its associations: only the flag changed, and the ID stays reserved.
    let p = Project::load(&dir).unwrap();
    let built=p.build();
    let quay = built.catalog.as_ref().unwrap().references.iter().find(|r| r.local_id == "quay").unwrap();
    assert!(quay.retired);
    assert_eq!(p.build().catalog.as_ref().unwrap().associations.len(), 2);

    // The public export omits retired identities. The draft retains them for reinstatement.
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    let sigil = files.iter().find(|f| f.file_name().unwrap().to_string_lossy().ends_with(".sigil.json")).unwrap();
    let file = parse(&std::fs::read_to_string(sigil).unwrap());
    let read = scribe::catalog::read_file(&file).unwrap();
    assert_eq!(read.catalog.references.len(), 1);
    assert!(read.catalog.references.iter().all(|r| r.local_id != "quay"));
    assert_eq!(read.catalog.associations.len(), 1);
    assert!(read.catalog.associations.iter().all(|a| a.reference.2 != "quay"));

    // Reinstate brings it back.
    let (code, out, _) = scribe_cli(&["sigil", "reinstate", &d, "port", "region", "quay"]);
    assert_eq!(code, Some(0));
    assert!(out.contains("reinstated"), "{out}");
    let (_, out, _) = scribe_cli(&["sigil", "find", &d, "mark", "coast:waterfront"]);
    assert_eq!(out.lines().count(), 2, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn private_scopes_are_omitted_from_public_views_entirely() {
    // One project withholds the inland scene behind a private scope; the other never had it. Their public exports
    // are equal: no hidden ID, total, diagnostic or change reaches the player (SIGIL plan §1, scenario 4).
    let mut withheld = catalog_project();
    set(&mut withheld, &["marks"], parse(MARK));
    set(
        &mut withheld,
        &["references"],
        parse(
            r#"[
             {"instance_id": "art", "namespace": "asset", "local_id": "bench7"},
             {"instance_id": "port", "namespace": "placement", "local_id": "p1", "scope": "coast:scene"},
             {"instance_id": "inland", "namespace": "placement", "local_id": "p1", "scope": "inland:scene"}
            ]"#,
        ),
    );
    set(
        &mut withheld,
        &["associations"],
        parse(
            r#"[
             {"reference": {"instance_id": "art", "namespace": "asset", "local_id": "bench7"}, "scope": "coast:pack", "symbol": {"kind": "mark", "id": "coast:net_repair"}},
             {"reference": {"instance_id": "port", "namespace": "placement", "local_id": "p1"}, "scope": "coast:scene", "symbol": {"kind": "mark", "id": "coast:net_repair"}},
             {"reference": {"instance_id": "inland", "namespace": "placement", "local_id": "p1"}, "scope": "inland:scene", "symbol": {"kind": "mark", "id": "coast:net_repair"}}
            ]"#,
        ),
    );
    set(&mut withheld, &["private_scopes"], parse(r#"["inland:scene"]"#));
    let mut absent = withheld.clone();
    set(&mut absent, &["private_scopes"], parse("[]"));
    set(
        &mut absent,
        &["references"],
        parse(
            r#"[
             {"instance_id": "art", "namespace": "asset", "local_id": "bench7"},
             {"instance_id": "port", "namespace": "placement", "local_id": "p1", "scope": "coast:scene"}
            ]"#,
        ),
    );
    set(
        &mut absent,
        &["associations"],
        parse(
            r#"[
             {"reference": {"instance_id": "art", "namespace": "asset", "local_id": "bench7"}, "scope": "coast:pack", "symbol": {"kind": "mark", "id": "coast:net_repair"}},
             {"reference": {"instance_id": "port", "namespace": "placement", "local_id": "p1"}, "scope": "coast:scene", "symbol": {"kind": "mark", "id": "coast:net_repair"}}
            ]"#,
        ),
    );

    let dir_a = temp_dir("private");
    let dir_b = temp_dir("absent");
    write_project(&dir_a, &withheld);
    write_project(&dir_b, &absent);
    let files_a = scribe::export(&dir_a, &withheld).unwrap();
    let files_b = scribe::export(&dir_b, &absent).unwrap();
    let sigil_a = files_a.iter().find(|f| f.file_name().unwrap().to_string_lossy().ends_with(".sigil.json")).unwrap();
    let sigil_b = files_b.iter().find(|f| f.file_name().unwrap().to_string_lossy().ends_with(".sigil.json")).unwrap();
    assert_eq!(std::fs::read(sigil_a).unwrap(), std::fs::read(sigil_b).unwrap(), "the public export of a withheld scope must equal one where it never existed");
    // Nothing of the withheld scope reaches the public file: not the reference, not the scope's name.
    let raw = std::fs::read_to_string(sigil_a).unwrap();
    assert!(!raw.contains("inland"), "{raw}");
    assert!(!raw.contains("private_scopes"), "{raw}");
    // And what it does carry is still a valid catalog through NEXUS.
    let read = scribe::catalog::read_file(&parse(&raw)).unwrap();
    assert_eq!(read.catalog.references.len(), 2);
    assert_eq!(read.catalog.associations.len(), 2);
    let _ = (std::fs::remove_dir_all(&dir_a), std::fs::remove_dir_all(&dir_b));
}

#[test]
fn an_imported_mark_may_not_be_redeclared_and_resolves_through_the_import() {
    // Project A exports a catalog; project B imports it.
    let a = temp_dir("pack");
    write_project(&a, &catalog_project());
    let da = dstr(&a);
    for args in [
        vec!["sigil", "mark", &da, "coast:net_repair"],
        vec!["sigil", "register", &da, "art", "asset", "bench7"],
        vec!["sigil", "attach", &da, "art", "asset", "bench7", "mark", "coast:net_repair"],
        vec!["sigil", "export", &da],
    ] {
        let (code, _, err) = scribe_cli(&args);
        assert_eq!(code, Some(0), "{} failed: {err}", args.join(" "));
    }

    // B imports A's export and redeclares A's mark: the build refuses the redeclaration, at the mark.
    let b = temp_dir("west");
    std::fs::create_dir_all(b.join("packages")).unwrap();
    copy_dir(&a.join("dist"), &b.join("packages/coast"));
    let mut doc = catalog_project();
    set(&mut doc, &["project", "id"], "game:west".into());
    set(&mut doc, &["project", "world_id"], "west".into());
    set(
        &mut doc,
        &["imports"],
        parse(r#"[{"package": "coast:pack", "version": "1", "path": "packages/coast"}]"#),
    );
    set(&mut doc, &["marks"], parse(MARK));
    write_project(&b, &doc);
    let built = Project::load(&b).unwrap().build();
    assert!(
        built.diagnostics().iter().any(|x| x.code == "CONFLICTING_DEFINITION" && x.path == "marks/coast:net_repair"),
        "{:?}",
        built.diagnostics()
    );

    // Without the redeclaration, B attaches A's mark to a reference of its own.
    set(&mut doc, &["marks"], parse("[]"));
    set(
        &mut doc,
        &["references"],
        parse(r#"[{"instance_id": "game", "namespace": "level", "local_id": "room1", "scope": "game:west"}]"#),
    );
    set(
        &mut doc,
        &["associations"],
        parse(
            r#"[{"reference": {"instance_id": "game", "namespace": "level", "local_id": "room1"}, "scope": "game:west", "symbol": {"kind": "mark", "id": "coast:net_repair"}}]"#,
        ),
    );
    write_project(&b, &doc);
    let p = Project::load(&b).unwrap();
    let built = p.build();
    assert_eq!(built.errors(), 0, "{:?}", built.diagnostics());

    // B's export embeds the pinned vocabulary, and the independent read resolves A's mark through it.
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    let sigil = files.iter().find(|f| f.file_name().unwrap().to_string_lossy().ends_with(".sigil.json")).unwrap();
    let file = parse(&std::fs::read_to_string(sigil).unwrap());
    assert_eq!(text(&file, "package_id"), "game:west");
    assert_eq!(file.get("marks").and_then(Value::as_list).map(<[Value]>::len), Some(0));
    let read = scribe::catalog::read_file(&file).unwrap();
    assert!(read.vocabulary.contains(SymbolKind::Mark, "coast:net_repair"));
    let found: Vec<String> = read.catalog.find(SymbolKind::Mark, "coast:net_repair").iter().map(|r| r.name()).collect();
    assert_eq!(found, vec!["game/level:room1"]);
    // The read catalog also refuses a redeclaration outright.
    let mut redeclared = file.clone();
    if let Value::Map(m) = &mut redeclared {
        m.insert("marks".into(), Value::List(vec!["coast:net_repair".into()]));
    }
    let problems = scribe::catalog::read_file(&redeclared).err().unwrap();
    assert!(problems.iter().any(|x| x.contains("an imported mark may not be redeclared")), "{problems:?}");
    let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&b));
}

/// SC-002 ("Reject ... redeclarations of imported marks") for a mark that reaches the project through an import's own
/// import: the project holds it as the pinned copy its import carries. Declaring it again does not make the project
/// its owner (guidance AA-021), so the redeclaration is refused at the mark as it is for a direct import.
#[test]
fn a_mark_imported_through_another_package_may_not_be_redeclared_either() {
    // A declares the mark; the quay imports A; the west imports the quay only.
    let a = temp_dir("pack-far");
    let mut doc_a = catalog_project();
    set(&mut doc_a, &["marks"], parse(MARK));
    write_project(&a, &doc_a);
    scribe::export(&a, &doc_a).unwrap();

    let quay = temp_dir("quay");
    copy_dir(&a.join("dist"), &quay.join("packages/coast"));
    let mut doc_quay = catalog_project();
    set(&mut doc_quay, &["project", "id"], "coast:quay".into());
    set(&mut doc_quay, &["project", "world_id"], "quay".into());
    set(&mut doc_quay, &["event_types"], parse(r#"[{"id": "quay:moored", "label": "Moored"}]"#));
    set(&mut doc_quay, &["imports"], parse(r#"[{"package": "coast:pack", "version": "1", "path": "packages/coast"}]"#));
    write_project(&quay, &doc_quay);
    scribe::export(&quay, &doc_quay).unwrap();

    let b = temp_dir("west-far");
    copy_dir(&quay.join("dist"), &b.join("packages/quay"));
    let mut doc = catalog_project();
    set(&mut doc, &["project", "id"], "game:west".into());
    set(&mut doc, &["project", "world_id"], "west".into());
    set(&mut doc, &["event_types"], parse("[]"));
    set(&mut doc, &["imports"], parse(r#"[{"package": "coast:quay", "version": "1", "path": "packages/quay"}]"#));
    set(&mut doc, &["marks"], parse(MARK));
    write_project(&b, &doc);
    let built = Project::load(&b).unwrap().build();
    let said: Vec<String> = built.diagnostics().iter().filter(|x| x.code == "CONFLICTING_DEFINITION" && x.path == "marks/coast:net_repair").map(|x| x.message.clone()).collect();
    assert_eq!(said.len(), 1, "{:?}", built.diagnostics());
    assert!(said[0].contains("declared by coast:pack") && said[0].contains("an imported mark may not be redeclared"), "{said:?}");
    let written = built.symbols.get("symbols").and_then(Value::as_list).unwrap().iter().find(|s| text(s, "id") == "coast:net_repair").cloned().unwrap();
    assert_eq!(text(&written, "owner"), "coast:pack", "the mark stays its owner's");
    assert!(scribe::export(&b, &doc).is_err() && !b.join("dist").exists(), "nothing is exported");
    let _ = (std::fs::remove_dir_all(&a), std::fs::remove_dir_all(&quay), std::fs::remove_dir_all(&b));
}

#[test]
fn a_project_without_marks_keeps_the_v2_symbol_file_and_no_sigil_export() {
    let dir = temp_dir("v2");
    write_project(&dir, &catalog_project());
    let p = Project::load(&dir).unwrap();
    let b = p.build();
    assert!(b.catalog.is_none());
    assert_eq!(b.symbols.get("format_version").and_then(Value::as_int), Some(2));
    // No sigil.json appears for a project that declares no catalog.
    let files = scribe::export(&p.dir, &p.doc).unwrap();
    assert!(files.iter().all(|f| !f.to_string_lossy().ends_with(".sigil.json")), "{:?}", files);
    // Declaring a mark moves the symbol file to version 3; removing it returns it to version 2.
    let mut doc = p.doc.clone();
    set(&mut doc, &["marks"], parse(MARK));
    assert_eq!(scribe::build(&doc).symbols.get("format_version").and_then(Value::as_int), Some(3));
    let mut doc = catalog_project();
    set(&mut doc, &["marks"], parse(MARK));
    let without = scribe::catalog::apply(None, &doc, &scribe::catalog::Edit::Unmark { id: "coast:net_repair".into() }).unwrap();
    assert_eq!(scribe::build(&without).symbols.get("format_version").and_then(Value::as_int), Some(2));
    let _ = std::fs::remove_dir_all(&dir);
}
#[test]
fn malformed_sections_and_unintended_scope_changes_are_refused(){
    let mut doc=catalog_project();
    set(&mut doc,&["associations"],parse(EDGE));
    assert!(scribe::build(&doc).errors()>0);
    set(&mut doc,&["associations"],Value::List(vec![parse(EDGE)]));
    set(&mut doc,&["marks"],parse(MARK));
    assert!(scribe::catalog::apply(None,&doc,&scribe::catalog::Edit::Unmark{id:"coast:net_repair".into()}).is_err());
}
