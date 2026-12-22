// Ported from VisionClaw crates/vault/tests/publish_gate.rs at 1044b0722 (ontomark-census-baseline).
//! The publish gate, end to end: a credential on a page selected for
//! publication refuses the whole build and writes nothing.
//!
//! The unit tests in `build::publish` prove the staging logic. This one proves
//! the *consequence* — that `build::run` propagates the refusal, that the error
//! is the typed one the CLI turns into exit 2, and that a failed build leaves
//! the output tree absent rather than half-written. A gate that refuses but has
//! already written the bytes is not a gate.
//!
//! Every credential here is synthetic and has never been live.

use std::path::{Path, PathBuf};

use ontomark_compile::build;
use ontomark_compile::input::vocabulary::Vocabulary;
use ontomark_compile::profile::Profile;
use ontomark_compile::whelk::WhelkEl;

fn profile() -> Profile {
    Profile::from_yaml(include_str!("../../../profiles/estate/profile.yaml"))
        .expect("estate profile")
}

/// A synthetic OpenAI-shaped key. Not a real credential.
const SYNTHETIC_KEY: &str = "sk-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../conformance/fixtures/estate-small")
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).expect("create destination");
    for entry in walkdir::WalkDir::new(from) {
        let entry = entry.expect("walk the fixture");
        let rel = entry.path().strip_prefix(from).expect("relative path");
        let target = to.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target).expect("create directory");
        } else {
            std::fs::copy(entry.path(), &target).expect("copy file");
        }
    }
}

/// Copy the Obsidian fixture into a scratch repo and return `(scratch, repo)`.
fn fixture_repo() -> (tempfile::TempDir, PathBuf) {
    let scratch = tempfile::tempdir().expect("scratch dir");
    let repo = scratch.path().join("repo");
    copy_tree(&fixture(), &repo);
    (scratch, repo)
}

fn options(repo: &Path, out: &Path) -> build::Options {
    build::Options {
        vault_root: repo.join("knowledge"),
        out: out.to_path_buf(),
        repo_root: repo.to_path_buf(),
        with_markdown_mirror: false,
        // Pinned so the run neither reads the clock nor asks git.
        generated_at: Some("2026-09-22T00:00:00+00:00".to_owned()),
        source: Some(("0000000000000000000000000000000000000000".to_owned(), false)),
        with_working_publish: false,
        redact_private_links: None,
        private_names_local_preview: false,
        publish_out: None,
        stale_after: None,
        scope: build::Scope::Public,
        certificate_out: None,
    }
}

/// The first `public: true` page in the knowledge vault.
fn a_public_page(repo: &Path) -> PathBuf {
    let pages = repo.join("knowledge");
    let mut candidates: Vec<PathBuf> = ontomark_compile::input::page::walk_pages(
        &pages,
        ontomark_compile::input::page::EXCLUDED_DIRS,
    )
    .expect("walk the pages")
    .files
    .into_iter()
    .filter(|p| {
        std::fs::read_to_string(p)
            .map(|t| t.contains("public: true"))
            .unwrap_or(false)
    })
    .collect();
    candidates.sort();
    candidates.pop().expect("the fixture has a public page")
}

#[test]
fn the_fixture_builds_and_stages_its_public_pages() {
    let (scratch, repo) = fixture_repo();
    let out = scratch.path().join("out");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let report = build::run(&options(&repo, &out), &profile(), &vocab, &WhelkEl)
        .expect("a clean fixture builds");

    // The publish staging exists, is counted per vault, and is non-empty.
    let counts = &report.published["knowledge"];
    assert!(counts.published > 0, "{counts:?}");
    assert!(counts.published <= counts.considered, "{counts:?}");
    assert!(
        out.join("publish/index.md").is_file(),
        "the OKF §8 index is always written"
    );
    let index = std::fs::read_to_string(out.join("publish/index.md")).unwrap();
    assert!(
        index.contains(&format!("published_count: {}", counts.published)),
        "{index}"
    );
}

