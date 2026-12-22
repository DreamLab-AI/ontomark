//! One fixture, certified by both producers that exist today (ADR-OM-009,
//! VisionClaw ADR-2147; `conformance/dual-producer/README.md`).
//!
//! ontomark builds `conformance/fixtures/estate-small` with
//! `--certificate-out`; the legacy `vault` build's certificate of the same
//! fixture is recorded under `conformance/dual-producer/estate-small/`. The
//! test fails when the independent checker `oo-cert` refuses either
//! certificate, when the two producers' derivations differ by a byte, or when
//! their asserted graphs differ by anything but the recorded delta.
//!
//! `oo-cert` is not a build dependency: set `OO_CERT_BIN` to the binary. Without
//! it the checker half is skipped and says so, unless
//! `ONTOMARK_REQUIRE_OO_CERT=1` (as CI sets), when a missing checker fails.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use sha2::{Digest, Sha256};

const VERSION_IRI: &str = "<http://www.w3.org/2002/07/owl#versionIRI>";

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("workspace root")
}

fn recorded() -> PathBuf {
    root().join("conformance/dual-producer/estate-small")
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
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

/// Build the fixture with ontomark and return its certificate directory.
fn ontomark_certificate() -> (tempfile::TempDir, PathBuf) {
    let scratch = tempfile::tempdir().expect("scratch");
    let repo = scratch.path().join("repo");
    copy_tree(&root().join("conformance/fixtures/estate-small"), &repo);
    let out = scratch.path().join("out");
    let cert = out.join("certificate");
    let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
        .arg("--repo")
        .arg(&repo)
        .args(["build", "--vault", "all", "--out"])
        .arg(&out)
        .arg("--certificate-out")
        .arg(&cert)
        .output()
        .expect("run ontomark build");
    assert!(
        output.status.success(),
        "build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    (scratch, cert)
}

fn lines_without_version_iri(path: &Path) -> BTreeSet<String> {
    std::fs::read_to_string(path)
        .expect("read")
        .lines()
        .filter(|l| !l.contains(VERSION_IRI))
        .map(str::to_owned)
        .collect()
}

fn checker() -> Option<String> {
    let required = std::env::var_os("ONTOMARK_REQUIRE_OO_CERT").is_some();
    match std::env::var("OO_CERT_BIN") {
        Ok(bin) if Path::new(&bin).is_file() => Some(bin),
        other => {
            assert!(
                !required,
                "ONTOMARK_REQUIRE_OO_CERT is set but OO_CERT_BIN ({other:?}) is not a file"
            );
            eprintln!("OO_CERT_BIN unset; skipping the independent check");
            None
        }
    }
}

fn certify(bin: &str, dir: &Path) -> serde_json::Value {
    let out = Command::new(bin)
        .arg(dir.join("asserted.tsv"))
        .arg(dir.join("derivations.tsv"))
        .output()
        .expect("oo-cert runs");
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "oo-cert refused {}: {stdout}",
        dir.display()
    );
    let verdict: serde_json::Value = serde_json::from_str(stdout.trim()).expect("oo-cert JSON");
    assert_eq!(verdict["ok"], true, "{stdout}");
    verdict
}

#[test]
fn the_recorded_legacy_certificate_is_intact() {
    let legacy = recorded().join("vault-legacy");
    let digest = std::fs::read_to_string(legacy.join("asserted.sha256")).expect("asserted.sha256");
    assert_eq!(
        sha256_hex(&std::fs::read(legacy.join("asserted.tsv")).expect("asserted.tsv")),
        digest.trim()
    );
    let verdict: serde_json::Value =
        serde_json::from_slice(&std::fs::read(legacy.join("oo-cert.json")).expect("oo-cert.json"))
            .expect("JSON");
    assert_eq!(
        verdict["ok"], true,
        "the recorded verdict accepted the legacy certificate"
    );
}

#[test]
fn both_producers_warrant_the_same_derivations() {
    let (_scratch, cert) = ontomark_certificate();
    let ours = std::fs::read(cert.join("derivations.tsv")).expect("ontomark derivations");
    let theirs =
        std::fs::read(recorded().join("vault-legacy/derivations.tsv")).expect("legacy derivations");
    assert_eq!(
        sha256_hex(&ours),
        sha256_hex(&theirs),
        "ontomark and the legacy vault build derive different RDFS consequences from one fixture"
    );
}

#[test]
fn the_asserted_graphs_differ_only_by_the_recorded_delta() {
    let (_scratch, cert) = ontomark_certificate();
    let ours = lines_without_version_iri(&cert.join("asserted.tsv"));
    let theirs = lines_without_version_iri(&recorded().join("vault-legacy/asserted.tsv"));
    let missing: Vec<_> = theirs.difference(&ours).collect();
    assert!(
        missing.is_empty(),
        "ontomark lacks asserted lines the legacy build certifies:\n{}",
        missing
            .iter()
            .map(|s| s.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    );
    let extra: BTreeSet<String> = ours.difference(&theirs).cloned().collect();
    let expected = lines_without_version_iri(&recorded().join("only-ontomark.tsv"));
    assert_eq!(
        extra, expected,
        "the asserted delta between the producers moved; see conformance/dual-producer/README.md"
    );
}

#[test]
fn the_independent_checker_accepts_both_certificates() {
    let Some(bin) = checker() else {
        return;
    };
    let (_scratch, cert) = ontomark_certificate();
    let ours = certify(&bin, &cert);
    let theirs = certify(&bin, &recorded().join("vault-legacy"));
    assert_eq!(
        ours["derivations"], theirs["derivations"],
        "the checker counts the same derivations for both"
    );
}
