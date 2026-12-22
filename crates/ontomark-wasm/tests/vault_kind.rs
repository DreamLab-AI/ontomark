//! The vault kind is supplied by the caller, never inferred from
//! the path, and an unknown kind fails closed.

use ontomark_model::{DocId, Profile as _};
use ontomark_parse::Document;
use ontomark_wasm::engine::Engine;
use ontomark_wasm::profile::{ProfileId, VaultKind};

fn page(fields: &str) -> Document {
    Document::parse(format!(
        "---\ntype: Class\nresource: urn:ngm:class:x\n{fields}---\nBody.\n"
    ))
}

fn public(vault: VaultKind, path: &str, fields: &str) -> bool {
    ProfileId::Estate
        .profile_in(vault)
        .is_public_at(&DocId::new(path), &page(fields))
}

const FLAG: &str = "public: true\n";
const FLAG_AND_VISIBILITY: &str = "public: true\nvisibility: public\n";
const VISIBILITY_ONLY: &str = "visibility: public\n";

#[test]
fn a_working_vault_opened_alone_is_judged_by_the_working_rule() {
    assert!(!public(VaultKind::Working, "Note.md", FLAG));
    assert!(!public(VaultKind::Working, "sub/Note.md", FLAG));
    assert!(public(VaultKind::Working, "Note.md", VISIBILITY_ONLY));
    assert!(public(VaultKind::Working, "Note.md", FLAG_AND_VISIBILITY));
    // A folder called `knowledge` inside a working vault is only a folder.
    assert!(!public(VaultKind::Working, "knowledge/Note.md", FLAG));
}

#[test]
fn a_knowledge_vault_opened_alone_is_judged_by_the_knowledge_rule() {
    assert!(public(VaultKind::Knowledge, "Note.md", FLAG));
    assert!(public(VaultKind::Knowledge, "/Note.md", FLAG));
    assert!(public(VaultKind::Knowledge, "./Note.md", FLAG));
    assert!(!public(
        VaultKind::Knowledge,
        "journals/2031-02-03.md",
        FLAG
    ));
    assert!(!public(VaultKind::Knowledge, "misc/Note.md", FLAG));
    // A folder called `working` inside a knowledge vault is only a folder.
    assert!(public(VaultKind::Knowledge, "working/Note.md", FLAG));
    assert!(!public(VaultKind::Knowledge, "../Note.md", FLAG));
}

#[test]
fn an_unknown_vault_is_public_only_under_both_rules() {
    // The old entry point: no kind supplied.
    assert_eq!(VaultKind::default(), VaultKind::Unknown);
    assert!(!public(VaultKind::Unknown, "Note.md", FLAG), "flag alone");
    assert!(!public(VaultKind::Unknown, "Note.md", VISIBILITY_ONLY));
    assert!(public(VaultKind::Unknown, "Note.md", FLAG_AND_VISIBILITY));
    assert!(!public(VaultKind::Unknown, "/Note.md", FLAG));
    assert!(!public(VaultKind::Unknown, "./Note.md", FLAG));
    assert!(public(VaultKind::Unknown, "./Note.md", FLAG_AND_VISIBILITY));
    // The prefixes the engine used to infer a kind from stay stricter, not looser.
    assert!(!public(VaultKind::Unknown, "working/Note.md", FLAG));
    assert!(public(
        VaultKind::Unknown,
        "working/Note.md",
        FLAG_AND_VISIBILITY
    ));
    assert!(!public(
        VaultKind::Unknown,
        "knowledge/journals/x.md",
        FLAG_AND_VISIBILITY
    ));
    assert!(!public(
        VaultKind::Unknown,
        "../Note.md",
        FLAG_AND_VISIBILITY
    ));
}

