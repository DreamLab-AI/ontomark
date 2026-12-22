//! Planning: per-page dispositions, the input digest and the semantic deltas.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use serde::{Deserialize, Serialize};

use super::compile::{compile_knowledge, vault_from, SnapshotPage};
use super::{sha256_hex, Kind, MigrateError, Migration, Transform};
use crate::build::attribution::Roster;
use crate::input::page::{walk_pages, Page, VaultKind};
use crate::input::vocabulary::Vocabulary;
use crate::profile::{Layout, Profile};

/// How many example lines each delta carries.
const EXAMPLES: usize = 10;

/// The migration a plan was made by.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MigrationRef {
    /// [`Migration::id`].
    pub id: String,
    /// [`Migration::version`].
    pub version: u32,
    /// [`Migration::kind`].
    pub kind: Kind,
    /// [`Migration::description`].
    pub description: String,
}

impl MigrationRef {
    pub(crate) fn of(m: &dyn Migration) -> Self {
        Self {
            id: m.id().to_owned(),
            version: m.version(),
            kind: m.kind(),
            description: m.description().to_owned(),
        }
    }

    /// `id@version`.
    #[must_use]
    pub fn label(&self) -> String {
        format!("{}@{}", self.id, self.version)
    }
}

/// What the migration does to one page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Disposition {
    /// Already in the migrated form.
    Unchanged,
    /// Will be rewritten.
    Change,
    /// The migration declined this page; it is never written.
    Refused,
}

/// One page's plan. Unchanged pages are counted, not listed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PagePlan {
    /// Repository-relative path, `/`-separated.
    pub path: String,
    /// What happens to it.
    pub disposition: Disposition,
    /// SHA-256 of the file as planned against.
    pub before: String,
    /// SHA-256 of the file after the patch (`Change` only).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub after: Option<String>,
    /// One line on the change, or the refusal reason. Never page text.
    pub summary: String,
}

/// Whether a plan may be applied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    /// Applicable.
    Ready,
    /// Not applicable; see [`Plan::reasons`].
    Refused,
}

/// Asserted-triple delta of the knowledge vault's public graph.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AssertedDelta {
    /// Triples after minus before.
    pub added: usize,
    /// Triples before minus after.
    pub removed: usize,
    /// Up to ten added triples.
    pub added_examples: Vec<String>,
    /// Up to ten removed triples.
    pub removed_examples: Vec<String>,
}

/// Inferred-subsumption delta (Whelk).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InferredDelta {
    /// Subsumptions entailed only after.
    pub added: usize,
    /// Subsumptions entailed only before.
    pub removed: usize,
    /// Up to ten added `sub => sup` pairs.
    pub added_examples: Vec<String>,
    /// Up to ten removed `sub => sup` pairs.
    pub removed_examples: Vec<String>,
}

/// A page whose `public` disposition changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VisibilityChange {
    /// Repository-relative path.
    pub path: String,
    /// `public` before.
    pub before: bool,
    /// `public` after.
    pub after: bool,
}

/// A page whose identity field changes.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct IdentityChange {
    /// Repository-relative path.
    pub path: String,
    /// `resource`, `page_resource`, `slug` or `title`.
    pub field: String,
    /// The value before.
    pub before: String,
    /// The value after.
    pub after: String,
}

/// What the migration changes about meaning, from compiling before and after.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SemanticDelta {
    /// `true` when both compiles succeeded and the triple/inference deltas are real.
    pub compiled: bool,
    /// Why a compile-derived field is absent or the compile failed.
    pub notes: Vec<String>,
    /// Asserted-triple delta.
    pub asserted: AssertedDelta,
    /// Inferred-subsumption delta; `None` when no classifier is built in.
    pub inferred: Option<InferredDelta>,
    /// Pages whose `public` flag changes.
    pub visibility: Vec<VisibilityChange>,
    /// Classes unsatisfiable after and not before.
    pub newly_unsatisfiable: Vec<String>,
    /// Changed resource IRIs, page IRIs, slugs and titles.
    pub identity: Vec<IdentityChange>,
    /// Resource IRIs present after and not before.
    pub resources_added: Vec<String>,
    /// Resource IRIs present before and not after.
    pub resources_removed: Vec<String>,
}

