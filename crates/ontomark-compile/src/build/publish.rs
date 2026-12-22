//! `<out>/publish/` — the markdown that is actually published.
//!
//! Every other artefact in the bundle is a *projection* of the knowledge
//! vault: OWL, the scaffold and prose indexes, the search index and the graph
//! tiers are all derived from `knowledge/`'s ontology types and nothing else.
//! The publish staging is different. It is the union of
//!
//! * every `knowledge/` page with `public: true`, and
//! * every `working/` page with `public: true`,
//!
//! because publication is a per-page decision the author makes with the
//! `public` flag, and a curator who marks a `working/` note public means it.
//! Keeping the union out of the ontology projections is deliberate: a public
//! `working/` note is publishable prose, not an OWL class, and letting one into
//! `ontology.ttl` would put an ungoverned page into the reasoner.
//!
//! # The credential gate
//!
//! A page selected for publication is scanned for credentials, and **one match
//! refuses the whole build**: exit 2, nothing written, the previous bundle
//! intact. This is the last gate before bytes leave the machine, so it is a
//! refusal rather than a warning — a key that reaches the published site is
//! compromised, and no later check can un-publish it.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;

use crate::build::redact::{PrivateLinks, SurfaceRedaction, Tally};
use crate::input::page::{is_unpublished, Page, Vault, UNPUBLISHED_DIRS};
use crate::input::secrets::{self, CredentialKind};
use serde::Serialize;

/// One credential found in a page selected for publication.
///
/// Carries the file, the line and the kind — never the value. The build's
/// refusal message is printed to a terminal and to CI logs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SecretFinding {
    /// The vault the page belongs to.
    pub vault: String,
    /// The page's vault-relative path.
    pub path: String,
    /// 1-based line in the file.
    pub line: usize,
    /// What kind of credential it is.
    pub kind: CredentialKind,
}

impl fmt::Display for SecretFinding {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}/{}:{} ({})",
            self.vault, self.path, self.line, self.kind
        )
    }
}

/// The build refused because a page selected for publication carries a
/// credential.
///
/// A distinct error type so the CLI can exit **2** for refused publication
/// rather than the generic 1.
#[derive(Debug, Clone)]
pub struct SecretsFound {
    /// Every finding, so one run names every page to fix.
    pub findings: Vec<SecretFinding>,
}

impl fmt::Display for SecretsFound {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{} page(s) selected for publication carry a credential; \
             nothing was written. The values are deliberately not reported. ",
            self.findings.len()
        )?;
        for finding in self.findings.iter().take(10) {
            write!(f, "{finding}; ")?;
        }
        if self.findings.len() > 10 {
            write!(f, "… {} more", self.findings.len() - 10)?;
        }
        Ok(())
    }
}

impl std::error::Error for SecretsFound {}

/// What one vault contributed to the publish staging.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct VaultPublished {
    /// Pages considered — loaded, in the publish scope.
    pub considered: usize,
    /// Pages with `public: true`, and therefore staged.
    pub published: usize,
}

/// A file staged under `publish/`.
#[derive(Debug, Clone)]
pub struct StagedPage {
    /// Path within the bundle, e.g. `publish/pages/Knowledge Graph.md`.
    pub path: String,
    /// The file's bytes.
    pub content: String,
}

/// The publish staging, plus the per-vault counts `--stats` reports.
#[derive(Debug, Clone, Default)]
pub struct Staging {
    /// Files to add to the bundle.
    pub files: Vec<StagedPage>,
    /// Per-vault counts, keyed by vault name.
    pub per_vault: std::collections::BTreeMap<String, VaultPublished>,
    /// What private-link redaction changed, per vault; `None` when it was off.
    pub redaction: Option<BTreeMap<String, SurfaceRedaction>>,
}

/// Folders held back from publication at **any** depth, whatever the pages in
/// them declare.
///
/// `_misc` is the projection's own rule ([`is_unpublished`], top level only).
/// `misc` is the owner's 2026-09-02 scratch-tray decision, which the migration
/// moved to `working/misc/`; the published site holds it back with the
/// `**/misc/**` Quartz ignore pattern and the site's `stage-content.sh` with the
/// same list. Staging a page Quartz then ignores would make the site's
/// completeness check (`check-urls.sh` [0/7]: staged == built) fail, so the
/// staging applies the same rule rather than relying on the renderer alone.
///
/// This list holds only the *site-only* hold-backs. The unpublished namespaces
/// ([`UNPUBLISHED_DIRS`]) are applied through [`is_unpublished`], so the two
/// lists never restate each other (estate register ER-18).
pub const HELD_BACK_DIRS: &[&str] = ontomark_parse::visibility::SITE_HELD_BACK_DIRS;

