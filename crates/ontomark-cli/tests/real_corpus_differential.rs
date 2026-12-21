//! The differential check of structural redaction on a real corpus.
//! Ignored by default: it needs a corpus checkout and a build of
//! it. Run it with
//!
//! ```text
//! ONTOMARK_DIFFERENTIAL_REPO=<corpus root> \
//! ONTOMARK_DIFFERENTIAL_SITE=<--out dir> \
//! ONTOMARK_DIFFERENTIAL_CONTENT=<--publish-out dir> \
//! ONTOMARK_DIFFERENTIAL_PROFILE=<profile.yaml> \
//! cargo test -p ontomark --test real_corpus_differential -- --ignored
//! ```
//!
//! Every staged page and every `api/markdown` mirror page is read again as a
//! tree (`differential::references`) and must hold no reference the build's
//! resolver says names a page that is not public.

use std::path::{Path, PathBuf};

use ontomark_compile::build::redact::PrivateLinks;
use ontomark_compile::input::page::{Vault, VaultKind};
use ontomark_compile::input::vocabulary::Vocabulary;

mod differential;

fn env_path(key: &str) -> PathBuf {
    PathBuf::from(std::env::var_os(key).unwrap_or_else(|| panic!("{key} is not set")))
}

fn markdown_files(root: &Path, out: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(root).expect("read_dir") {
        let path = entry.expect("entry").path();
        let meta = std::fs::symlink_metadata(&path).expect("metadata");
        if meta.is_dir() {
            markdown_files(&path, out);
        } else if meta.is_file() && path.extension().is_some_and(|e| e == "md") {
            out.push(path);
        }
    }
}

#[test]
#[ignore = "needs a corpus and its build: see the module documentation"]
fn the_real_corpus_read_as_a_tree_names_no_private_page() {
    let repo = env_path("ONTOMARK_DIFFERENTIAL_REPO");
    let site = env_path("ONTOMARK_DIFFERENTIAL_SITE");
    let content = env_path("ONTOMARK_DIFFERENTIAL_CONTENT");
    let profile_text =
        std::fs::read_to_string(env_path("ONTOMARK_DIFFERENTIAL_PROFILE")).expect("profile");
    let profile = ontomark_compile::profile::Profile::from_yaml(&profile_text).expect("profile");
    let vocab = Vocabulary::load(repo.join("ontology/vocabulary.yaml")).expect("vocabulary");
    let knowledge = Vault::load(repo.join("knowledge"), VaultKind::Knowledge).expect("knowledge");
    let working = Vault::load(repo.join("working"), VaultKind::Working).expect("working");
    let links =
        PrivateLinks::new_with(&[&knowledge, &working], Some(&vocab)).with_profile(&profile);
    let mut files = Vec::new();
    markdown_files(&content, &mut files);
    markdown_files(&site.join("api/markdown"), &mut files);
    let mut leaks = Vec::new();
    for path in &files {
        let home = if path.starts_with(content.join("working")) {
            VaultKind::Working
        } else {
            VaultKind::Knowledge
        };
        let text = std::fs::read_to_string(path).expect("read");
        let found = differential::private_references_in_file(&links, home, &text);
        if !found.is_empty() {
            // The file and how many: never the private target.
            leaks.push(format!("{}: {} reference(s)", path.display(), found.len()));
        }
    }
    eprintln!("read {} Markdown file(s)", files.len());
    assert!(!files.is_empty(), "no Markdown read");
    assert!(
        leaks.is_empty(),
        "published Markdown names private pages:\n{}",
        leaks.join("\n")
    );
}