/// A migration plan: deterministic, serialisable, free of page bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Plan {
    /// Plan schema version.
    pub schema: u32,
    /// The migration that made the plan.
    pub migration: MigrationRef,
    /// The vaults considered, `knowledge` and/or `working`.
    pub vaults: Vec<String>,
    /// SHA-256 over every considered page's sorted `path`, NUL, `sha256`, LF.
    pub input_digest: String,
    /// Pages considered.
    pub pages_considered: usize,
    /// Pages already in the migrated form.
    pub unchanged: usize,
    /// Pages the migration will rewrite.
    pub changes: usize,
    /// Pages the migration refused.
    pub refused: usize,
    /// Whether the plan may be applied.
    pub status: PlanStatus,
    /// Why the plan is refused.
    pub reasons: Vec<String>,
    /// SHA-256 of an input the migration reads from outside the repository,
    /// when it has one ([`Migration::external_input_digest`]). Apply refuses
    /// to run with a different one. Absent from the JSON otherwise.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub external_input: Option<String>,
    /// The classified diff: how many files each change class touches, for a
    /// migration that names its classes ([`Migration::classify`]). Empty,
    /// and absent from the JSON, otherwise.
    #[serde(skip_serializing_if = "BTreeMap::is_empty", default)]
    pub classes: BTreeMap<String, usize>,
    /// Every `Change` and `Refused` page, sorted by path.
    pub pages: Vec<PagePlan>,
    /// The semantic deltas.
    pub deltas: SemanticDelta,
}

impl Plan {
    /// Stable JSON: struct field order is fixed and there are no maps or
    /// timestamps, so the same input yields the same bytes.
    ///
    /// # Errors
    /// Only if serialisation fails, which the plan's types cannot cause.
    pub fn to_json(&self) -> Result<String, MigrateError> {
        let mut s =
            serde_json::to_string_pretty(self).map_err(|e| MigrateError::json("plan", e))?;
        s.push('\n');
        Ok(s)
    }

    /// Parse a plan written by [`Plan::to_json`].
    ///
    /// # Errors
    /// The text is not a plan.
    pub fn from_json(text: &str) -> Result<Self, MigrateError> {
        serde_json::from_str(text).map_err(|e| MigrateError::json("plan", e))
    }

    /// A human report: the verdict, the counts, the deltas and the page list.
    #[must_use]
    pub fn report(&self) -> String {
        let mut s = String::new();
        let m = &self.migration;
        let _ = writeln!(
            s,
            "migration {} ({}): {}",
            m.label(),
            m.kind.as_str(),
            m.description
        );
        let _ = writeln!(s, "vaults: {}", self.vaults.join(", "));
        let _ = writeln!(s, "input digest: {}", self.input_digest);
        let _ = writeln!(
            s,
            "pages: {} considered, {} to change, {} unchanged, {} refused",
            self.pages_considered, self.changes, self.unchanged, self.refused
        );
        let _ = writeln!(
            s,
            "status: {}",
            match self.status {
                PlanStatus::Ready => "READY",
                PlanStatus::Refused => "REFUSED",
            }
        );
        for r in &self.reasons {
            let _ = writeln!(s, "  reason: {r}");
        }
        let d = &self.deltas;
        let _ = writeln!(s, "deltas (knowledge vault, compiled before/after):");
        for n in &d.notes {
            let _ = writeln!(s, "  note: {n}");
        }
        let _ = writeln!(
            s,
            "  asserted triples: +{} -{}",
            d.asserted.added, d.asserted.removed
        );
        for e in &d.asserted.added_examples {
            let _ = writeln!(s, "    + {e}");
        }
        for e in &d.asserted.removed_examples {
            let _ = writeln!(s, "    - {e}");
        }
        match &d.inferred {
            Some(i) => {
                let _ = writeln!(s, "  inferred subsumptions: +{} -{}", i.added, i.removed);
            }
            None => {
                let _ = writeln!(s, "  inferred subsumptions: not computed");
            }
        }
        let _ = writeln!(s, "  visibility changes: {}", d.visibility.len());
        for v in &d.visibility {
            let _ = writeln!(s, "    {}: public {} -> {}", v.path, v.before, v.after);
        }
        let _ = writeln!(s, "  newly unsatisfiable: {}", d.newly_unsatisfiable.len());
        let _ = writeln!(
            s,
            "  identity changes: {} (resources +{} -{})",
            d.identity.len(),
            d.resources_added.len(),
            d.resources_removed.len()
        );
        for c in &d.identity {
            let _ = writeln!(s, "    {}: {} {} -> {}", c.path, c.field, c.before, c.after);
        }
        if !self.classes.is_empty() {
            let _ = writeln!(s, "classified diff (files per change class):");
            for (class, n) in &self.classes {
                let _ = writeln!(s, "  {class}: {n}");
            }
        }
        let refused: Vec<&PagePlan> = self
            .pages
            .iter()
            .filter(|p| p.disposition == Disposition::Refused)
            .collect();
        if !refused.is_empty() {
            let _ = writeln!(
                s,
                "not migrated mechanically ({}), listed for a human:",
                refused.len()
            );
            for p in &refused {
                let _ = writeln!(s, "  {}: {}", p.path, p.summary);
            }
        }
        let _ = writeln!(s, "pages:");
        for p in &self.pages {
            let tag = match p.disposition {
                Disposition::Change => "change ",
                Disposition::Refused => "refused",
                Disposition::Unchanged => "same   ",
            };
            let _ = writeln!(s, "  {tag} {}  ({})", p.path, p.summary);
        }
        s
    }
}

