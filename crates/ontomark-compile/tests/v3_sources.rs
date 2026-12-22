//! Typed `sources` in the published output (ADR-VG-010 §5, §7), end to end: a
//! public page's sources reach `ontology.ttl` and `api/v3/pages`, and a source
//! that names a non-public page leaks neither that page's title nor its
//! identity into any file of the build.

use std::fs;
use std::path::{Path, PathBuf};

use ontomark_compile::build::{self, Scope};
use ontomark_compile::input::vocabulary::Vocabulary;
use ontomark_compile::profile::Profile;
use ontomark_compile::whelk::WhelkEl;

const B4: &str = "did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a";
const SECRET_TITLE: &str = "Zebra Hush Ledger";
const PIN: &str = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
const SECRET_URN: &str = "urn:visionflow:page:5ec2e7c0ffee";

fn profile() -> Profile {
    Profile::from_yaml(include_str!("../../../profiles/estate/profile.yaml")).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn ledger(title: &str, visibility: &str, urn: &str) -> String {
    format!(
        "---\ntype: Episode\ntitle: {title}\nstatus: approved\nvisibility: {visibility}\npage_resource: {urn}\nepisode-url: https://example.org/{urn}\nepisode-date: 2026-03-10\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\n# {title}\n\n- A claim.\n  <!-- assertion-fp: 32ebb74ef2751e32 -->\n"
    )
}

/// A vocabulary 3 repository whose public class cites a public ledger, a
/// brief, an external standard and a private ledger.
fn repo(dir: &Path) -> PathBuf {
    let root = dir.join("repo");
    write(
        &root,
        "ontology/vocabulary.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/vocabulary.yaml"),
    );
    write(
        &root,
        "ontology/attribution.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/attribution.yaml"),
    );
    write(
        &root,
        "knowledge/Cites.md",
        &format!(
            "---\ntype: Class\ntitle: Cites\nresource: urn:ngm:class:cites\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\nsources:\n- {{ id: a, resource: '[[Open Ledger]]', rel: origin }}\n- {{ id: b, resource: '[[{SECRET_TITLE}]]', rel: origin, locator: 'fp:32ebb74ef2751e32' }}\n- {{ id: c, resource: '{SECRET_URN}', rel: reference }}\n- {{ id: d, resource: '[[Open Brief]]', rel: derived-from, locator: 'sha256-v1:{PIN}' }}\n- {{ id: e, resource: 'https://example.org/spec', rel: standard }}\n---\nBody.\n"
        ),
    );
    write(
        &root,
        "working/Open Ledger.md",
        &ledger("Open Ledger", "public", "urn:visionflow:page:0be7a11c0de0"),
    );
    write(
        &root,
        &format!("working/{SECRET_TITLE}.md"),
        &ledger(SECRET_TITLE, "shared", SECRET_URN),
    );
    write(
        &root,
        "working/Open Brief.md",
        &format!(
            "---\ntype: Brief\ntitle: Open Brief\nstatus: draft\nvisibility: public\npage_resource: urn:visionflow:page:b21ef0000001\nscope: topic\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\n# Open Brief\n"
        ),
    );
    root
}

fn run_build(root: &Path, out: &Path) {
    let vocab = Vocabulary::load(root.join("ontology/vocabulary.yaml")).unwrap();
    let opts = build::Options {
        vault_root: root.join("knowledge"),
        out: out.to_path_buf(),
        repo_root: root.to_path_buf(),
        with_markdown_mirror: true,
        generated_at: Some("2026-11-25T10:00:00+00:00".to_owned()),
        source: Some(("0".repeat(40), false)),
        with_working_publish: true,
        redact_private_links: Some(true),
        private_names_local_preview: false,
        publish_out: Some(out.join("publish")),
        stale_after: None,
        scope: Scope::Public,
        certificate_out: None,
    };
    build::run(&opts, &profile(), &vocab, &WhelkEl).unwrap();
}

fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        if p.is_dir() {
            files(&p, out);
        } else {
            out.push(p);
        }
    }
}