/// `true` when a page path (relative to its vault root) is outside the
/// publish scope.
pub(crate) fn held_back(rel: &Path) -> bool {
    if is_unpublished(rel) {
        return true;
    }
    let mut dirs: Vec<_> = rel.iter().collect();
    dirs.pop();
    dirs.iter().any(|d| {
        let d = d.to_string_lossy();
        UNPUBLISHED_DIRS.contains(&d.as_ref()) || HELD_BACK_DIRS.contains(&d.as_ref())
    })
}

/// The publish-tree directory a vault's pages land in.
///
/// This is the published site's URL contract: knowledge pages are Quartz slug
/// `pages/<Title>` (the URLs the site has always had) and working pages are
/// `working/<subdir>/<Title>`, keeping their subdirectories. The two vaults
/// stay in separate namespaces because hundreds of filenames collide between
/// them.
fn tree_dir(kind: crate::input::page::VaultKind) -> &'static str {
    match kind {
        crate::input::page::VaultKind::Knowledge => "pages",
        crate::input::page::VaultKind::Working => "working",
    }
}

/// Render a page for publication.
///
/// The frontmatter is re-rendered rather than copied so a malformed or
/// non-canonical source block cannot reach the published bytes, and the body
/// follows it verbatim: it is the prose the author wrote. With `links` the page
/// rendered is [`PrivateLinks::clean_page`]'s, the same cleaned page the corpus
/// (and so every other artefact) is built from: references to pages that are
/// not public are removed and every other byte is as written.
fn render(page: &Page, links: Option<&PrivateLinks>, vault: &Vault, tally: &mut Tally) -> String {
    let cleaned;
    let page = match links {
        Some(links) => {
            cleaned = links.clean_page(vault.kind, page, tally);
            &cleaned
        }
        None => page,
    };
    let front = page.frontmatter.render().unwrap_or_default();
    let body = page.body.trim_end();
    if body.is_empty() {
        front
    } else {
        format!("{front}\n{body}\n")
    }
}

/// Stage the publish tree for every vault given, scanning each staged page for
/// credentials.
///
/// # Errors
/// [`SecretsFound`] when any page selected for publication carries a
/// credential. Nothing is staged in that case: the caller must not write a
/// partial bundle.
pub fn stage(vaults: &[&Vault]) -> Result<Staging, SecretsFound> {
    stage_redacted(vaults, None)
}

/// [`stage`], redacting links to non-public pages (EXP-04) when `links` is
/// given. See [`crate::build::redact`] for the rules.
///
/// # Errors
/// [`SecretsFound`], exactly as [`stage`].
pub fn stage_redacted(
    vaults: &[&Vault],
    links: Option<&PrivateLinks>,
) -> Result<Staging, SecretsFound> {
    stage_redacted_with(vaults, links, None)
}