#[test]
fn a_credential_on_a_published_page_refuses_the_build_and_writes_nothing() {
    let (scratch, repo) = fixture_repo();
    let page = a_public_page(&repo);
    let original = std::fs::read_to_string(&page).expect("read the page");
    std::fs::write(&page, format!("{original}\nleaked: {SYNTHETIC_KEY}\n")).expect("plant the key");

    let out = scratch.path().join("out");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let error = build::run(&options(&repo, &out), &profile(), &vocab, &WhelkEl)
        .expect_err("the build must refuse");

    // The typed error, which is what the CLI turns into exit 2.
    let secrets = error
        .downcast_ref::<build::publish::SecretsFound>()
        .unwrap_or_else(|| panic!("expected SecretsFound, got: {error:#}"));
    assert_eq!(secrets.findings.len(), 1, "{:?}", secrets.findings);
    assert_eq!(
        secrets.findings[0].kind,
        ontomark_compile::input::secrets::CredentialKind::OpenAiKey
    );

    // The value never appears in the message.
    let message = secrets.to_string();
    assert!(!message.contains("AAAA"), "{message}");
    assert!(message.contains("openai_key"), "{message}");

    // And nothing was written: a failed build leaves the previous bundle
    // intact, so a re-publish cannot pick up a partial tree.
    assert!(
        !out.exists(),
        "the refused build must not leave an output tree behind"
    );
}

#[test]
fn a_credential_on_a_private_page_does_not_refuse_the_build() {
    let (scratch, repo) = fixture_repo();
    // Hold one page back, then plant the same key in it. The fixture is 50
    // public pages, so the private one has to be made.
    let private = a_public_page(&repo);
    let original = std::fs::read_to_string(&private).expect("read");
    let held = original.replacen("public: true", "public: false", 1);
    assert_ne!(
        held, original,
        "the page must have been public to hold back"
    );
    std::fs::write(&private, format!("{held}\nleaked: {SYNTHETIC_KEY}\n")).expect("plant");

    let out = scratch.path().join("out");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    // `validate` reports the credential as an error on a non-public page. It
    // trips neither the publish gate nor the build: the page is
    // not published and nothing published is built from it.
    build::run(&options(&repo, &out), &profile(), &vocab, &WhelkEl)
        .expect("an error on a non-public page does not stop publication");
    let mut stack = vec![out.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let bytes = std::fs::read(&path).expect("read");
                assert!(
                    !String::from_utf8_lossy(&bytes).contains(SYNTHETIC_KEY),
                    "the private page's credential reached {}",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn a_build_reports_what_it_wrote() {
    // "Nothing built" must be distinguishable from "built successfully". The
    // CLI turns `written == 0` into a non-zero exit; the library reports the
    // count so it can.
    let (scratch, repo) = fixture_repo();
    let out = scratch.path().join("out");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let report = build::run(&options(&repo, &out), &profile(), &vocab, &WhelkEl).expect("builds");
    assert!(report.written > 0, "a real build writes artefacts");
    // Every counted artefact is on disk.
    let on_disk = walkdir::WalkDir::new(&out)
        .into_iter()
        .filter_map(std::result::Result::ok)
        .filter(|e| e.file_type().is_file())
        .count();
    assert_eq!(
        report.written, on_disk,
        "the reported count must be the number of files actually written"
    );
}

#[test]
fn publish_out_is_counted_and_lands_outside_the_bundle() {
    let (scratch, repo) = fixture_repo();
    let out = scratch.path().join("out");
    let published = scratch.path().join("published");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let mut opts = options(&repo, &out);
    opts.publish_out = Some(published.clone());
    let report = build::run(&opts, &profile(), &vocab, &WhelkEl).expect("builds");

    assert!(report.written > 0);
    // The markdown went to `--publish-out`, not into the bundle.
    assert!(
        !out.join("publish").exists(),
        "publish/ must not be in the bundle"
    );
    assert!(published.join("index.md").is_file());
}

/// The `--publish-out` tree is the published site's URL contract (C3):
/// `pages/**` for knowledge (Quartz slug `pages/<Title>`), `working/**` keeping
/// subdirectories, and the OKF home page at the root. A `misc/` scratch page is
/// held back however it is flagged.
#[test]
fn publish_out_matches_the_site_url_contract() {
    let (scratch, repo) = fixture_repo();
    let public_title = a_public_page(&repo)
        .file_name()
        .expect("a file name")
        .to_owned();
    let note = "---\ntype: Note\nstatus: draft\npublic: true\n---\nA public working note.\n";
    for rel in ["podcast-evidence/Episode One.md", "misc/Scratch Note.md"] {
        let path = repo.join("working").join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, note).unwrap();
    }
    let out = scratch.path().join("out");
    let published = scratch.path().join("published");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let mut opts = options(&repo, &out);
    opts.publish_out = Some(published.clone());
    opts.with_working_publish = true;
    build::run(&opts, &profile(), &vocab, &WhelkEl).expect("builds");

    assert!(published.join("pages").join(&public_title).is_file());
    assert!(published
        .join("working/podcast-evidence/Episode One.md")
        .is_file());
    assert!(published.join("index.md").is_file());
    assert!(!published.join("knowledge").exists());
    assert!(!published.join("working/misc").exists());
    assert!(!published.join("working/Episode One.md").exists());
}