#[test]
fn sources_reach_the_published_ontology_and_page_api_without_leaking_a_private_target() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(dir.path());
    let out = dir.path().join("out");
    run_build(&root, &out);

    let ttl = fs::read_to_string(out.join("data/ontology.ttl")).unwrap();
    assert!(
        ttl.contains("prov:hadPrimarySource <urn:visionflow:page:0be7a11c0de0>"),
        "{ttl}"
    );
    assert!(
        ttl.contains("prov:wasDerivedFrom <urn:visionflow:page:b21ef0000001>"),
        "{ttl}"
    );
    assert!(
        ttl.contains("dc:source <https://example.org/spec>"),
        "{ttl}"
    );
    assert!(
        ttl.contains(&format!("vc:sourceLocator \"sha256-v1:{PIN}\"")),
        "{ttl}"
    );

    let page: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("api/v3/pages/cites.json")).unwrap()).unwrap();
    let ids: Vec<&str> = page["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["a", "d", "e"], "{page}");
    let legacy: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("api/pages/cites.json")).unwrap()).unwrap();
    assert!(legacy.get("sources").is_none(), "{legacy}");

    // The whole output tree: neither the private page's title nor its identity
    // appears anywhere, in any artefact or mirror.
    let mut all = Vec::new();
    files(&out, &mut all);
    assert!(all.len() > 20, "{} files", all.len());
    for path in all {
        let bytes = fs::read(&path).unwrap();
        let text = String::from_utf8_lossy(&bytes);
        for needle in [SECRET_TITLE, "5ec2e7c0ffee", "zebra-hush-ledger"] {
            assert!(!text.contains(needle), "{} leaks {needle}", path.display());
        }
    }
}

/// S1: a citation by `urn:visionflow:page:` is redacted by the same rule as the
/// same citation by wikilink: a private target is withheld whatever the
/// `rel`, a public one survives, and nothing private reaches any output file.
#[test]
fn a_page_urn_citation_is_redacted_exactly_like_a_wikilink() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(dir.path());
    write(
        &root,
        "knowledge/Cites By Urn.md",
        &format!(
            "---\ntype: Class\ntitle: Cites By Urn\nresource: urn:ngm:class:cites-by-urn\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\nsources:\n- {{ id: a, resource: 'urn:visionflow:page:0be7a11c0de0', rel: origin }}\n- {{ id: b, resource: '{SECRET_URN}', rel: origin, locator: 'fp:32ebb74ef2751e32' }}\n- {{ id: c, resource: '{SECRET_URN}', rel: derived-from, locator: 'sha256-v1:{PIN}' }}\n- {{ id: d, resource: 'urn:visionflow:page:b21ef0000001', rel: derived-from, locator: 'sha256-v1:{PIN}' }}\n---\nBody.\n"
        ),
    );
    let out = dir.path().join("out");
    run_build(&root, &out);
    let page: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("api/v3/pages/cites-by-urn.json")).unwrap())
            .unwrap();
    let ids: Vec<&str> = page["sources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        ["a", "d"],
        "public urns survive, private ones do not: {page}"
    );
    let mut all = Vec::new();
    files(&out, &mut all);
    for path in all {
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        for needle in [SECRET_TITLE, "5ec2e7c0ffee", "zebra-hush-ledger"] {
            assert!(!text.contains(needle), "{} leaks {needle}", path.display());
        }
    }
}