/// [`stage_redacted`] deciding publicity by `vocab`: under vocabulary 3 a
/// working page is published by `visibility: public` (ruling B9), not by
/// `public: true`. `None` is the version 2 rule.
///
/// # Errors
/// [`SecretsFound`], exactly as [`stage`].
pub fn stage_redacted_with(
    vaults: &[&Vault],
    links: Option<&PrivateLinks>,
    vocab: Option<&crate::input::vocabulary::Vocabulary>,
) -> Result<Staging, SecretsFound> {
    let mut staging = Staging::default();
    if links.is_some() {
        staging.redaction = Some(BTreeMap::new());
    }
    let mut findings: Vec<SecretFinding> = Vec::new();

    for vault in vaults {
        // The role name is the `per_vault` key: an output contract, not the
        // folder the vault was read from.
        let name = vault.kind.role_name().to_owned();
        let counts = staging.per_vault.entry(name.clone()).or_default();
        // `journals/` is not published: a daily note is working material, and
        // nothing in the estate consumes it. It is still scanned by
        // `vault validate`.
        let tree = tree_dir(vault.kind);
        for page in &vault.pages {
            // A held-back page is neither considered nor published.
            if held_back(&page.rel_path) {
                continue;
            }
            counts.considered += 1;
            if !crate::check::v3::state::is_published_in(page, vault.kind, vocab) {
                continue;
            }
            counts.published += 1;
            for finding in secrets::scan(&page.body) {
                findings.push(SecretFinding {
                    vault: name.clone(),
                    path: page.rel_path.display().to_string(),
                    line: page.body_line + finding.line - 1,
                    kind: finding.kind,
                });
            }
            // The frontmatter is published too (`render` re-emits it), so it
            // is scanned too (S1.2). It is scanned as rendered, which is what
            // leaves the machine; the line is the rendered block's line, and
            // the block opens on file line 1.
            for finding in secrets::scan(&page.frontmatter.render().unwrap_or_default()) {
                findings.push(SecretFinding {
                    vault: name.clone(),
                    path: page.rel_path.display().to_string(),
                    line: finding.line,
                    kind: finding.kind,
                });
            }
            let mut tally = Tally::default();
            let content = render(page, links, vault, &mut tally);
            if let Some(report) = staging.redaction.as_mut() {
                report.entry(name.clone()).or_default().record(&tally);
            }
            staging.files.push(StagedPage {
                // `id` is the vault-root-relative path without `.md`, so a
                // working subdirectory survives into the slug. `tree` is the
                // published URL contract (`pages/` for knowledge), not the
                // input layout.
                path: format!("publish/{tree}/{}.md", page.id),
                content,
            });
        }
    }

    if !findings.is_empty() {
        return Err(SecretsFound { findings });
    }
    staging.files.push(StagedPage {
        // The site's home page: `<publish>/index.md` is Quartz slug `index`.
        path: "publish/index.md".to_owned(),
        content: index_page(&staging),
    });
    Ok(staging)
}

/// The OKF §8 index of the publish staging.
///
/// §8 asks a published corpus to carry a machine-readable entry point stating
/// its own extent. The count per vault is the extent; without it a consumer
/// cannot tell an empty publication from a missing one.
fn index_page(staging: &Staging) -> String {
    use std::fmt::Write;
    let total: usize = staging.per_vault.values().map(|c| c.published).sum();
    let mut out = String::new();
    let _ = writeln!(out, "---");
    let _ = writeln!(out, "okf_version: \"0.2\"");
    let _ = writeln!(out, "type: Index");
    let _ = writeln!(out, "title: Published Corpus");
    // The home page is itself published: Quartz's ExplicitPublish filter drops
    // anything without `public: true`, which would leave the site with no `/`.
    let _ = writeln!(out, "public: true");
    let _ = writeln!(out, "published_count: {total}");
    let _ = writeln!(out, "by_vault:");
    // Published counts only: how many pages a vault holds that are not
    // published is not the public's to read. The
    // considered count stays in the build's local report (`--stats`).
    for (vault, counts) in &staging.per_vault {
        let _ = writeln!(out, "  {vault}:");
        let _ = writeln!(out, "    published: {}", counts.published);
    }
    let _ = writeln!(out, "---");
    let _ = writeln!(out);
    let _ = writeln!(out, "# Published Corpus");
    let _ = writeln!(out);
    let _ = writeln!(
        out,
        "{total} page(s) carry `public: true` and are published here."
    );
    let _ = writeln!(out);
    for (vault, counts) in &staging.per_vault {
        // The `/pages/` label for knowledge is the published URL contract
        // (see `tree_dir`), not a statement about the input layout.
        let tree = match vault.as_str() {
            "knowledge" => tree_dir(crate::input::page::VaultKind::Knowledge),
            "working" => tree_dir(crate::input::page::VaultKind::Working),
            other => other,
        };
        let _ = writeln!(
            out,
            "- `{vault}/`: {} page(s), under `/{tree}/`",
            counts.published,
        );
    }
    out
}

/// Write the staging to `dir`, replacing whatever was there.
///
/// Used by `--publish-out`, which promotes the markdown separately from the C3
/// bundle. The tree is rebuilt rather than merged: a stale page left behind
/// from a previous generation is a page that is still published after being
/// un-published, which is the same failure the bundle promotion exists to
/// prevent.
///
/// The new tree is written beside `dir` and swapped in, exactly as the bundle
/// is: a failure part-way leaves the previous publication in place rather
/// than a deleted or half-written one (S2.3).
///
/// # Errors
/// Any I/O failure while writing the new tree or swapping it in.
pub fn write_to(staging: &Staging, dir: &Path) -> anyhow::Result<()> {
    write_checked(staging, dir, |_| Ok(()))
}