/// A considered page, read from disk.
struct Considered {
    rel: String,
    bytes: Vec<u8>,
}

/// The repository-relative prefix a page of `kind` carries in a plan path
/// (`knowledge/` by default; empty for a root vault), from the layout.
fn vault_prefix(layout: &Layout, kind: VaultKind) -> Option<String> {
    layout.dir_of(kind).map(|dir| {
        if dir == "." {
            String::new()
        } else {
            format!("{}/", dir.trim_end_matches('/'))
        }
    })
}

/// `true` when the repository-relative `rel` lies in the vault of `kind`.
fn in_vault(layout: &Layout, kind: VaultKind, rel: &str) -> bool {
    vault_prefix(layout, kind).is_some_and(|prefix| rel.starts_with(&prefix))
}

/// `rel` without its vault folder: the vault-relative path.
fn under_vault<'a>(layout: &Layout, rel: &'a str) -> &'a str {
    [VaultKind::Knowledge, VaultKind::Working]
        .into_iter()
        .filter_map(|kind| vault_prefix(layout, kind))
        .filter(|prefix| !prefix.is_empty())
        .find_map(|prefix| rel.strip_prefix(prefix.as_str()))
        .unwrap_or(rel)
}

fn read_considered(
    repo_root: &Path,
    layout: &Layout,
    kinds: &[VaultKind],
) -> Result<Vec<Considered>, MigrateError> {
    let mut out = Vec::new();
    let mut kinds: Vec<VaultKind> = kinds.to_vec();
    kinds.sort_by_key(|k| k.role_name());
    kinds.dedup();
    let excluded = layout.excluded_dirs();
    for kind in kinds {
        // A role the layout does not place is simply not considered: the
        // command line has already refused `--vault working` by name.
        let Some(vault_dir) = layout.path_of(repo_root, kind) else {
            continue;
        };
        // The vault root (its furniture folders excluded) and then `journals/`:
        // the same two trees `Vault::load` reads.
        crate::input::page::reject_linked_root(&vault_dir.join("journals"))
            .map_err(|e| MigrateError::Input(e.to_string()))?;
        let trees: [(std::path::PathBuf, &[&str]); 2] = [
            (vault_dir.clone(), &excluded),
            (vault_dir.join("journals"), &[]),
        ];
        for (dir, excluded) in trees {
            if !dir.is_dir() {
                continue;
            }
            let walk =
                walk_pages(&dir, excluded).map_err(|e| MigrateError::Input(e.to_string()))?;
            for path in walk.files {
                let rel = path
                    .strip_prefix(repo_root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                let bytes = std::fs::read(&path).map_err(|e| MigrateError::io(&path, e))?;
                out.push(Considered { rel, bytes });
            }
        }
    }
    out.sort_by(|a, b| a.rel.cmp(&b.rel));
    Ok(out)
}

/// A page's identity-bearing fields and `public` flag, from its source.
///
/// `rel` is repository-relative (`knowledge/ETSI/Domain.md`, or `ETSI/Domain.md`
/// under a root vault); the id is the vault-relative path without `.md`, a
/// journal's its date stem.
fn identity_of(
    layout: &Layout,
    vocab: &Vocabulary,
    rel: &str,
    text: &str,
) -> Option<(bool, [(String, String); 4])> {
    let under = under_vault(layout, rel);
    let id = under
        .strip_prefix("journals/")
        .unwrap_or(under)
        .trim_end_matches(".md");
    let page = Page::parse(rel, under, id, text).ok()?;
    let kind = if in_vault(layout, VaultKind::Working, rel) {
        VaultKind::Working
    } else {
        VaultKind::Knowledge
    };
    Some((
        crate::check::v3::state::is_public_under(&page, kind, vocab),
        [
            ("resource".to_owned(), page.resource(&vocab.namespace)),
            (
                "page_resource".to_owned(),
                page.frontmatter.text("page_resource").unwrap_or_default(),
            ),
            ("slug".to_owned(), page.slug()),
            ("title".to_owned(), page.title()),
        ],
    ))
}

fn multiset_delta(
    before: &BTreeMap<String, usize>,
    after: &BTreeMap<String, usize>,
) -> AssertedDelta {
    let mut d = AssertedDelta::default();
    for (k, &n) in after {
        let b = before.get(k).copied().unwrap_or(0);
        if n > b {
            d.added += n - b;
            if d.added_examples.len() < EXAMPLES {
                d.added_examples.push(k.clone());
            }
        }
    }
    for (k, &n) in before {
        let a = after.get(k).copied().unwrap_or(0);
        if n > a {
            d.removed += n - a;
            if d.removed_examples.len() < EXAMPLES {
                d.removed_examples.push(k.clone());
            }
        }
    }
    d
}

fn pairs_delta(
    before: &BTreeSet<(String, String)>,
    after: &BTreeSet<(String, String)>,
) -> InferredDelta {
    let show = |(a, b): &(String, String)| format!("{a} => {b}");
    let added: Vec<_> = after.difference(before).collect();
    let removed: Vec<_> = before.difference(after).collect();
    InferredDelta {
        added: added.len(),
        removed: removed.len(),
        added_examples: added.iter().take(EXAMPLES).map(|p| show(p)).collect(),
        removed_examples: removed.iter().take(EXAMPLES).map(|p| show(p)).collect(),
    }
}

/// Plan `migration` over `vaults` of the repository at `repo_root`.
///
/// Reads only; writes nothing. The knowledge vault is compiled twice in memory
/// (before and after) under `profile` and the repository's
/// `ontology/vocabulary.yaml`, unless no page changes.
///
/// A [`Kind::Syntax`] plan is refused when the after-compile shows an identity
/// change, a visibility change, a newly unsatisfiable class, or fails where the
/// before-compile succeeded. A non-zero asserted-triple delta is reported but
/// does not by itself refuse: body text legitimately feeds definitions and
/// links, and the plan shows exactly which triples moved.
///
/// # Errors
/// The vault cannot be read or the vocabulary cannot be loaded.
pub fn plan(
    repo_root: &Path,
    vaults: &[VaultKind],
    migration: &dyn Migration,
    profile: &Profile,
) -> Result<Plan, MigrateError> {
    // The layout is checked first: a repository whose layout is refused has
    // nothing read from it on the migration's behalf.
    profile
        .layout
        .validate(repo_root)
        .map_err(|e| MigrateError::Input(e.to_string()))?;
    for kind in vaults {
        profile
            .layout
            .root_of(repo_root, *kind)
            .map_err(|e| MigrateError::Input(e.to_string()))?;
    }
    let prepared = migration.prepare(repo_root)?;
    let migration: &dyn Migration = prepared.as_deref().unwrap_or(migration);
    // A plain vault has no vocabulary file and compiles under the generic one.
    let vocab_path = repo_root.join("ontology/vocabulary.yaml");
    let vocab = if vocab_path.is_file() {
        Vocabulary::load(&vocab_path)
            .map_err(|e| MigrateError::Input(format!("ontology/vocabulary.yaml: {e}")))?
    } else {
        Vocabulary::generic()
    };
    let roster = Roster::discover(repo_root);
    let mut considered = read_considered(repo_root, &profile.layout, vaults)?;
    // Files that are not pages but are rewritten with them (a vocabulary, a
    // roster): planned like pages, never compiled as pages.
    let extra: BTreeSet<String> = migration.extra_paths().into_iter().collect();
    for rel in &extra {
        let path = repo_root.join(rel);
        if path.is_file() {
            let bytes = std::fs::read(&path).map_err(|e| MigrateError::io(&path, e))?;
            considered.push(Considered {
                rel: rel.clone(),
                bytes,
            });
        }
    }
    considered.sort_by(|a, b| a.rel.cmp(&b.rel));

    let mut digest_input = String::new();
    let mut pages: Vec<PagePlan> = Vec::new();
    let mut unchanged = 0usize;
    let (mut changes, mut refused) = (0usize, 0usize);
    // Post-migration source for every changed page, to compile the "after".
    let mut after_text: BTreeMap<String, String> = BTreeMap::new();
    let mut texts: Vec<(String, String)> = Vec::new();
    for c in &considered {
        let sha = sha256_hex(&c.bytes);
        let _ = writeln!(digest_input, "{}\0{}", c.rel, sha);
        let Ok(text) = std::str::from_utf8(&c.bytes) else {
            refused += 1;
            pages.push(PagePlan {
                path: c.rel.clone(),
                disposition: Disposition::Refused,
                before: sha,
                after: None,
                summary: "not valid UTF-8".to_owned(),
            });
            if !extra.contains(&c.rel) {
                texts.push((
                    c.rel.clone(),
                    String::from_utf8_lossy(&c.bytes).into_owned(),
                ));
            }
            continue;
        };
        if !extra.contains(&c.rel) {
            texts.push((c.rel.clone(), text.to_owned()));
        }
        match migration.transform(&c.rel, text) {
            Transform::Unchanged => unchanged += 1,
            Transform::Changed { source, summary } => {
                if source.as_bytes() == c.bytes.as_slice() {
                    unchanged += 1;
                    continue;
                }
                changes += 1;
                pages.push(PagePlan {
                    path: c.rel.clone(),
                    disposition: Disposition::Change,
                    before: sha,
                    after: Some(sha256_hex(source.as_bytes())),
                    summary,
                });
                after_text.insert(c.rel.clone(), source);
            }
            Transform::Refused(reason) => {
                refused += 1;
                pages.push(PagePlan {
                    path: c.rel.clone(),
                    disposition: Disposition::Refused,
                    before: sha,
                    after: None,
                    summary: reason,
                });
            }
        }
    }
    pages.sort_by(|a, b| a.path.cmp(&b.path));
    let mut classes: BTreeMap<String, usize> = BTreeMap::new();
    for p in pages
        .iter()
        .filter(|p| p.disposition == Disposition::Change)
    {
        for class in migration.classify(&p.summary) {
            *classes.entry(class).or_insert(0) += 1;
        }
    }
    let external_input = migration.external_input_digest();
    if let Some(external) = &external_input {
        let _ = writeln!(digest_input, "external-input\0{external}");
    }
    let input_digest = sha256_hex(digest_input.as_bytes());

    // The vocabulary and roster the migrated tree is read under: the migrated
    // text of the two files when the migration rewrites them.
    let migrated_vocab = after_text
        .get("ontology/vocabulary.yaml")
        .map(|t| Vocabulary::from_yaml_str(t))
        .transpose()
        .map_err(|e| MigrateError::Input(format!("migrated ontology/vocabulary.yaml: {e}")))?;
    let migrated_roster = after_text
        .get("ontology/attribution.yaml")
        .map(|t| Roster::from_yaml_str(t));
    let after_vocab = migrated_vocab.as_ref().unwrap_or(&vocab);
    let after_roster = migrated_roster.as_ref().unwrap_or(&roster);
    let deltas = semantic_delta(
        repo_root,
        (&vocab, &roster),
        (after_vocab, after_roster),
        profile,
        &texts,
        &after_text,
    );

    let mut reasons = Vec::new();
    if migration.validates_result() {
        reasons.extend(validate_result(
            repo_root,
            profile,
            vaults,
            (after_vocab, after_roster),
            &texts,
            &after_text,
        ));
    }
    if migration.kind() == Kind::Syntax && !after_text.is_empty() {
        if !deltas.identity.is_empty()
            || !deltas.resources_added.is_empty()
            || !deltas.resources_removed.is_empty()
        {
            reasons.push(format!(
                "syntax migration changes identity: {} field(s), {} resource(s) added, {} removed",
                deltas.identity.len(),
                deltas.resources_added.len(),
                deltas.resources_removed.len()
            ));
        }
        if !deltas.visibility.is_empty() {
            reasons.push(format!(
                "syntax migration changes visibility of {} page(s)",
                deltas.visibility.len()
            ));
        }
        if !deltas.newly_unsatisfiable.is_empty() {
            reasons.push(format!(
                "syntax migration makes {} class(es) unsatisfiable",
                deltas.newly_unsatisfiable.len()
            ));
        }
        if deltas
            .notes
            .iter()
            .any(|n| n.starts_with("after-compile failed"))
        {
            reasons.push("the knowledge vault no longer compiles after the migration".to_owned());
        }
    }

    Ok(Plan {
        schema: 1,
        migration: MigrationRef::of(migration),
        vaults: {
            // Role names: the plan's `vaults` is an output key, not a folder list.
            let mut v: Vec<String> = vaults.iter().map(|k| k.role_name().to_owned()).collect();
            v.sort();
            v.dedup();
            v
        },
        input_digest,
        pages_considered: considered.len(),
        unchanged,
        changes,
        refused,
        status: if reasons.is_empty() {
            PlanStatus::Ready
        } else {
            PlanStatus::Refused
        },
        reasons,
        external_input,
        classes,
        pages,
        deltas,
    })
}

/// Validate the migrated tree: every page of the selected vaults with its
/// migrated text where it changes, under the migrated vocabulary and roster,
/// each vault seeing the other as its sibling. Returns one refusal reason per
/// vault with an error, naming the codes and the first few errors, and one
/// when a vault cannot be built at all.
fn validate_result(
    repo_root: &Path,
    profile: &Profile,
    vaults: &[VaultKind],
    (vocab, roster): (&Vocabulary, &Roster),
    texts: &[(String, String)],
    after_text: &BTreeMap<String, String>,
) -> Vec<String> {
    use crate::check::validate::{validate_with, Siblings};
    use crate::ir::model::Corpus;

    let mut reasons = Vec::new();
    let mut kinds: Vec<VaultKind> = vaults.to_vec();
    kinds.sort_by_key(|k| k.role_name());
    kinds.dedup();
    let mut built = Vec::new();
    for kind in &kinds {
        let pages: Vec<SnapshotPage> = texts
            .iter()
            .filter(|(rel, _)| in_vault(&profile.layout, *kind, rel))
            .map(|(rel, text)| SnapshotPage {
                rel: rel.clone(),
                text: after_text.get(rel).unwrap_or(text).clone(),
            })
            .collect();
        match vault_from(repo_root, &profile.layout, *kind, &pages) {
            Ok(v) => built.push(v),
            Err(e) => reasons.push(format!(
                "the migrated {} vault does not load: {e}",
                kind.role_name()
            )),
        }
    }
    let roster_ref = (!(roster.is_empty() && roster.principals().is_empty())).then_some(roster);
    for vault in &built {
        let corpus = Corpus::build_with(vault, vocab, roster_ref);
        let siblings = Siblings {
            vaults: built.iter().filter(|v| v.kind != vault.kind).collect(),
            roster: roster_ref,
        };
        let report = validate_with(profile, vault, &corpus, vocab, &siblings);
        let errors = report.errors();
        if errors.is_empty() {
            continue;
        }
        let mut by_code: BTreeMap<&str, usize> = BTreeMap::new();
        for e in &errors {
            *by_code.entry(e.code.as_str()).or_insert(0) += 1;
        }
        let codes: Vec<String> = by_code.iter().map(|(c, n)| format!("{c} x{n}")).collect();
        let first: Vec<String> = errors
            .iter()
            .take(EXAMPLES)
            .map(|e| format!("{}: {} {}", e.path, e.code, e.message))
            .collect();
        reasons.push(format!(
            "the migrated {} vault would not validate: {} error(s) ({}); first: {}",
            vault.kind.role_name(),
            errors.len(),
            codes.join(", "),
            first.join(" | ")
        ));
    }
    reasons
}

/// A zero inferred delta, when a classifier is built in.
fn zero_inferred() -> Option<InferredDelta> {
    cfg!(feature = "whelk-el").then(InferredDelta::default)
}

fn semantic_delta(
    repo_root: &Path,
    (vocab, roster): (&Vocabulary, &Roster),
    (after_vocab, after_roster): (&Vocabulary, &Roster),
    profile: &Profile,
    texts: &[(String, String)],
    after_text: &BTreeMap<String, String>,
) -> SemanticDelta {
    let mut d = SemanticDelta::default();
    if after_text.is_empty() {
        d.compiled = true;
        d.inferred = zero_inferred();
        d.notes
            .push("no page changes: nothing to compile".to_owned());
        return d;
    }

    // Visibility and identity are read straight off the page sources, for both
    // vaults.
    let mut res_before = BTreeSet::new();
    let mut res_after = BTreeSet::new();
    for (rel, before) in texts {
        let Some(new) = after_text.get(rel) else {
            if let Some((_, ids)) = identity_of(&profile.layout, vocab, rel, before) {
                res_before.insert(ids[0].1.clone());
                res_after.insert(ids[0].1.clone());
            }
            continue;
        };
        let (Some((pb, ib)), Some((pa, ia))) = (
            identity_of(&profile.layout, vocab, rel, before),
            identity_of(&profile.layout, after_vocab, rel, new),
        ) else {
            d.notes.push(format!(
                "after-compile failed: {rel} does not parse before or after"
            ));
            continue;
        };
        if pb != pa {
            d.visibility.push(VisibilityChange {
                path: rel.clone(),
                before: pb,
                after: pa,
            });
        }
        res_before.insert(ib[0].1.clone());
        res_after.insert(ia[0].1.clone());
        for (b, a) in ib.iter().zip(ia.iter()) {
            if b.1 != a.1 {
                d.identity.push(IdentityChange {
                    path: rel.clone(),
                    field: b.0.clone(),
                    before: b.1.clone(),
                    after: a.1.clone(),
                });
            }
        }
    }
    d.resources_added = res_after.difference(&res_before).cloned().collect();
    d.resources_removed = res_before.difference(&res_after).cloned().collect();

    // Triples and inference come from compiling the knowledge vault.
    let knowledge: Vec<SnapshotPage> = texts
        .iter()
        .filter(|(rel, _)| in_vault(&profile.layout, VaultKind::Knowledge, rel))
        .map(|(rel, text)| SnapshotPage {
            rel: rel.clone(),
            text: text.clone(),
        })
        .collect();
    if !after_text
        .keys()
        .any(|r| in_vault(&profile.layout, VaultKind::Knowledge, r))
    {
        d.compiled = true;
        d.inferred = zero_inferred();
        d.notes
            .push("no knowledge page changes: ontology compile deltas are zero".to_owned());
        return d;
    }
    let migrated: Vec<SnapshotPage> = knowledge
        .iter()
        .map(|p| SnapshotPage {
            rel: p.rel.clone(),
            text: after_text
                .get(&p.rel)
                .cloned()
                .unwrap_or_else(|| p.text.clone()),
        })
        .collect();
    let before = compile_knowledge(repo_root, &knowledge, profile, vocab, roster);
    let after = compile_knowledge(repo_root, &migrated, profile, after_vocab, after_roster);
    match (before, after) {
        (Ok(b), Ok(a)) => {
            d.compiled = true;
            d.asserted = multiset_delta(&b.triples, &a.triples);
            if let (Some(bi), Some(ai)) = (&b.inferred, &a.inferred) {
                d.inferred = Some(pairs_delta(bi, ai));
            } else {
                d.notes
                    .push("no classifier built in: inferred delta not computed".to_owned());
            }
            if let (Some(bu), Some(au)) = (&b.unsatisfiable, &a.unsatisfiable) {
                d.newly_unsatisfiable = au.difference(bu).cloned().collect();
            }
        }
        (Err(e), Ok(_)) => {
            d.notes.push(format!("before-compile failed: {e}"));
        }
        (Ok(_), Err(e)) => {
            d.notes.push(format!("after-compile failed: {e}"));
        }
        (Err(b), Err(a)) => {
            d.notes.push(format!("before-compile failed: {b}"));
            d.notes.push(format!("compile still fails after: {a}"));
        }
    }
    d
}