/// A public class with one open and one closed statement.
fn statements_repo(dir: &Path) -> PathBuf {
    let root = dir.join("repo");
    write(
        &root,
        "ontology/vocabulary.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/vocabulary.yaml"),
    );
    write(
        &root,
        "ontology/attribution.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/attribution.yaml"),
    );
    for (name, extra) in [("New", ""), ("Old", ""), ("Hidden", "public: false\n")] {
        let public = if extra.is_empty() {
            "public: true\n"
        } else {
            extra
        };
        write(
            &root,
            &format!("knowledge/{name}.md"),
            &format!("---\ntype: Class\ntitle: {name}\nresource: urn:ngm:class:{}\n{public}status: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\nBody.\n", name.to_lowercase()),
        );
    }
    write(
        &root,
        "knowledge/Subject.md",
        &format!(
            "---\ntype: Class\ntitle: Subject\nresource: urn:ngm:class:subject\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\nrequires: ['[[New]]']\nsources:\n- {{ id: iso, resource: 'https://example.org/spec', rel: standard }}\nstatements:\n- {{ key: requires, value: '[[New]]', valid-from: 2022-10-25T00:00:00Z }}\n- {{ key: requires, value: '[[Old]]', valid-from: 2013-10-01T00:00:00Z, valid-to: 2022-10-25T00:00:00Z, reason: world-changed, replaced-by: '[[New]]', at: 2026-11-21T10:00:00Z, by: {B4}, sources: [iso] }}\n- {{ key: requires, value: '[[Hidden]]', valid-from: 2001-01-01T00:00:00Z, valid-to: 2002-01-01T00:00:00Z, reason: world-changed, at: 2026-11-21T10:00:00Z, by: {B4} }}\n---\nBody.\n"
        ),
    );
    write(&root, "working/Note.md", &format!("---\ntype: Note\ntitle: Note\nstatus: draft\nvisibility: shared\npage_resource: urn:visionflow:page:0a0a0a0a0a0a\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\nx\n"));
    root
}

#[test]
fn open_statements_annotate_the_ontology_and_closed_ones_go_to_history_only() {
    let dir = tempfile::tempdir().unwrap();
    let root = statements_repo(dir.path());
    let out = dir.path().join("out");
    run_build(&root, &out);

    let ttl = fs::read_to_string(out.join("data/ontology.ttl")).unwrap();
    assert!(
        ttl.contains("vc:validFrom \"2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp"),
        "{ttl}"
    );
    assert!(ttl.contains("owl:annotatedTarget ngm:new"), "{ttl}");
    assert!(
        !ttl.contains("2013-10-01")
            && !ttl.contains("2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp ;\n    vc:validUntil"),
        "{ttl}"
    );
    assert!(!ttl.contains("vc:validUntil \"2022"), "{ttl}");

    let history = fs::read_to_string(out.join("data/history.ttl")).unwrap();
    assert!(history.contains("rdf:object ngm:old"), "{history}");
    assert!(
        history.contains("vc:validUntil \"2022-10-25T00:00:00Z\""),
        "{history}"
    );
    assert!(history.contains("dc:isReplacedBy ngm:new"), "{history}");
    assert!(
        history.contains("dc:source <https://example.org/spec>"),
        "{history}"
    );
    assert!(history.contains(B4), "{history}");
    // The closed statement about a non-public value never reaches any file.
    let mut all = Vec::new();
    files(&out, &mut all);
    for path in all {
        let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
        assert!(
            !text.contains("ngm:hidden") && !text.contains("urn:ngm:class:hidden"),
            "{}",
            path.display()
        );
    }
}

const JOURNAL_DATE: &str = "2031-02-17";
const JOURNAL_TITLE: &str = "Walrus Hush Diary";
const JOURNAL_URN: &str =
    "urn:visionflow:page:8aa930221c5f944df437f72efd164b1665111a62c7ae2e4c7446bd323abdc8a1";