/// [`write_to`], swapping the new tree in only when `check` accepts it as it
/// was written.
///
/// # Errors
/// As [`write_to`], or `check`'s own; the previous tree then stays.
pub fn write_checked(
    staging: &Staging,
    dir: &Path,
    check: impl FnOnce(&Path) -> anyhow::Result<()>,
) -> anyhow::Result<()> {
    let parent = dir.parent().unwrap_or(Path::new("."));
    std::fs::create_dir_all(parent)?;
    let stage = parent.join(format!(".publish-staging-{}", std::process::id()));
    if stage.exists() {
        std::fs::remove_dir_all(&stage)?;
    }
    std::fs::create_dir_all(&stage)?;
    for file in &staging.files {
        // Paths are `publish/{pages,working}/<id>.md` and `publish/index.md`;
        // `dir` replaces the `publish/`.
        let rel = file.path.strip_prefix("publish/").unwrap_or(&file.path);
        let target = stage.join(rel);
        if let Some(parent) = target.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&target, &file.content)?;
    }
    if let Err(refused) = check(&stage) {
        std::fs::remove_dir_all(&stage)?;
        return Err(refused);
    }
    Ok(crate::build::swap_in(&stage, dir)?)
}

/// Load the vault of `kind` where `layout` places it under `repo_root`, when
/// the layout declares one and its directory exists; `None` otherwise. The
/// layout's excluded folders apply, as in every other load.
///
/// # Errors
/// Any read or parse failure in that vault.
pub fn sibling_vault(
    repo_root: &Path,
    layout: &crate::profile::Layout,
    kind: crate::input::page::VaultKind,
) -> Result<Option<Vault>, crate::input::error::VaultError> {
    let Some(root) = layout.path_of(repo_root, kind) else {
        return Ok(None);
    };
    if !root.is_dir() {
        return Ok(None);
    }
    Vault::load_excluding(&root, kind, &layout.excluded_dirs()).map(Some)
}

#[cfg(test)]
mod tests {
    #[test]
    fn held_back_covers_unpublished_and_site_only_dirs_at_any_depth() {
        use std::path::Path;
        for rel in [
            "_misc/scratch.md",
            "a/_misc/scratch.md",
            "misc/scratch.md",
            "working/misc/scratch.md",
        ] {
            assert!(super::held_back(Path::new(rel)), "{rel} must be held back");
        }
        for rel in ["a/b.md", "miscellany/b.md", "a/_miscx/b.md"] {
            assert!(!super::held_back(Path::new(rel)), "{rel} must publish");
        }
        // The two lists never restate each other (ER-18).
        for d in super::HELD_BACK_DIRS {
            assert!(!super::UNPUBLISHED_DIRS.contains(d), "{d} is in both lists");
        }
    }

    /// The staged page keeps every free-text byte the author wrote, a private
    /// page's name in prose included, and loses only its references to a
    /// private page (ADR-OM-014, 21 December 2026).
    #[test]
    fn a_staged_page_loses_its_references_and_keeps_its_free_text() {
        use super::*;
        use crate::input::page::VaultKind;
        let v3 = crate::input::vocabulary::Vocabulary::from_yaml_str(
            "version: 3\nnamespace: \"urn:ngm:class:\"\nrelations:\n  requires: { owl: \"vc:requires\" }\nscalars:\n  summary: { type: text }\n  keywords: { type: list }\n",
        )
        .unwrap();
        let page = |id: &str, text: &str| {
            Page::parse(format!("/v/{id}.md"), format!("{id}.md"), id, text).unwrap()
        };
        let knowledge = Vault {
            root: std::path::PathBuf::from("/v"),
            kind: VaultKind::Knowledge,
            pages: vec![
                page(
                    "Open",
                    "---\ntype: Class\npublic: true\ntitle: Open soundcheck\ntags: [soundcheck]\nsummary: 'on Hidden Prototype, see urn:ngm:class:hidden-prototype'\nkeywords: [anchor, Hidden Prototype]\nrequires: ['[[Hidden Prototype]]', '[[Other]]']\n---\nNames Hidden Prototype; links [[Hidden Prototype]].\n",
                ),
                page("Other", "---\ntype: Class\npublic: true\n---\nx\n"),
                page(
                    "Hidden Prototype",
                    "---\ntype: Class\npublic: false\nresource: urn:ngm:class:hidden-prototype\n---\nsecret body\n",
                ),
                page("soundcheck", "---\ntype: Class\npublic: false\n---\nx\n"),
            ],
            journals: Vec::new(),
            skipped: Vec::new(),
        };
        let links = PrivateLinks::new_with(&[&knowledge], Some(&v3));
        let staging = stage_redacted_with(&[&knowledge], Some(&links), Some(&v3)).unwrap();
        let open = &staging
            .files
            .iter()
            .find(|f| f.path == "publish/pages/Open.md")
            .unwrap()
            .content;
        let (front, body) = open
            .strip_prefix("---\n")
            .unwrap()
            .split_once("---\n")
            .unwrap();
        let yaml: serde_norway::Value = serde_norway::from_str(front).unwrap();
        assert_eq!(yaml["title"].as_str(), Some("Open soundcheck"));
        assert_eq!(yaml["tags"][0].as_str(), Some("soundcheck"));
        assert_eq!(
            yaml["summary"].as_str(),
            Some("on Hidden Prototype, see (private link)")
        );
        assert_eq!(yaml["keywords"][1].as_str(), Some("Hidden Prototype"));
        assert_eq!(yaml["requires"].as_sequence().unwrap().len(), 1);
        assert_eq!(yaml["requires"][0].as_str(), Some("[[Other]]"));
        assert_eq!(body, "\nNames Hidden Prototype; links (private link).\n");
        assert!(!open.contains("[[Hidden Prototype]]") && !open.contains("hidden-prototype"));
    }

