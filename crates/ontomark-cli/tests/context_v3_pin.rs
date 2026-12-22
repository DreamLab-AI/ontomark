//! The bytes of `context/v3.jsonld` are pinned.
//!
//! A versioned context URL must never change its bytes, and ontomark is the
//! one producer of the estate's v3 context (`conformance/contexts/README.md`).
//! This test builds the `estate-small` fixture and requires that
//! `context/v3.jsonld` and its `ns/v3.jsonld` alias are byte-identical to
//! `conformance/contexts/v3.jsonld`, whose sha256 is published in
//! `conformance/contexts/SHA256SUMS` for consumers to check against. It also
//! requires that v3 is the v2 context plus `reviewBinding` and nothing else, so
//! a v3 derived from v1 (as VisionClaw's legacy `vault` build writes it) fails.
//!
//! What this pin guarantees, and what it does not: the context's bytes depend
//! on the corpus's vocabulary (its relation and scalar keys) as well as on
//! ontomark, so this test pins **the producer** for one vocabulary, the
//! fixture's, which matches visionGraph's as of 20 December 2026. It cannot
//! see a corpus whose vocabulary changes: visionGraph adding one scalar key
//! would change the bytes published at the versioned URL and no test here
//! would fail (the adversarial fixture's own vocabulary already
//! gives a different digest). The check that binds is the corpus's own pin
//! file, `ontology/contexts.sha256`, which `ontomark build` compares with the
//! contexts it emits before it writes anything (refusing with
//! `CONTEXT_PIN_MISMATCH`); the tests at the end of this file cover it.

use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn contexts_dir() -> PathBuf {
    repo_root().join("conformance/contexts")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("mkdir");
    for entry in std::fs::read_dir(from).expect("read_dir") {
        let entry = entry.expect("entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), &target).expect("copy");
        }
    }
}

/// Build the `estate-small` fixture and return the output directory.
fn build_fixture() -> (tempfile::TempDir, PathBuf) {
    let vault = tempfile::tempdir().expect("scratch vault");
    copy_tree(
        &repo_root().join("conformance/fixtures/estate-small"),
        vault.path(),
    );
    let out = vault.path().join("site-data");
    let status = Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(vault.path())
        .args(["build", "--vault", "all", "--out"])
        .arg(&out)
        .output()
        .expect("run ontomark build");
    assert!(
        status.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&status.stderr)
    );
    (vault, out)
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The digest `SHA256SUMS` publishes for `name` (`sha256sum` format).
fn published_digest(name: &str) -> String {
    let sums = std::fs::read_to_string(contexts_dir().join("SHA256SUMS")).expect("SHA256SUMS");
    sums.lines()
        .filter(|l| !l.trim_start().starts_with('#') && !l.trim().is_empty())
        .find_map(|l| {
            let (digest, file) = l.split_once("  ")?;
            (file.trim() == name).then(|| digest.trim().to_owned())
        })
        .unwrap_or_else(|| panic!("SHA256SUMS has no line for {name}"))
}

fn context_object(bytes: &[u8]) -> serde_json::Map<String, serde_json::Value> {
    let value: serde_json::Value = serde_json::from_slice(bytes).expect("a context is JSON");
    value["@context"]
        .as_object()
        .expect("an @context object")
        .clone()
}

#[test]
fn the_v3_context_keeps_its_pinned_bytes() {
    let (_vault, out) = build_fixture();
    let pinned = std::fs::read(contexts_dir().join("v3.jsonld")).expect("pinned v3.jsonld");
    let digest = published_digest("v3.jsonld");
    assert_eq!(
        sha256_hex(&pinned),
        digest,
        "conformance/contexts/v3.jsonld does not match the sha256 SHA256SUMS publishes"
    );
    for path in ["context/v3.jsonld", "ns/v3.jsonld"] {
        let emitted = std::fs::read(out.join(path)).expect("the build writes the v3 context");
        assert_eq!(
            sha256_hex(&emitted),
            digest,
            "{path} changed its bytes: a published versioned context may not change; \
             add a new context version instead"
        );
    }
}

