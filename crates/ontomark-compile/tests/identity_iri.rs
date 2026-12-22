//! A page's own identifier reaches the Turtle as written or the build refuses
//! it; a cited URL is percent-encoded (`iri::encode_iri`); and the emitted
//! Turtle is parsed strictly before anything is written, so "the Turtle is
//! always valid" is enforced, not asserted
//! (`resource: urn:ngm:class:bad[1]` passed `validate` and `build`, and
//! `ontology.ttl` carried `<https://narrativegoldmine.com/class/bad[1]>`).

use std::fs;
use std::path::{Path, PathBuf};

use ontomark_compile::build::{self, Scope};
use ontomark_compile::check::validate;
use ontomark_compile::input::page::{Vault, VaultKind};
use ontomark_compile::input::vocabulary::Vocabulary;
use ontomark_compile::ir::model::Corpus;
use ontomark_compile::profile::Profile;
use ontomark_compile::whelk::WhelkEl;

const B4: &str = "did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a";

fn profile() -> Profile {
    Profile::from_yaml(include_str!("../../../profiles/estate/profile.yaml")).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// A class page whose own frontmatter carries `fields` (one `key: value` per
/// line) in place of the usual `resource`.
fn class(fields: &str, extra: &str) -> String {
    format!(
        "---\ntype: Class\npublic: true\nstatus: stable\n{fields}generated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n{extra}---\nBody.\n"
    )
}

/// A repository with the v3 test vocabulary (plus `extra_vocab`) and the
/// given knowledge pages.
fn repo(dir: &Path, pages: &[(&str, String)], extra_vocab: &str) -> PathBuf {
    let root = dir.join("repo");
    write(
        &root,
        "ontology/vocabulary.yaml",
        &format!(
            "{}{extra_vocab}",
            include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/vocabulary.yaml")
        ),
    );
    write(
        &root,
        "ontology/attribution.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/attribution.yaml"),
    );
    write(
        &root,
        "knowledge/Root.md",
        &class("resource: urn:ngm:class:root\n", ""),
    );
    for (name, text) in pages {
        write(&root, &format!("knowledge/{name}.md"), text);
    }
    root
}

fn options(root: &Path, out: &Path) -> build::Options {
    build::Options {
        vault_root: root.join("knowledge"),
        out: out.to_path_buf(),
        repo_root: root.to_path_buf(),
        with_markdown_mirror: false,
        generated_at: Some("2026-11-25T10:00:00+00:00".to_owned()),
        source: Some(("0".repeat(40), false)),
        with_working_publish: false,
        redact_private_links: Some(true),
        private_names_local_preview: false,
        publish_out: None,
        stale_after: None,
        scope: Scope::Public,
        certificate_out: None,
    }
}

fn build(root: &Path, out: &Path) -> Result<(), String> {
    let vocab = Vocabulary::load(root.join("ontology/vocabulary.yaml")).unwrap();
    build::run(&options(root, out), &profile(), &vocab, &WhelkEl)
        .map(|_| ())
        .map_err(|e| format!("{e:#}"))
}

/// The `(code, page, message)` of every error `validate` reports.
fn errors(root: &Path, kind: VaultKind, folder: &str) -> Vec<(String, String, String)> {
    let vocab = Vocabulary::load(root.join("ontology/vocabulary.yaml")).unwrap();
    let vault = Vault::load(root.join(folder), kind).unwrap();
    let corpus = Corpus::build(&vault, &vocab);
    validate::validate(&profile(), &vault, &corpus, &vocab)
        .errors()
        .iter()
        .map(|f| (f.code.clone(), f.path.clone(), f.message.clone()))
        .collect()
}

fn identity_errors(found: &[(String, String, String)]) -> Vec<&(String, String, String)> {
    found
        .iter()
        .filter(|(code, _, _)| code == "INVALID_IDENTITY_IRI")
        .collect()
}

#[test]
fn a_class_whose_own_resource_is_not_an_iri_is_refused_by_validate_and_build() {
    // The bad class, and a page that requires it.
    let dir = tempfile::tempdir().unwrap();
    let root = repo(
        dir.path(),
        &[
            ("Bad Iri", class("resource: 'urn:ngm:class:bad[1]'\n", "")),
            (
                "Needs Bad",
                class(
                    "resource: urn:ngm:class:needs-bad\n",
                    "requires: ['[[Bad Iri]]']\n",
                ),
            ),
        ],
        "",
    );
    let found = errors(&root, VaultKind::Knowledge, "knowledge");
    let bad = identity_errors(&found);
    assert_eq!(bad.len(), 1, "{found:?}");
    assert_eq!(bad[0].1, "Bad Iri");
    assert!(bad[0].2.contains("`resource`"), "{}", bad[0].2);
    assert!(bad[0].2.contains("urn:ngm:class:bad[1]"), "{}", bad[0].2);
    // The message offers the encoded spelling, but nothing is rewritten.
    assert!(
        bad[0].2.contains("urn:ngm:class:bad%5B1%5D"),
        "{}",
        bad[0].2
    );

    let out = dir.path().join("out");
    let err = build(&root, &out).unwrap_err();
    assert!(err.contains("INVALID_IDENTITY_IRI"), "{err}");
    assert!(err.contains("Bad Iri"), "{err}");
    assert!(
        !out.join("data/ontology.ttl").exists(),
        "nothing is written"
    );
}