    use super::*;
    use crate::input::page::VaultKind;
    use crate::input::vocabulary::Vocabulary;

    fn vault(kind: VaultKind, pages: Vec<(&str, &str)>) -> Vault {
        Vault {
            root: std::path::PathBuf::from("/v"),
            kind,
            pages: pages
                .into_iter()
                .map(|(id, text)| {
                    Page::parse(format!("/v/{id}.md"), format!("{id}.md"), id, text).unwrap()
                })
                .collect(),
            journals: Vec::new(),
            skipped: Vec::new(),
        }
    }

    #[test]
    fn under_vocabulary_3_a_working_page_is_staged_by_visibility_not_public() {
        let working = vault(
            VaultKind::Working,
            vec![
                (
                    "Visible",
                    "---\ntype: Note\nvisibility: public\n---\nProse.\n",
                ),
                (
                    "Legacy Flag",
                    "---\ntype: Note\npublic: true\nvisibility: shared\n---\nProse.\n",
                ),
                ("Flag Only", "---\ntype: Note\npublic: true\n---\nProse.\n"),
                (
                    "Split",
                    "---\ntype: Note\npublic: false\nvisibility: public\n---\nProse.\n",
                ),
            ],
        );
        let names = |vocab: Option<&Vocabulary>| -> Vec<String> {
            stage_redacted_with(&[&working], None, vocab)
                .unwrap()
                .files
                .iter()
                .map(|f| f.path.clone())
                .filter(|p| p != "publish/index.md")
                .collect()
        };
        let v3 = Vocabulary::from_yaml_str("version: 3\n").unwrap();
        let v2 = Vocabulary::from_yaml_str("version: 2\n").unwrap();
        assert_eq!(names(Some(&v3)), ["publish/working/Visible.md"]);
        // `Legacy Flag` says `public: true` but `visibility: shared`, and
        // `Split` the reverse: a page is public only if no field says
        // otherwise (ruling of 2026-12-20), so neither is staged under either
        // vocabulary.
        assert_eq!(names(Some(&v2)), ["publish/working/Flag Only.md"]);
        assert_eq!(names(None), ["publish/working/Flag Only.md"]);
    }

    #[test]
    fn the_staging_is_the_union_of_both_vaults_public_pages() {
        let knowledge = vault(
            VaultKind::Knowledge,
            vec![
                (
                    "Public Class",
                    "---\ntype: Class\npublic: true\n---\nProse.\n",
                ),
                (
                    "Held Class",
                    "---\ntype: Class\npublic: false\n---\nProse.\n",
                ),
            ],
        );
        let working = vault(
            VaultKind::Working,
            vec![
                (
                    "Public Note",
                    "---\ntype: Note\npublic: true\n---\nProse.\n",
                ),
                ("Private Note", "---\ntype: Note\n---\nProse.\n"),
            ],
        );
        let staging = stage(&[&knowledge, &working]).unwrap();
        let paths: Vec<&str> = staging.files.iter().map(|f| f.path.as_str()).collect();
        assert!(
            paths.contains(&"publish/pages/Public Class.md"),
            "{paths:?}"
        );
        assert!(
            paths.contains(&"publish/working/Public Note.md"),
            "{paths:?}"
        );
        assert!(!paths.contains(&"publish/pages/Held Class.md"), "{paths:?}");
        assert!(
            !paths.contains(&"publish/working/Private Note.md"),
            "{paths:?}"
        );

        // Per-vault counts, which is what `--stats` prints.
        assert_eq!(
            staging.per_vault["knowledge"],
            VaultPublished {
                considered: 2,
                published: 1
            }
        );
        assert_eq!(
            staging.per_vault["working"],
            VaultPublished {
                considered: 2,
                published: 1
            }
        );
    }