#[test]
fn the_v3_context_is_v2_plus_review_binding_only() {
    let (_vault, out) = build_fixture();
    let read = |p: &str| context_object(&std::fs::read(out.join(p)).expect(p));
    let (v1, v2, mut v3) = (
        read("context/v1.jsonld"),
        read("context/v2.jsonld"),
        read("context/v3.jsonld"),
    );
    assert!(
        v3.remove("reviewBinding").is_some(),
        "v3 must add reviewBinding"
    );
    assert_eq!(v3, v2, "v3 must be the v2 context plus reviewBinding only");
    assert_ne!(v3, v1, "v3 must not be derived from the v1 context");
}

/// Build the fixture with `pins` written to `ontology/contexts.sha256` and
/// `vocab_extra` added to its vocabulary's `relations`.
fn build_pinned(pins: &str, vocab_extra: &str) -> (tempfile::TempDir, std::process::Output) {
    let vault = tempfile::tempdir().expect("scratch vault");
    copy_tree(
        &repo_root().join("conformance/fixtures/estate-small"),
        vault.path(),
    );
    let vocab = vault.path().join("ontology/vocabulary.yaml");
    let text = std::fs::read_to_string(&vocab).expect("vocabulary");
    assert!(
        text.contains("\nrelations:\n"),
        "the fixture declares relations"
    );
    let text = text.replacen("\nrelations:\n", &format!("\nrelations:\n{vocab_extra}"), 1);
    std::fs::write(&vocab, text).expect("write vocabulary");
    std::fs::write(vault.path().join("ontology/contexts.sha256"), pins).expect("pins");
    let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(vault.path())
        .args(["build", "--vault", "all", "--out"])
        .arg(vault.path().join("site-data"))
        .output()
        .expect("run ontomark build");
    (vault, output)
}

fn pins_for_v3() -> String {
    format!(
        "# the published v3 context\n{0}  context/v3.jsonld\n{0}  ns/v3.jsonld\n",
        published_digest("v3.jsonld")
    )
}

#[test]
fn a_corpus_pin_that_matches_lets_the_build_through() {
    let (vault, output) = build_pinned(&pins_for_v3(), "");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(vault.path().join("site-data/context/v3.jsonld").is_file());
}

#[test]
fn a_vocabulary_change_that_moves_a_pinned_context_refuses_the_build() {
    // One new relation: the corpus's vocabulary changed, so the bytes at the
    // versioned URL would change. The producer pin above cannot see this.
    let (vault, output) = build_pinned(
        &pins_for_v3(),
        "  new-relation: { owl: \"vc:newRelation\" }\n",
    );
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the build must refuse");
    assert!(stderr.contains("CONTEXT_PIN_MISMATCH"), "{stderr}");
    assert!(stderr.contains("context/v3.jsonld"), "{stderr}");
    assert!(
        !vault.path().join("site-data").exists(),
        "nothing is written"
    );
}

#[test]
fn a_pin_for_a_context_the_build_does_not_write_refuses_the_build() {
    let pins = format!("{}  context/v9.jsonld\n", "0".repeat(64));
    let (_vault, output) = build_pinned(&pins, "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("CONTEXT_PIN_MISMATCH"), "{stderr}");
    assert!(stderr.contains("context/v9.jsonld"), "{stderr}");
}

#[test]
fn a_malformed_pin_file_refuses_the_build() {
    let (_vault, output) = build_pinned("not a digest line\n", "");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success());
    assert!(stderr.contains("ontology/contexts.sha256"), "{stderr}");
}

/// Build the fixture with no pin file and `top` added at the top of its
/// vocabulary.
fn build_unpinned(top: &str) -> (tempfile::TempDir, std::process::Output) {
    let vault = tempfile::tempdir().expect("scratch vault");
    copy_tree(
        &repo_root().join("conformance/fixtures/estate-small"),
        vault.path(),
    );
    let vocab = vault.path().join("ontology/vocabulary.yaml");
    let text = std::fs::read_to_string(&vocab).expect("vocabulary");
    std::fs::write(&vocab, format!("{top}{text}")).expect("write vocabulary");
    let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(vault.path())
        .args(["build", "--vault", "all", "--out"])
        .arg(vault.path().join("site-data"))
        .output()
        .expect("run ontomark build");
    (vault, output)
}