/// A public class that cites a journal by every route a source can: `origin`
/// by urn, `evidence` and `derived-from` by wikilink (with `at` and `locator`),
/// a statement that cites it, and a body link. The journal carries a title and
/// a date found nowhere else.
fn journal_repo(dir: &Path, with_working: bool) -> PathBuf {
    let root = dir.join("repo");
    // With the journal in the build its links are links to a private page; with
    // no working vault they would be the author's own words, not the journal's.
    let body = if with_working {
        format!("See [[{JOURNAL_DATE}]] and [[{JOURNAL_TITLE}]].")
    } else {
        "Body.".to_owned()
    };
    write(
        &root,
        "ontology/vocabulary.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/vocabulary.yaml"),
    );
    write(
        &root,
        "ontology/attribution.yaml",
        include_str!("../../ontomark-cli/tests/vocab-v3-vault/ontology/attribution.yaml"),
    );
    write(
        &root,
        "knowledge/Cites Journal.md",
        &format!(
            "---\ntype: Class\ntitle: Cites Journal\nresource: urn:ngm:class:cites-journal\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\nsources:\n- {{ id: day-{JOURNAL_DATE}, resource: '{JOURNAL_URN}', rel: origin, at: '{JOURNAL_DATE}T09:00:00Z', locator: 'line 3' }}\n- {{ id: b, resource: '[[{JOURNAL_DATE}]]', rel: evidence, at: '{JOURNAL_DATE}', locator: 'line 4' }}\n- {{ id: c, resource: '[[{JOURNAL_DATE}]]', rel: derived-from }}\n- {{ id: d, resource: 'https://example.org/spec', rel: standard }}\nstatements:\n- {{ key: requires, value: '[[Old Thing]]', valid-from: 2001-01-01T00:00:00Z, valid-to: 2002-01-01T00:00:00Z, reason: world-changed, at: 2026-11-21T10:00:00Z, by: {B4}, sources: [day-{JOURNAL_DATE}, d] }}\n---\n{body}\n"
        ),
    );
    write(
        &root,
        "knowledge/Old Thing.md",
        &format!("---\ntype: Class\ntitle: Old Thing\nresource: urn:ngm:class:old-thing\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\nBody.\n"),
    );
    if with_working {
        write(
            &root,
            &format!("working/journals/{JOURNAL_DATE}.md"),
            &format!(
                "---\ntype: Journal\ntitle: {JOURNAL_TITLE}\nstatus: draft\nvisibility: public\npage_resource: {JOURNAL_URN}\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\n---\n- a private thought\n"
            ),
        );
    }
    root
}

/// Item 2, privacy: a journal is never public, even one that says
/// `visibility: public`, so a public page's sources that cite it are withheld
/// from every published output, with their `at` and `locator`; and the build
/// that cannot see the journal at all publishes none of it either.
#[test]
fn a_public_page_citing_a_journal_publishes_none_of_it() {
    for with_working in [true, false] {
        let dir = tempfile::tempdir().unwrap();
        let root = journal_repo(dir.path(), with_working);
        let out = dir.path().join("out");
        run_build(&root, &out);

        let page: serde_json::Value =
            serde_json::from_slice(&fs::read(out.join("api/v3/pages/cites-journal.json")).unwrap())
                .unwrap();
        let ids: Vec<&str> = page["sources"]
            .as_array()
            .map(|a| a.iter().map(|s| s["id"].as_str().unwrap()).collect())
            .unwrap_or_default();
        assert_eq!(ids, ["d"], "only the external standard survives: {page}");
        let ttl = fs::read_to_string(out.join("data/ontology.ttl")).unwrap();
        assert!(
            ttl.contains("dc:source <https://example.org/spec>"),
            "{ttl}"
        );

        // The staged page names no withheld id, not even in a statement's
        // `sources` list, which keeps the external one.
        let staged = fs::read_to_string(out.join("publish/pages/Cites Journal.md")).unwrap();
        assert!(!staged.contains("day-"), "{staged}");
        assert!(staged.contains("sources:\n  - d\n"), "{staged}");
        // The closed statement reached history.ttl with its external source only.
        let history = fs::read_to_string(out.join("data/history.ttl")).unwrap();
        assert!(
            history.contains("dc:source <https://example.org/spec>"),
            "{history}"
        );

        let mut all = Vec::new();
        files(&out, &mut all);
        assert!(all.len() > 20, "{} files", all.len());
        for path in all {
            let text = String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned();
            for needle in [
                JOURNAL_URN,
                "8aa930221c5f944d",
                JOURNAL_TITLE,
                JOURNAL_DATE,
                "line 3",
                "line 4",
            ] {
                // The body's own `[[...]]` link text is redacted to plain text
                // by the link rules, so even the title and the date are gone.
                assert!(
                    !text.contains(needle),
                    "working={with_working}: {} leaks {needle}",
                    path.display()
                );
            }
        }
    }
}