    #[test]
    fn an_unpublished_dir_never_publishes_however_it_is_flagged() {
        let mut knowledge = vault(
            VaultKind::Knowledge,
            vec![("Held", "---\ntype: Class\npublic: true\n---\nProse.\n")],
        );
        knowledge.pages[0].rel_path = std::path::PathBuf::from("_misc/Held.md");
        let staging = stage(&[&knowledge]).unwrap();
        assert!(
            staging.files.iter().all(|f| !f.path.contains("Held")),
            "{:?}",
            staging.files.iter().map(|f| &f.path).collect::<Vec<_>>()
        );
        // Not published, and not counted as considered either: it is outside
        // the scope, not a page that chose to stay private.
        assert_eq!(staging.per_vault["knowledge"].considered, 0);
    }

    #[test]
    fn a_misc_dir_at_any_depth_is_held_back_and_subdirectories_survive() {
        let working = vault(
            VaultKind::Working,
            vec![
                (
                    "misc/Scratch",
                    "---\ntype: Note\npublic: true\n---\nProse.\n",
                ),
                (
                    "podcast-evidence/Episode",
                    "---\ntype: Note\npublic: true\n---\nProse.\n",
                ),
            ],
        );
        let staging = stage(&[&working]).unwrap();
        let paths: Vec<&str> = staging.files.iter().map(|f| f.path.as_str()).collect();
        assert_eq!(
            paths,
            vec![
                "publish/working/podcast-evidence/Episode.md",
                "publish/index.md"
            ]
        );
        assert_eq!(staging.per_vault["working"].considered, 1);
    }

    #[test]
    fn one_credential_on_one_published_page_refuses_the_whole_staging() {
        let knowledge = vault(
            VaultKind::Knowledge,
            vec![(
                "Leaky",
                "---\ntype: Class\npublic: true\n---\nkey: sk-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n",
            )],
        );
        let err = stage(&[&knowledge]).unwrap_err();
        assert_eq!(err.findings.len(), 1);
        assert_eq!(err.findings[0].kind, CredentialKind::OpenAiKey);
        // `---`, `type`, `public`, `---` then the body: file line 5.
        assert_eq!(err.findings[0].line, 5);
        // The message names the page and the kind and never the value.
        let message = err.to_string();
        assert!(message.contains("Leaky"), "{message}");
        assert!(message.contains("openai_key"), "{message}");
        assert!(!message.contains("AAAA"), "{message}");
    }

    #[test]
    fn a_credential_on_a_private_page_does_not_refuse_the_build() {
        // The gate is about what is *published*. A private page is a problem
        // worth reporting — `vault validate` does report it — but it is not a
        // publication, and refusing the build would make the corpus
        // unbuildable over a page nobody can read.
        let knowledge = vault(
            VaultKind::Knowledge,
            vec![(
                "Held",
                "---\ntype: Class\npublic: false\n---\nkey: sk-AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA\n",
            )],
        );
        assert!(stage(&[&knowledge]).is_ok());
    }

    #[test]
    fn the_index_states_the_extent_per_vault() {
        let knowledge = vault(
            VaultKind::Knowledge,
            vec![("A", "---\ntype: Class\npublic: true\n---\nProse.\n")],
        );
        let staging = stage(&[&knowledge]).unwrap();
        let index = staging
            .files
            .iter()
            .find(|f| f.path == "publish/index.md")
            .expect("an index is always written");
        assert!(
            index.content.contains("published_count: 1"),
            "{}",
            index.content
        );
        assert!(!index.content.contains("considered"), "{}", index.content);
        assert!(
            index.content.contains("\npublic: true\n"),
            "{}",
            index.content
        );
    }
}
