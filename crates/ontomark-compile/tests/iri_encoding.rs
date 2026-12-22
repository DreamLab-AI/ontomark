//! A page's source and statement values reach `ontology.ttl`, `history.ttl`
//! and the JSON-LD as valid IRIs or not at all (a source URL that
//! holds `[` and `]` was once written between `<` and `>` as it stood, and a
//! strict Turtle parser refused the file).

use std::fs;
use std::path::{Path, PathBuf};

use ontomark_compile::build::{self, okf, turtle, Scope};
use ontomark_compile::input::page::{Vault, VaultKind};
use ontomark_compile::input::vocabulary::Vocabulary;
use ontomark_compile::ir::projection;
use ontomark_compile::iri::{encode_iri, IriError};
use ontomark_compile::jsonld::to_jsonld_string;
use ontomark_compile::profile::Profile;
use ontomark_compile::whelk::WhelkEl;

const B4: &str = "did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a";
const REPORTED: &str = "https://papers.example.org/list?author[0]=17";

#[test]
fn the_reported_value_is_percent_encoded() {
    assert_eq!(
        encode_iri(REPORTED).as_deref(),
        Ok("https://papers.example.org/list?author%5B0%5D=17")
    );
}

#[test]
fn an_already_encoded_value_is_unchanged() {
    for ok in [
        "https://papers.example.org/list?author%5B0%5D=17",
        "https://wiki.example.org/Anchor%27s_first_rule",
        "https://example.org/a%20b",
    ] {
        assert_eq!(encode_iri(ok).as_deref(), Ok(ok));
    }
}

#[test]
fn a_mixed_value_encodes_only_what_is_not_yet_encoded() {
    assert_eq!(
        encode_iri("https://x.example/a%20b[1]?q=%5B%5D[2]#f[3]").as_deref(),
        Ok("https://x.example/a%20b%5B1%5D?q=%5B%5D%5B2%5D#f%5B3%5D")
    );
}

#[test]
fn a_valid_iri_is_returned_byte_for_byte() {
    for ok in [
        "https://papers.example.org/reports/report-17-on-anchors.pdf",
        "https://wiki.example.org/Anchor_(ships,_moorings_and_buoys)",
        "https://papers.example.org/10.9999/abc.def1234",
        "https://example.org/a?b=c&d=e#frag",
        "http://[2001:db8::1]:8080/path?x=1",
        "https://example.org/caf\u{e9}",
        "urn:ngm:class:public-anchor",
        "urn:visionflow:page:0be7a11c0de0",
        "did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a",
        "mailto:someone@example.org",
        "https://example.org/a~b_c-d.e",
    ] {
        assert_eq!(encode_iri(ok).as_deref(), Ok(ok), "{ok}");
    }
}

#[test]
fn square_brackets_in_an_ipv6_host_are_kept_and_elsewhere_encoded() {
    assert_eq!(
        encode_iri("http://[2001:db8::1]/a[0]").as_deref(),
        Ok("http://[2001:db8::1]/a%5B0%5D")
    );
}

#[test]
fn every_character_outside_the_iriref_production_is_encoded() {
    assert_eq!(
        encode_iri("https://x.example/a b<c>d\"e{f}g|h^i`j\\k").as_deref(),
        Ok("https://x.example/a%20b%3Cc%3Ed%22e%7Bf%7Dg%7Ch%5Ei%60j%5Ck")
    );
    // The SICI form of DOI can carry angle brackets.
    assert_eq!(
        encode_iri("https://doi.org/10.9999/(SICI)0000-0001(199901)12:6<34::AID-XYZ5>3.0.CO;2-6")
            .as_deref(),
        Ok("https://doi.org/10.9999/(SICI)0000-0001(199901)12:6%3C34::AID-XYZ5%3E3.0.CO;2-6")
    );
}

#[test]
fn a_space_in_a_hierarchical_iri_is_encoded_and_elsewhere_refused() {
    assert_eq!(
        encode_iri("https://x.example/a b").as_deref(),
        Ok("https://x.example/a%20b")
    );
    // Without `//` a space means the text is a title, not a URL.
    assert_eq!(encode_iri("urn:a b"), Err(IriError::Whitespace));
    assert_eq!(encode_iri("ISO 27001: 2022"), Err(IriError::NoScheme));
}

#[test]
fn a_stray_percent_sign_is_encoded() {
    assert_eq!(
        encode_iri("https://x.example/100%").as_deref(),
        Ok("https://x.example/100%25")
    );
}

#[test]
fn values_that_cannot_be_an_iri_are_refused() {
    assert_eq!(encode_iri(""), Err(IriError::NoScheme));
    assert_eq!(encode_iri("no-scheme"), Err(IriError::NoScheme));
    assert_eq!(encode_iri("urn:"), Err(IriError::NoScheme));
    assert_eq!(
        encode_iri("https://x.example/a\u{0}b"),
        Err(IriError::Control)
    );
    assert!(matches!(
        encode_iri("https://exa mple.org/"),
        Err(IriError::Invalid(_))
    ));
    assert!(matches!(
        encode_iri("https://[::1/"),
        Err(IriError::Invalid(_))
    ));
}