/// The pin check once passed whenever the pin file was absent, so a
/// corpus that deleted it (or never committed it) was not bound at all. A
/// corpus opts in with `context_pins: required` in its vocabulary; from then
/// on an absent pin file, or one that pins nothing, refuses the build.
#[test]
fn a_corpus_that_requires_pins_refuses_the_build_without_them() {
    let (vault, output) = build_unpinned("context_pins: required\n");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "the build must refuse: {stderr}");
    assert!(stderr.contains("CONTEXT_PINS_MISSING"), "{stderr}");
    assert!(stderr.contains("ontology/contexts.sha256"), "{stderr}");
    assert!(
        !vault.path().join("site-data").exists(),
        "nothing is written"
    );
    let (_vault, output) = build_pinned("# nothing pinned\n", "");
    assert!(
        output.status.success(),
        "an empty file in a corpus that has not opted in"
    );
    // The control: a corpus that has not opted in builds without a pin file.
    let (_vault, output) = build_unpinned("");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn a_corpus_that_requires_pins_refuses_a_pin_file_that_pins_nothing() {
    let vault = tempfile::tempdir().expect("scratch vault");
    copy_tree(
        &repo_root().join("conformance/fixtures/estate-small"),
        vault.path(),
    );
    let vocab = vault.path().join("ontology/vocabulary.yaml");
    let text = std::fs::read_to_string(&vocab).expect("vocabulary");
    std::fs::write(&vocab, format!("context_pins: required\n{text}")).expect("vocabulary");
    std::fs::write(
        vault.path().join("ontology/contexts.sha256"),
        "# nothing pinned\n",
    )
    .expect("pins");
    let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(vault.path())
        .args(["build", "--vault", "all", "--out"])
        .arg(vault.path().join("site-data"))
        .output()
        .expect("run ontomark build");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("CONTEXT_PINS_MISSING"), "{stderr}");
    let build = |out: &str| {
        Command::new(env!("CARGO_BIN_EXE_ontomark"))
            .arg("--repo")
            .arg(vault.path())
            .args(["build", "--vault", "all", "--out"])
            .arg(vault.path().join(out))
            .output()
            .expect("run ontomark build")
    };
    // Under `required` a file that pins only some of the contexts refuses
    // (one listed path used to leave the rest unchecked).
    std::fs::write(vault.path().join("ontology/contexts.sha256"), pins_for_v3()).expect("pins");
    let output = build("site-data");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{stderr}");
    assert!(stderr.contains("CONTEXT_PINS_INCOMPLETE"), "{stderr}");
    assert!(stderr.contains("context/v1.jsonld"), "{stderr}");
    // Pinning every context the build writes lets it through.
    let (unpinned, output) = build_unpinned("");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let pins: String = CONTEXTS
        .iter()
        .filter_map(|rel| {
            let bytes = std::fs::read(unpinned.path().join("site-data").join(rel)).ok()?;
            Some(format!("{}  {rel}\n", hex(&Sha256::digest(&bytes))))
        })
        .collect();
    assert!(pins.contains("context/v1.jsonld"), "{pins}");
    std::fs::write(vault.path().join("ontology/contexts.sha256"), pins).expect("pins");
    let output = build("site-data");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// Every context path a build may write (`v5` only for a vocabulary that
/// has it).
const CONTEXTS: &[&str] = &[
    "context/v1.jsonld",
    "api/schema/context.jsonld",
    "context/v2.jsonld",
    "ns/v2.jsonld",
    "context/v3.jsonld",
    "ns/v3.jsonld",
    "context/v5.jsonld",
    "ns/v5.jsonld",
];

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