#[test]
fn every_identifier_a_page_owns_is_checked() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(
        dir.path(),
        &[
            // A space, and a stray `<`, in `resource`.
            ("Spaced", class("resource: 'urn:ngm:class:two words'\n", "")),
            ("Angled", class("resource: 'urn:ngm:class:a<b'\n", "")),
            // No `resource`: the IRI is the namespace and `slug`.
            ("Slugged", class("slug: 'bad slug'\n", "")),
            // A `page_resource` that is not an IRI.
            (
                "Paged",
                class(
                    "resource: urn:ngm:class:paged\npage_resource: 'urn:visionflow:page:a b'\n",
                    "",
                ),
            ),
            // Controls: valid, and already encoded.
            ("Fine", class("resource: urn:ngm:class:fine\n", "")),
            ("Encoded", class("resource: urn:ngm:class:a%5B1%5D\n", "")),
        ],
        "",
    );
    let found = errors(&root, VaultKind::Knowledge, "knowledge");
    let mut pages: Vec<&str> = identity_errors(&found)
        .iter()
        .map(|(_, page, _)| page.as_str())
        .collect();
    pages.sort_unstable();
    assert_eq!(pages, ["Angled", "Paged", "Slugged", "Spaced"], "{found:?}");
    let paged = identity_errors(&found)
        .into_iter()
        .find(|(_, page, _)| page == "Paged")
        .unwrap();
    assert!(paged.2.contains("`page_resource`"), "{}", paged.2);
}

#[test]
fn a_working_pages_own_identifier_is_checked_too() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(dir.path(), &[], "");
    write(
        &root,
        "working/Bad Note.md",
        &format!(
            "---\ntype: Note\nstatus: draft\npage_resource: 'urn:visionflow:page:bad[2]'\nvisibility: public\ngenerated: {{ by: {B4}, at: '2026-12-01T00:00:00Z' }}\n---\nA note.\n"
        ),
    );
    let found = errors(&root, VaultKind::Working, "working");
    let bad = identity_errors(&found);
    assert_eq!(bad.len(), 1, "{found:?}");
    assert_eq!(bad[0].1, "Bad Note");
}

#[test]
fn the_build_refuses_turtle_a_strict_parser_refuses() {
    // An IRI that no page owns and no validation rule sees: the vocabulary's
    // own long-tail table. The strict parse of the emitted Turtle catches it.
    let dir = tempfile::tempdir().unwrap();
    let root = repo(
        dir.path(),
        &[(
            "Uses Tail",
            class(
                "resource: urn:ngm:class:uses-tail\n",
                "is-a: ['[[Long Tail Thing]]']\n",
            ),
        )],
        "tail_iris:\n  Long Tail Thing: 'https://example.org/long tail'\n",
    );
    let out = dir.path().join("out");
    let err = build(&root, &out).unwrap_err();
    assert!(err.contains("TURTLE_INVALID"), "{err}");
    assert!(err.contains("data/ontology.ttl"), "{err}");
    assert!(
        !out.join("data/ontology.ttl").exists(),
        "nothing is written"
    );
}

#[test]
fn a_clean_corpus_still_builds_and_its_turtle_parses_strictly() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(
        dir.path(),
        &[(
            "Child",
            class(
                "resource: urn:ngm:class:child\n",
                "is-a: ['[[Root]]']\nsources:\n  - { id: s, resource: 'https://papers.example.org/list?author[0]=17' }\n",
            ),
        )],
        "",
    );
    let out = dir.path().join("out");
    build(&root, &out).unwrap();
    for name in [
        "data/ontology.ttl",
        "data/history.ttl",
        "data/ontology-inferred.ttl",
    ] {
        let text = fs::read_to_string(out.join(name)).unwrap();
        for t in oxttl::TurtleParser::new().for_slice(text.as_bytes()) {
            t.unwrap_or_else(|e| panic!("{name}: {e}"));
        }
    }
}