#[test]
fn encoding_is_idempotent() {
    for v in [REPORTED, "https://x.example/a b<c>", "http://[::1]/a[0]"] {
        let once = encode_iri(v).unwrap();
        assert_eq!(encode_iri(&once).as_deref(), Ok(once.as_str()));
    }
}

// ---------------------------------------------------------------- end to end

fn profile() -> Profile {
    Profile::from_yaml(include_str!("../../../profiles/estate/profile.yaml")).unwrap()
}

fn write(root: &Path, rel: &str, text: &str) {
    let path = root.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

fn repo(dir: &Path, extra: &str) -> PathBuf {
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
            "---\ntype: Class\ntitle: Cites\nresource: urn:ngm:class:cites\npublic: true\nstatus: stable\ngenerated:\n  by: {B4}\n  at: 2026-11-01T00:00:00Z\nsources:\n\
- {{ id: a, resource: '{REPORTED}' }}\n\
- {{ id: b, resource: 'https://papers.example.org/list?author%5B0%5D=17', rel: standard }}\n\
- {{ id: c, resource: 'https://www.iso.org/standard/27001' }}\n\
- {{ id: d, resource: 'https://x.example/a b', rel: standard }}\n\
- {{ id: e, resource: 'https://doi.org/10.9999/(SICI)0000-0001(199901)12:6<34::AID-XYZ5>3.0.CO;2-6' }}\n\
{extra}---\nBody.\n"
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

#[test]
fn the_emitted_turtle_and_jsonld_parse_strictly_and_carry_the_encoded_values() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(dir.path(), "");
    let out = dir.path().join("out");
    run_build(&root, &out);

    let ttl = fs::read_to_string(out.join("data/ontology.ttl")).unwrap();
    // oxttl is strict unless `lenient()` is asked for; IRIs are validated.
    let mut triples = 0usize;
    for t in oxttl::TurtleParser::new().for_slice(ttl.as_bytes()) {
        t.unwrap_or_else(|e| panic!("strict Turtle parse failed: {e}\n{ttl}"));
        triples += 1;
    }
    assert!(triples > 0);

    assert!(
        ttl.contains("dc:source <https://papers.example.org/list?author%5B0%5D=17>"),
        "{ttl}"
    );
    assert!(
        ttl.contains("<https://www.iso.org/standard/27001>"),
        "{ttl}"
    );
    assert!(ttl.contains("<https://x.example/a%20b>"), "{ttl}");
    assert!(ttl.contains("6%3C34::AID-XYZ5%3E3.0"), "{ttl}");
    assert!(!ttl.contains("author[0]"), "{ttl}");

    for name in ["data/history.ttl"] {
        let text = fs::read_to_string(out.join(name)).unwrap();
        for t in oxttl::TurtleParser::new().for_slice(text.as_bytes()) {
            t.unwrap_or_else(|e| panic!("strict parse of {name} failed: {e}"));
        }
    }
    // The JSON-LD view is serialised from the same graph; parse it strictly.
    let vocab = Vocabulary::load(root.join("ontology/vocabulary.yaml")).unwrap();
    let vault = Vault::load(root.join("knowledge"), VaultKind::Knowledge).unwrap();
    let links = ontomark_compile::build::redact::PrivateLinks::new_with(&[&vault], Some(&vocab));
    let corpus = projection::project_vault_with_links(
        &profile(),
        &vault,
        &vocab,
        &Default::default(),
        &links,
    )
    .unwrap();
    let graph = turtle::build_graph(&profile(), &corpus, &vocab, true);
    let ld_text = to_jsonld_string(&graph, &okf::context(&profile(), &vocab));
    for t in oxjsonld::JsonLdParser::new().for_slice(&ld_text) {
        t.unwrap_or_else(|e| panic!("JSON-LD parse failed: {e}"));
    }
    assert!(ld_text.contains("author%5B0%5D=17"));
    assert!(!ld_text.contains("author[0]"));
}

#[test]
fn a_url_that_cannot_be_an_iri_stops_the_build_naming_the_page_and_field() {
    let dir = tempfile::tempdir().unwrap();
    let root = repo(
        dir.path(),
        "- { id: f, resource: 'https://exa mple.org/page' }\n",
    );
    let out = dir.path().join("out");
    let vocab = Vocabulary::load(root.join("ontology/vocabulary.yaml")).unwrap();
    let opts = build::Options {
        vault_root: root.join("knowledge"),
        out: out.clone(),
        repo_root: root.clone(),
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
    };
    let err = build::run(&opts, &profile(), &vocab, &WhelkEl)
        .unwrap_err()
        .to_string();
    assert!(err.contains("INVALID_SOURCE_IRI"), "{err}");
    assert!(err.contains("Cites"), "{err}");
    assert!(err.contains("sources[5]"), "{err}");
    assert!(!out.join("data/ontology.ttl").exists());
}