#[test]
fn a_repository_root_says_which_vault_by_its_first_segment() {
    use VaultKind::Repository as R;
    assert!(!public(R, "working/Note.md", FLAG));
    assert!(public(R, "working/Note.md", VISIBILITY_ONLY));
    assert!(public(R, "knowledge/Note.md", FLAG));
    assert!(!public(R, "knowledge/journals/x.md", FLAG));
    assert!(!public(R, "knowledge/misc/x.md", FLAG));
    // A leading `/` or `./` does not change the verdict.
    for path in [
        "/working/Note.md",
        "./working/Note.md",
        "//./working/Note.md",
    ] {
        assert!(!public(R, path, FLAG), "{path}");
        assert!(public(R, path, VISIBILITY_ONLY), "{path}");
    }
    for path in ["/knowledge/Note.md", "./knowledge/Note.md"] {
        assert!(public(R, path, FLAG), "{path}");
    }
    // A page outside both vaults has no kind: not public.
    assert!(!public(R, "Note.md", FLAG_AND_VISIBILITY));
    assert!(!public(R, "/Note.md", FLAG_AND_VISIBILITY));
    assert!(!public(R, "./Note.md", FLAG_AND_VISIBILITY));
    assert!(!public(R, "other/Note.md", FLAG_AND_VISIBILITY));
    // `..` is refused, however it is placed.
    assert!(!public(R, "../knowledge/Note.md", FLAG));
    assert!(!public(R, "knowledge/../Note.md", FLAG));
}

#[test]
fn the_two_yaml_readings_must_agree() {
    // This crate's reader keeps the page and reads `public: true`;
    // `serde_norway` refuses the block (a control character).
    let fields = "public: true\nnote: \u{7f}\n";
    assert!(!public(VaultKind::Knowledge, "Note.md", fields));
    assert!(!public(VaultKind::Unknown, "Note.md", fields));
    assert!(public(VaultKind::Knowledge, "Note.md", FLAG));
}

#[test]
fn the_generic_profile_still_publishes_everything() {
    let p = ProfileId::Generic.profile_in(VaultKind::Unknown);
    assert!(p.is_public_at(&DocId::new("Note.md"), &page("")));
}

fn load(engine: &mut Engine, extra: &str) -> String {
    engine.handle_json(&format!(
        r#"{{"kind":"load","generation":1,"profile":"estate"{extra},"files":[{{"path":"Note.md","text":"---\ntype: Class\nresource: urn:ngm:class:x\n---\n"}}]}}"#
    ))
}

#[test]
fn the_old_load_request_still_works_and_its_reply_is_unchanged() {
    let mut engine = Engine::new();
    assert!(load(&mut engine, "").contains(r#""ok":true"#));
    let index = engine.handle_json(r#"{"kind":"index","generation":1}"#);
    // A host that does not say which vault it opened gets the reply it always
    // got: the key appears only once the host has named the vault.
    assert!(!index.contains(r#""vault":"#), "{index}");
}

#[test]
fn load_and_set_profile_carry_the_vault_kind() {
    let mut engine = Engine::new();
    assert!(load(&mut engine, r#","vault":"working""#).contains(r#""ok":true"#));
    let index = engine.handle_json(r#"{"kind":"index","generation":1}"#);
    assert!(index.contains(r#""vault":"working""#), "{index}");
    // A switch of profile that names no vault keeps the vault.
    let _ = engine.handle_json(r#"{"kind":"set_profile","generation":2,"profile":"estate"}"#);
    let index = engine.handle_json(r#"{"kind":"index","generation":2}"#);
    assert!(index.contains(r#""vault":"working""#), "{index}");
    let _ = engine.handle_json(
        r#"{"kind":"set_profile","generation":3,"profile":"estate","vault":"repository"}"#,
    );
    let index = engine.handle_json(r#"{"kind":"index","generation":3}"#);
    assert!(index.contains(r#""vault":"repository""#), "{index}");
    let bad =
        engine.handle_json(r#"{"kind":"load","generation":4,"vault":"elsewhere","files":[]}"#);
    assert!(bad.contains(r#""code":"bad_request""#), "{bad}");
}
