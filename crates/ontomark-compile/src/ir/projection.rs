//! The public build boundary — a port of `pipeline/public_projection.py`.
//!
//! This is the security-relevant half of the build. Three things happen here
//! and all three must keep happening:
//!
//! 1. **Input census** ([`inspect_inputs`]). Every markdown file under the
//!    vault root is accounted for before the parser gets a chance to silently
//!    drop it. A `public` value that is not a real boolean is refusal, not
//!    coercion — "true" the string never becomes publication permission.
//! 2. **Identity collision check.** If one identity (page id, slug or IRI) is
//!    claimed by both a public and a private page, the build stops. Otherwise a
//!    rename could leak a private page through a public IRI.
//! 3. **Reference redaction** ([`project`]). Filtering precedes the closure, so
//!    a private intermediate class never enters inferred ancestry. Only
//!    references to private pages are removed (`build::redact`); free text,
//!    a private page's name written in prose included, is published as
//!    written (ADR-OM-014, 21 December 2026).
//!
//! Pages under a dot-directory or an unpublished namespace are force-marked
//! private and carried into the marker set, so an incoming link cannot make a
//! held page public.

use std::collections::{BTreeMap, HashSet};
use std::path::Path;

use crate::input::frontmatter;
use crate::input::page::is_unpublished;
use crate::input::page::Vault;
use crate::input::vocabulary::Vocabulary;
use indexmap::IndexMap;

use crate::input::slug::slugify;
use crate::ir::model::{
    ClassRecord, Conjunct, Corpus, EntityType, Ref, SourceFact, StatementFact, SupersessionFact,
    V3Facts,
};
use crate::profile::Profile;

/// An input could not safely cross the public build boundary.
#[derive(Debug, thiserror::Error)]
pub enum PublicationBlocked {
    /// The census found inputs it cannot classify.
    #[error("public build refused input census: {0}")]
    Census(String),
    /// One identity is claimed by both a public and a private page. The
    /// message withholds it: it is a private page's name.
    #[error(
        "public/private identity collision: a public page and a private page share an id, slug or \
         IRI (withheld here; shown at a local terminal); resolve in the authoring source"
    )]
    Collision(String),
    /// Two public pages claim one published slug.
    #[error("slug `{0}` is claimed by two public working pages")]
    SharedSlug(String),
    /// The mask over private names could not be built, so nothing may be
    /// published.
    #[error("the mask over private names could not be built: {0}")]
    Mask(String),
}

/// The `census.json` document.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Census {
    /// Schema version of the census policy.
    pub policy_version: u32,
    /// Pages with `public: true`.
    pub public_pages: usize,
    /// Pages with `public: false` or no flag.
    pub non_public_pages: usize,
    /// Always zero: a rejected input raises instead of being counted.
    pub rejected: usize,
    /// Files skipped by directory rule or missing frontmatter.
    pub excluded: usize,
    /// Files that produced a page.
    pub parsed: usize,
    /// Every raw counter, so the arithmetic is auditable.
    pub counts: BTreeMap<String, usize>,
    /// `true` when every input file is accounted for exactly once.
    pub balanced: bool,
}

/// The census as `api/census.json` publishes it: the public pages and
/// whether every input file was accounted for, and nothing about the pages
/// that are not published. How many private pages, journals, templates or
/// excluded files a vault holds is not the public's to read;
/// the whole [`Census`] stays in the build's local report
/// (`ontomark build --stats`).
#[derive(Debug, Clone, serde::Serialize, PartialEq, Eq)]
pub struct PublishedCensus {
    /// Schema version of the census policy.
    pub policy_version: u32,
    /// Pages the build publishes.
    pub public_pages: usize,
    /// Always zero: a rejected input refuses the build.
    pub rejected: usize,
    /// `true` when every input file is accounted for exactly once.
    pub balanced: bool,
}

impl Census {
    /// What `api/census.json` publishes of this census.
    #[must_use]
    pub fn published(&self) -> PublishedCensus {
        PublishedCensus {
            policy_version: self.policy_version,
            public_pages: self.public_pages,
            rejected: self.rejected,
            balanced: self.balanced,
        }
    }

    /// This census and `other`'s, added: the census of a build that publishes
    /// two vaults (`--vault all`, `--scope machine`), so `api/census.json`
    /// counts every page the build publishes. Balanced when both are.
    #[must_use]
    pub fn merged(&self, other: &Census) -> Census {
        let mut counts = self.counts.clone();
        for (key, n) in &other.counts {
            *counts.entry(key.clone()).or_insert(0) += n;
        }
        Census {
            policy_version: self.policy_version,
            public_pages: self.public_pages + other.public_pages,
            non_public_pages: self.non_public_pages + other.non_public_pages,
            rejected: self.rejected + other.rejected,
            excluded: self.excluded + other.excluded,
            parsed: self.parsed + other.parsed,
            counts,
            balanced: self.balanced && other.balanced,
        }
    }

    /// This census with `yielded` public working pages moved out of the public
    /// count into their own counter, `included_public_yielded`: under
    /// `--scope machine` a public working page whose identity a public
    /// knowledge page holds publishes no record of its own (the knowledge page
    /// is published instead), so it is not counted as published. Every input
    /// is still accounted for once, and `parsed` still counts it.
    #[must_use]
    pub fn with_yielded(mut self, yielded: usize) -> Census {
        if yielded == 0 {
            return self;
        }
        let moved = yielded.min(self.public_pages);
        self.public_pages -= moved;
        if let Some(n) = self.counts.get_mut("included_public") {
            *n -= moved.min(*n);
        }
        *self
            .counts
            .entry("included_public_yielded".to_owned())
            .or_insert(0) += moved;
        self
    }
}

/// Walk the vault at `root` (skipping
/// [`crate::input::page::EXCLUDED_DIRS`]) and account for every markdown file.
///
/// # Errors
/// [`PublicationBlocked::Census`] when any file has an invalid or conflicting
/// publication flag, an unclosed frontmatter fence, or cannot be read.
pub fn inspect_inputs(root: impl AsRef<Path>) -> Result<Census, PublicationBlocked> {
    let root = root.as_ref();
    let walk = crate::input::page::walk_pages(root, crate::input::page::EXCLUDED_DIRS)
        .map_err(|e| PublicationBlocked::Census(format!("cannot walk {}: {e}", root.display())))?;
    inspect_walk(root, &walk)
}

/// [`inspect_inputs`] over a walk the caller already made, so a build walks
/// the vault root once for the census and the load (OM-00 step 1).
///
/// The census and the vault load share one listing and one skip rule: a
/// hidden-directory or excluded-folder skip counts as `excluded_directory`, a
/// non-regular `.md` entry as `excluded_not_regular_file`, and both are
/// visible in the counts.
///
/// # Errors
/// As [`inspect_inputs`].
pub fn inspect_walk(
    root: &Path,
    walk: &crate::input::page::PageWalk,
) -> Result<Census, PublicationBlocked> {
    inspect_walk_under(root, walk, crate::input::page::VaultKind::Knowledge, None)
}

/// [`inspect_walk`] that counts a page as public by
/// [`is_published_in`](crate::check::v3::state::is_published_in), the one
/// fail-closed rule the staging and the link resolver use too, for a vault of
/// `kind` read under `vocab` (`None` is the version 2 rule). A page whose
/// `public` flag says `true` but whose `visibility` says otherwise is counted
/// non-public, and so is a page in a held-back folder.
///
/// # Errors
/// As [`inspect_inputs`].
pub fn inspect_walk_under(
    root: &Path,
    walk: &crate::input::page::PageWalk,
    kind: crate::input::page::VaultKind,
    vocab: Option<&crate::input::vocabulary::Vocabulary>,
) -> Result<Census, PublicationBlocked> {
    use crate::input::page::SkipReason;
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    let mut bump = |k: &str| *counts.entry(k.to_owned()).or_insert(0) += 1;

    for skip in &walk.skipped {
        bump("input_files");
        bump(match skip.reason {
            SkipReason::HiddenDirectory | SkipReason::ExcludedDirectory => "excluded_directory",
            SkipReason::NotARegularFile => "excluded_not_regular_file",
            SkipReason::SuffixCase => "excluded_suffix_case",
        });
    }
    for path in &walk.files {
        bump("input_files");
        let rel = path.strip_prefix(root).unwrap_or(path);
        if is_unpublished(rel) {
            bump("excluded_directory");
            continue;
        }
        // A page whose metadata cannot be read refuses the build, because it
        // might be public; in a place that is never published it cannot be,
        // so it is counted private (and `validate` reports it).
        let unreadable = if crate::input::page::never_published(rel) {
            "included_private"
        } else {
            "invalid_input"
        };
        let Ok(text) = std::fs::read_to_string(path) else {
            bump(unreadable);
            continue;
        };
        let split = frontmatter::split(&text);
        if split.unterminated {
            // An opening fence with no close is a malformed page, not a
            // private one (S3.3).
            bump(unreadable);
            continue;
        }
        let Some(yaml) = split.yaml else {
            bump("excluded_no_frontmatter");
            continue;
        };
        let Ok(fm) = frontmatter::Frontmatter::parse(yaml) else {
            bump(unreadable);
            continue;
        };
        // Never coerce a string or a number into publication permission: only a
        // real YAML boolean counts, and anything else refuses the build.
        match fm.get("public") {
            None | Some(serde_norway::Value::Bool(_)) => {}
            Some(_) if crate::input::page::never_published(rel) => {}
            Some(_) => {
                bump("invalid_publication_flag");
                continue;
            }
        }
        // The count follows the rule that publishes: `public: true` beside a
        // `visibility` that says otherwise is private, here as everywhere.
        let public = crate::input::page::parse_page(root, path, &text)
            .is_ok_and(|page| crate::check::v3::state::is_published_in(&page, kind, vocab));
        bump(if public {
            "included_public"
        } else {
            "included_private"
        });
    }

    let invalid: usize = counts
        .iter()
        .filter(|(k, _)| k.starts_with("invalid_") || k.starts_with("conflicting_"))
        .map(|(_, v)| *v)
        .sum();
    if invalid > 0 {
        return Err(PublicationBlocked::Census(
            serde_json::to_string(&counts).unwrap_or_default(),
        ));
    }

    let get = |k: &str| counts.get(k).copied().unwrap_or(0);
    let input_files = get("input_files");
    let accounted: usize = counts
        .iter()
        .filter(|(k, _)| k.as_str() != "input_files")
        .map(|(_, v)| *v)
        .sum();

    Ok(Census {
        policy_version: 1,
        public_pages: get("included_public"),
        non_public_pages: get("included_private"),
        // Always 0: a page the census cannot classify refuses the whole build
        // above, so nothing is ever "rejected" in a census that is returned.
        // Kept because `api/census.json` is a published shape.
        rejected: 0,
        excluded: get("excluded_directory")
            + get("excluded_no_frontmatter")
            + get("excluded_not_regular_file")
            + get("excluded_suffix_case"),
        parsed: get("included_public") + get("included_private"),
        balanced: input_files == accounted,
        counts,
    })
}

/// Identities belonging to **held** pages, so an incoming link cannot publish
/// one.
///
/// A held page is a page that exists, is loaded by the vault, is reachable by
/// `validate`, `find` and `retrieve`, and is deliberately never published: an
/// [`crate::input::page::UNPUBLISHED_DIRS`] folder. Its identities are collected
/// here so a link from a public page cannot drag it into the bundle.
///
/// A **dot-directory is not a held page** — `.deleted/` and `.trash/` are
/// tombstones, `.obsidian/` is editor state, and none of them is part of the
/// corpus at all (the vault walk reports them as skips). Collecting a
/// tombstone's identity blocked the live page that replaced it: the
/// `.deleted/Recurrent-Neural-Network.md` tombstone and the public
/// `Recurrent Neural Network.md` slugify to the same thing, and the build
/// refused the whole bundle over a page that had been deleted on purpose.
/// Deletion is not a publication hold.
///
/// # Errors
/// `std::io::Error` when the tree cannot be walked. (A page that fails to
/// parse is skipped: the vault load has already refused it by then.)
pub fn excluded_identities(root: impl AsRef<Path>) -> Result<HashSet<String>, std::io::Error> {
    let root = root.as_ref();
    let walk = crate::input::page::walk_pages(root, crate::input::page::EXCLUDED_DIRS)
        .map_err(|e| std::io::Error::other(e.to_string()))?;
    let mut out = HashSet::new();
    for path in &walk.files {
        let rel = path.strip_prefix(root).unwrap_or(path);
        if !is_unpublished(rel) {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else {
            continue;
        };
        let id = rel.with_extension("").to_string_lossy().replace('\\', "/");
        let Ok(page) = crate::input::page::Page::parse(path, rel, &id, &text) else {
            continue;
        };
        held_identities(&page, &id, &mut out);
    }
    Ok(out)
}

/// [`excluded_identities`] from a vault that is already loaded: the held pages
/// are in [`Vault::pages`] (the walk does not apply the publication rule), so
/// no second walk or parse is needed.
#[must_use]
pub fn excluded_identities_of(vault: &Vault) -> HashSet<String> {
    let mut out = HashSet::new();
    for page in &vault.pages {
        if is_unpublished(&page.rel_path) {
            held_identities(page, &page.id, &mut out);
        }
    }
    out
}

fn held_identities(page: &crate::input::page::Page, id: &str, out: &mut HashSet<String>) {
    out.insert(id.to_owned());
    out.insert(page.slug());
    if let Some(r) = page.frontmatter.text("resource") {
        out.insert(r);
    }
    out.insert(page.title());
}

/// A page's identity values: its id, slug, page IRI and class IRI.
/// A private record with every identity it shares with a public knowledge page
/// blanked. The shared values are public by right (the knowledge page publishes
/// them), so they must not count as private markers or as collisions; every
/// other identity and the record's names stay private. Public records pass
/// through unchanged: a public twin is decided by the yield rule, not here.
fn strip_shared_public_identity(mut record: ClassRecord, public: &HashSet<String>) -> ClassRecord {
    if record.public {
        return record;
    }
    for field in [
        &mut record.page_id,
        &mut record.slug,
        &mut record.page_iri,
        &mut record.iri,
    ] {
        if public.contains(field.as_str()) {
            field.clear();
        }
    }
    record
}

fn identity(record: &ClassRecord) -> Vec<String> {
    [
        record.page_id.clone(),
        record.slug.clone(),
        record.page_iri.clone(),
        record.iri.clone(),
    ]
    .into_iter()
    .filter(|v| !v.is_empty())
    .collect()
}

/// The identities of the pages that are not public, and of the public ones:
/// what a structured reference in a record (a relation target, a parent, a
/// curated link, a source, a statement value, a supersession) is checked
/// against.
///
/// Records are built from pages [`PrivateLinks::clean_page`](crate::build::redact::PrivateLinks::clean_page)
/// has already cleaned, so this is the second line: it catches a reference the
/// corpus resolved to a private identity by its own rules (a slug-formed IRI,
/// a held page's identity). It never touches free text: a record's title,
/// label, definition, body, aliases and every other string are published as
/// the cleaned page has them.
#[derive(Debug)]
struct Identities {
    private: HashSet<String>,
    public: HashSet<String>,
}

impl Identities {
    /// `true` when `iri` is a private identity, or an IRI minted under one
    /// (followed by `#`, `/` or `?`) that is not a public identity.
    fn names_private(&self, iri: &str) -> bool {
        if iri.is_empty() || self.public.contains(iri) {
            return false;
        }
        if self.private.contains(iri) {
            return true;
        }
        iri.contains(':')
            && iri
                .char_indices()
                .filter(|(_, c)| matches!(c, '#' | '/' | '?'))
                .any(|(i, _)| {
                    let base = &iri[..i];
                    base.contains(':') && self.private.contains(base) && !self.public.contains(base)
                })
    }

    fn is_private_ref(&self, r: &Ref) -> bool {
        self.names_private(&r.iri)
    }

    fn clean_refs(&self, refs: &[Ref]) -> Vec<Ref> {
        refs.iter()
            .filter(|r| !self.is_private_ref(r))
            .cloned()
            .collect()
    }

    /// `r` without any reference to a private identity; every other field as
    /// it is.
    fn clean_record(&self, r: &ClassRecord) -> ClassRecord {
        let mut relations: IndexMap<&'static str, Vec<Ref>> = IndexMap::new();
        for (key, refs) in &r.relations {
            let cleaned = self.clean_refs(refs);
            if !cleaned.is_empty() {
                relations.insert(key, cleaned);
            }
        }
        ClassRecord {
            v3: r.v3.as_deref().map(|facts| Box::new(self.clean_v3(facts))),
            sub_class_of: self.clean_refs(&r.sub_class_of),
            instance_of: self.clean_refs(&r.instance_of),
            relations,
            links: self.clean_refs(&r.links),
            defines_as: self.clean_definition(&r.defines_as),
            ..r.clone()
        }
    }

    /// The version 3 facts as the public surfaces may carry them. An entry
    /// whose identity names a private page (a source target, a statement value
    /// or replacement, a supersession target) is dropped whole, and a dropped
    /// source is counted in `sources_withheld`. Free text (a source's
    /// `locator` and `at`, a statement's `reason`, `via`) is kept as written.
    fn clean_v3(&self, facts: &V3Facts) -> V3Facts {
        let mut withheld = facts.sources_withheld;
        let sources: Vec<SourceFact> = facts
            .sources
            .iter()
            .filter(|s| {
                let private = self.names_private(&s.target);
                withheld += usize::from(private);
                !private
            })
            .cloned()
            .collect();
        let kept_ids: HashSet<&str> = sources.iter().map(|s| s.id.as_str()).collect();
        let dropped_ids: HashSet<&str> = facts
            .sources
            .iter()
            .map(|s| s.id.as_str())
            .filter(|id| !kept_ids.contains(id))
            .collect();
        let statements = facts
            .statements
            .iter()
            .filter(|s| {
                !self.names_private(&s.value)
                    && !s
                        .replaced_by
                        .as_deref()
                        .is_some_and(|r| self.names_private(r))
            })
            .map(|s| StatementFact {
                sources: s
                    .sources
                    .iter()
                    .filter(|id| !dropped_ids.contains(id.as_str()))
                    .cloned()
                    .collect(),
                ..s.clone()
            })
            .collect();
        V3Facts {
            superseded_by: facts
                .superseded_by
                .iter()
                .filter(|iri| !self.names_private(iri))
                .cloned()
                .collect(),
            supersedes: facts
                .supersedes
                .iter()
                .filter(|s| !s.target.as_deref().is_some_and(|t| self.names_private(t)))
                .cloned()
                .collect::<Vec<SupersessionFact>>(),
            statements,
            sources,
            sources_withheld: withheld,
            ..facts.clone()
        }
    }

    /// A definition naming a private class is withheld **whole** (ADR-2124):
    /// dropping only the private conjunct would weaken the definition and
    /// classify more public classes under it than its author meant.
    fn clean_definition(&self, conjuncts: &[Conjunct]) -> Vec<Conjunct> {
        if conjuncts.iter().any(|c| self.is_private_ref(c.target())) {
            return Vec::new();
        }
        conjuncts.to_vec()
    }
}

/// The second layer over private names in machine outputs: every private marker
/// that release 0.16.0 masked is masked again, in the same fields, with the
/// same text, so no release publishes a name that one before it hid
/// (ADR-OM-014).
///
/// The first layer is the check of `gate` and `build`
/// (`check::private_names`), which refuses a name before it gets here. The mask
/// covers what that check only warns of (short names, vocabulary words). A
/// name the corpus's owner allows is not masked. The staged Markdown is not
/// masked, and never was.
#[derive(Debug)]
struct Mask {
    automaton: Option<aho_corasick::AhoCorasick>,
    markers: HashSet<String>,
}

/// What stands in for a masked name.
const MASKED: &str = "[private]";

impl Mask {
    fn new(markers: HashSet<String>) -> Result<Self, PublicationBlocked> {
        let mut sorted: Vec<&String> = markers.iter().filter(|m| !m.is_empty()).collect();
        sorted.sort();
        let automaton = if sorted.is_empty() {
            None
        } else {
            // Fail closed: without the automaton nothing is published.
            Some(
                aho_corasick::AhoCorasick::new(sorted)
                    .map_err(|e| PublicationBlocked::Mask(e.to_string()))?,
            )
        };
        Ok(Self { automaton, markers })
    }

    /// `text` with every marker that stands alone replaced; a marker next to a
    /// letter, a digit, `_` or `-` is part of another word.
    fn text(&self, text: &str) -> String {
        let Some(automaton) = &self.automaton else {
            return text.to_owned();
        };
        let part = |c: Option<char>| c.is_some_and(|c| c.is_alphanumeric() || c == '_' || c == '-');
        let mut found: Vec<(usize, usize)> = automaton
            .find_overlapping_iter(text)
            .map(|m| (m.start(), m.end()))
            .filter(|(from, to)| {
                !part(text[..*from].chars().next_back()) && !part(text[*to..].chars().next())
            })
            .collect();
        // Leftmost, then longest.
        found.sort_by_key(|(from, to)| (*from, std::cmp::Reverse(*to)));
        let mut out = String::with_capacity(text.len());
        let mut at = 0;
        for (from, to) in found {
            if from >= at {
                out.push_str(&text[at..from]);
                out.push_str(MASKED);
                at = to;
            }
        }
        out.push_str(&text[at..]);
        out
    }

    fn opt(&self, text: Option<&String>) -> Option<String> {
        text.map(|t| self.text(t))
    }

    fn reference(&self, r: &Ref) -> Ref {
        Ref {
            iri: self.text(&r.iri),
            label: self.text(&r.label),
        }
    }

    fn references(&self, refs: &[Ref]) -> Vec<Ref> {
        refs.iter().map(|r| self.reference(r)).collect()
    }

    fn json(&self, value: &serde_json::Value) -> serde_json::Value {
        use serde_json::Value;
        match value {
            Value::String(s) => Value::String(self.text(s)),
            Value::Array(items) => items.iter().map(|v| self.json(v)).collect(),
            Value::Object(map) => map
                .iter()
                .map(|(k, v)| (self.text(k), self.json(v)))
                .collect::<serde_json::Map<_, _>>()
                .into(),
            _ => value.clone(),
        }
    }

    /// An alias of a public page: a private name inside a longer alias is
    /// masked; an alias that is that name whole is the public page's own.
    fn alias(&self, alias: &str) -> String {
        if self.markers.contains(alias) {
            alias.to_owned()
        } else {
            self.text(alias)
        }
    }

    fn record(&self, r: ClassRecord) -> ClassRecord {
        ClassRecord {
            slug: self.text(&r.slug),
            title: self.text(&r.title),
            page_iri: self.text(&r.page_iri),
            iri: self.text(&r.iri),
            label: self.text(&r.label),
            domain: self.text(&r.domain),
            definition: self.text(&r.definition),
            maturity: self.text(&r.maturity),
            legacy_term_id: self.text(&r.legacy_term_id),
            attestations: r
                .attestations
                .iter()
                .map(|(key, value)| (key.clone(), self.json(value)))
                .collect(),
            v3: r.v3.as_deref().map(|facts| Box::new(self.v3(facts))),
            sub_class_of: self.references(&r.sub_class_of),
            instance_of: self.references(&r.instance_of),
            relations: r
                .relations
                .iter()
                .map(|(key, refs)| (*key, self.references(refs)))
                .collect(),
            links: self.references(&r.links),
            aliases: r.aliases.iter().map(|a| self.alias(a)).collect(),
            body: self.text(&r.body),
            defines_as: r
                .defines_as
                .iter()
                .map(|c| match c {
                    Conjunct::Named(r) => Conjunct::Named(self.reference(r)),
                    Conjunct::Some { relation, filler } => Conjunct::Some {
                        relation: relation.clone(),
                        filler: self.reference(filler),
                    },
                })
                .collect(),
            ..r
        }
    }

    /// The free text of the version 3 facts, which 0.16.0 did not mask.
    fn v3(&self, facts: &V3Facts) -> V3Facts {
        V3Facts {
            via: self.opt(facts.via.as_ref()),
            supersedes: facts
                .supersedes
                .iter()
                .map(|s| SupersessionFact {
                    reason: self.text(&s.reason),
                    ..s.clone()
                })
                .collect(),
            statements: facts
                .statements
                .iter()
                .map(|s| StatementFact {
                    value: self.text(&s.value),
                    reason: self.opt(s.reason.as_ref()),
                    ..s.clone()
                })
                .collect(),
            sources: facts
                .sources
                .iter()
                .map(|s| SourceFact {
                    locator: self.opt(s.locator.as_ref()),
                    ..s.clone()
                })
                .collect(),
            ..facts.clone()
        }
    }
}

/// Add the published web form of every identity, so a private URN cannot
/// reappear as a resolvable web IRI.
fn with_web_forms(profile: &Profile, identities: &mut HashSet<String>) {
    let published: Vec<String> = identities
        .iter()
        .filter_map(|value| profile.iris.project(value))
        .collect();
    identities.extend(published);
}

/// Project `corpus` onto the public set, dropping every reference to a private
/// identity and masking the private names 0.16.0 masked ([`Mask`]).
///
/// `extra_private` carries identities from pages the walk excluded entirely.
///
/// # Errors
/// [`PublicationBlocked::Collision`] when an identity is claimed by both a
/// public and a private page.
#[allow(clippy::implicit_hasher)] // The build always uses the default hasher.
pub fn project(
    profile: &Profile,
    corpus: &Corpus,
    extra_private: &HashSet<String>,
) -> Result<Corpus, PublicationBlocked> {
    project_allowing(profile, corpus, extra_private, &HashSet::new())
}

/// [`project`], leaving the names in `allowed` unmasked.
fn project_allowing(
    profile: &Profile,
    corpus: &Corpus,
    extra_private: &HashSet<String>,
    allowed: &HashSet<String>,
) -> Result<Corpus, PublicationBlocked> {
    let split = Split::checked(&corpus.records, extra_private)?;
    let identities = split.identities(profile);
    let mask = split.mask(profile, allowed)?;
    let records: Vec<ClassRecord> = split
        .public
        .iter()
        .map(|r| mask.record(identities.clean_record(r)))
        .collect();
    Ok(corpus_of(records))
}

/// A [`Corpus`] over `records`, with the class-slug index the projection
/// builds: only records that declare an ontology identity are keyed.
fn corpus_of(records: Vec<ClassRecord>) -> Corpus {
    let mut by_class_slug = IndexMap::new();
    for (i, r) in records.iter().enumerate() {
        if r.has_ontology && !r.iri.is_empty() {
            by_class_slug.entry(r.class_slug()).or_insert(i);
        }
    }
    Corpus {
        records,
        by_class_slug,
    }
}

/// Records divided into the public and the private, once the identity check
/// has passed.
struct Split<'a> {
    public: Vec<&'a ClassRecord>,
    private: Vec<&'a ClassRecord>,
    private_ids: HashSet<String>,
}

impl<'a> Split<'a> {
    /// Divide `records` and refuse when one identity (page id, slug, page IRI
    /// or class IRI) is claimed on both sides. `extra_private` carries the
    /// identities of held pages, which count as private whatever their flag.
    fn checked(
        records: &'a [ClassRecord],
        extra_private: &HashSet<String>,
    ) -> Result<Self, PublicationBlocked> {
        let (public, private): (Vec<&ClassRecord>, Vec<&ClassRecord>) =
            records.iter().partition(|r| r.public);

        let public_ids: HashSet<String> = public.iter().flat_map(|r| identity(r)).collect();
        let mut private_ids: HashSet<String> = private.iter().flat_map(|r| identity(r)).collect();
        private_ids.extend(extra_private.iter().cloned());

        if let Some(clash) = public_ids.intersection(&private_ids).next() {
            return Err(PublicationBlocked::Collision(clash.clone()));
        }
        Ok(Self {
            public,
            private,
            private_ids,
        })
    }

    /// The identity sets for this division, each with its published web
    /// forms. Names (titles, labels, aliases) are not identities and are not
    /// in either set.
    fn identities(&self, profile: &Profile) -> Identities {
        let mut private = self.private_ids.clone();
        with_web_forms(profile, &mut private);
        let mut public: HashSet<String> = self.public.iter().flat_map(|r| identity(r)).collect();
        with_web_forms(profile, &mut public);
        private.retain(|id| !public.contains(id));
        Identities { private, public }
    }

    /// The mask for this division: every private identity with its web form,
    /// and every private title and label, less the titles and labels of public
    /// pages (0.16.0's markers) and the names the corpus allows.
    fn mask(
        &self,
        profile: &Profile,
        allowed: &HashSet<String>,
    ) -> Result<Mask, PublicationBlocked> {
        let names = |records: &[&ClassRecord]| -> HashSet<String> {
            records
                .iter()
                .flat_map(|r| [r.title.clone(), r.label.clone()])
                .collect()
        };
        let public_names = names(&self.public);
        let mut markers = self.private_ids.clone();
        with_web_forms(profile, &mut markers);
        markers.extend(names(&self.private));
        markers.retain(|m| !m.is_empty() && !public_names.contains(m) && !allowed.contains(m));
        Mask::new(markers)
    }
}

/// Build the public projection using the same cross-vault link resolution as
/// the Markdown staging. Every public page is cleaned by
/// [`PrivateLinks::clean_page`](crate::build::redact::PrivateLinks::clean_page),
/// the rule the staged Markdown is rendered by, before resolution and closure,
/// so a reference to a private page (aliases, fragments and targets in the
/// sibling vault included) never reaches a record, and free text reaches every
/// artefact as written.
///
/// Definitions containing a private conjunct are withheld whole; removing one
/// conjunct would weaken the author's definition. The original corpus is
/// checked first so rewriting cannot conceal an identity collision.
///
/// # Errors
/// [`PublicationBlocked::Collision`] for conflicting publication identities.
pub fn project_vault_with_links(
    profile: &Profile,
    vault: &Vault,
    vocab: &Vocabulary,
    extra_private: &HashSet<String>,
    links: &crate::build::redact::PrivateLinks,
) -> Result<Corpus, PublicationBlocked> {
    project_vault_with_links_attributed(profile, vault, vocab, extra_private, links, None)
}

/// [`project_vault_with_links`] reading certification against `roster`, so a
/// `verified` stamp by a human principal's `did:nostr:` key still reads
/// `certified` in the published page API (vocabulary 3). `None` is
/// [`project_vault_with_links`].
///
/// # Errors
/// [`PublicationBlocked::Collision`] for conflicting publication identities.
pub fn project_vault_with_links_attributed(
    profile: &Profile,
    vault: &Vault,
    vocab: &Vocabulary,
    extra_private: &HashSet<String>,
    links: &crate::build::redact::PrivateLinks,
    roster: Option<&crate::build::attribution::Roster>,
) -> Result<Corpus, PublicationBlocked> {
    project(
        profile,
        &Corpus::build_with(vault, vocab, roster),
        extra_private,
    )?;
    let cleaned = clean_vault(vault, links, vocab);
    let mut corpus = Corpus::build_with(&cleaned, vocab, roster);
    // Typed sources are read from the vault as authored and judged by the same
    // `links` that cleaned it: a source naming a non-public page never reaches
    // a record (version 3 only; a no-op under version 2).
    corpus.attach_sources(vault, links);
    project_allowing(profile, &corpus, extra_private, links.allowed())
}

/// `vault` as the public surfaces may see it: held pages forced private, and
/// every public page replaced by
/// [`PrivateLinks::clean_page`](crate::build::redact::PrivateLinks::clean_page)'s
/// copy of it, the copy the staged Markdown is rendered from. Links resolve
/// from the page's own vault (`vault.kind`), then the other.
///
/// One thing is added for the corpus only: the curated `links` set is pinned
/// to the public targets, including an empty set, because removing `links`
/// would silently switch the record back to a scan of all body wikilinks.
fn clean_vault(
    vault: &Vault,
    links: &crate::build::redact::PrivateLinks,
    vocab: &Vocabulary,
) -> Vault {
    let mut cleaned = hold_back(vault);
    for page in &mut cleaned.pages {
        if !crate::check::v3::state::is_public_under(page, vault.kind, vocab) {
            continue;
        }
        let public_links: Vec<serde_norway::Value> = page
            .outbound_links()
            .into_iter()
            .filter(|w| !links.is_private(vault.kind, &w.target))
            .map(|w| serde_norway::Value::String(w.to_string()))
            .collect();
        *page = links.clean_page(vault.kind, page, &mut Default::default());
        page.frontmatter
            .map
            .insert("links".into(), public_links.into());
    }
    cleaned
}

/// `vault` with its held pages forced private and nothing else changed: the
/// raw view the identity check reads, so a page the publish staging holds back
/// is not counted as public.
///
/// A page is made private under **both** visibility rules: `public: false`
/// (version 2, and every knowledge page) and `visibility: private` (a working
/// page under version 3, which `is_public_under` reads instead of `public`).
/// Writing only `public: false` left a version 3 working page in a held-back
/// folder public by its `visibility`, so the hold did nothing.
fn hold_back(vault: &Vault) -> Vault {
    let mut held = vault.clone();
    for page in &mut held.pages {
        if crate::build::publish::held_back(&page.rel_path) {
            page.frontmatter.map.insert("public".into(), false.into());
            if page.frontmatter.map.contains_key("visibility") {
                page.frontmatter
                    .map
                    .insert("visibility".into(), "private".into());
            }
        }
    }
    held
}

/// The publish slug of a `working/` page in the machine bundle: `working/`
/// plus the page id with each path segment slugified, subdirectories kept so
/// two `Foo.md` in different folders do not share one.
#[must_use]
pub fn working_slug(page_id: &str) -> String {
    let segments: Vec<String> = page_id.split('/').map(slug_segment).collect();
    format!("working/{}", segments.join("/"))
}

/// One path segment of a working slug. `slugify` empties a segment with no
/// `[a-z0-9]` in it (CJK, Greek, emoji, punctuation-only folder names), which
/// would collapse `a/東京/Foo` onto `a//foo` and let two records claim one
/// output file. Such a segment keeps a stable, non-empty, filesystem-safe form
/// derived from its bytes instead.
fn slug_segment(raw: &str) -> String {
    let s = slugify(raw);
    if !s.is_empty() {
        return s;
    }
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(raw.as_bytes());
    format!("x-{}", hex::encode(&digest[..4]))
}

/// The machine scope's projection: the knowledge projection exactly as the
/// public build makes it, plus `working/`'s public pages as plain records.
#[derive(Debug)]
pub struct MachineProjection {
    /// The knowledge projection, byte for byte what a public build projects.
    /// Every ontology artefact is emitted from it.
    pub knowledge: Corpus,
    /// The plain `working/` records, already redacted and renamed.
    pub plain: Vec<ClassRecord>,
    /// Public `working/` pages dropped because a public knowledge page has the
    /// same identity.
    pub yielded: usize,
}

impl MachineProjection {
    /// The knowledge records followed by the plain ones: the corpus the page
    /// API and the search index are built from.
    #[must_use]
    pub fn merged(&self) -> Corpus {
        let mut records = self.knowledge.records.clone();
        records.extend(self.plain.iter().cloned());
        Corpus {
            records,
            by_class_slug: self.knowledge.by_class_slug.clone(),
        }
    }
}

/// Project `knowledge` as a public build does and add `working`'s public pages
/// as plain records (`--scope machine`).
///
/// * The knowledge side is not touched by `working/`: it takes the same
///   identity check, the same marker set and the same link cleaning as in a
///   public build, so every ontology artefact keeps its bytes.
/// * The identity check and the marker set cover **both** vaults, on identities
///   as authored (before the `working/` prefix). The twin rule is directional:
///   a public working page beside a private page of either vault with the same
///   identity is a [`PublicationBlocked::Collision`]; a public working page
///   whose identity a public knowledge page already holds *yields* to it; and a
///   private working page whose identity a public knowledge page holds is
///   harmless and yields silently (it is never published and adds no marker).
/// * A working record's links resolve through `links`, the resolver redaction
///   uses, to the target's published slug.
/// * What survives is renamed under `working/` and stripped of any ontology
///   identity.
///
/// # Errors
/// [`PublicationBlocked::Collision`], as
/// [`project_vault_with_links`].
pub fn project_machine(
    profile: &Profile,
    knowledge: &Vault,
    working: &Vault,
    vocab: &Vocabulary,
    extra_private: &HashSet<String>,
    links: &crate::build::redact::PrivateLinks,
) -> Result<MachineProjection, PublicationBlocked> {
    project_machine_attributed(
        profile,
        knowledge,
        working,
        vocab,
        extra_private,
        links,
        None,
    )
}

/// [`project_machine`] reading certification against `roster`; see
/// [`project_vault_with_links_attributed`].
///
/// # Errors
/// [`PublicationBlocked::Collision`], as
/// [`project_vault_with_links`].
#[allow(clippy::too_many_arguments)]
pub fn project_machine_attributed(
    profile: &Profile,
    knowledge: &Vault,
    working: &Vault,
    vocab: &Vocabulary,
    extra_private: &HashSet<String>,
    links: &crate::build::redact::PrivateLinks,
    roster: Option<&crate::build::attribution::Roster>,
) -> Result<MachineProjection, PublicationBlocked> {
    use crate::input::page::VaultKind;

    let knowledge_corpus = project_vault_with_links_attributed(
        profile,
        knowledge,
        vocab,
        extra_private,
        links,
        roster,
    )?;

    // The union's extra identities: the held pages of both vaults.
    let mut union_extra = extra_private.clone();
    union_extra.extend(excluded_identities_of(working));

    // Identity check over the authored records, before any rewriting could
    // conceal a clash. The twin rule is directional: a PRIVATE working page
    // whose identity a PUBLIC knowledge page holds is harmless (nothing of it
    // is published) and yields silently; a PUBLIC working page beside a
    // PRIVATE page of either vault would expose the private identity through
    // its own, and is refused.
    let knowledge_raw = Corpus::build_with(knowledge, vocab, roster).records;
    let public_knowledge: HashSet<String> = knowledge_raw
        .iter()
        .filter(|r| r.public)
        .flat_map(identity)
        .collect();
    let mut raw = knowledge_raw;
    raw.extend(
        Corpus::build_with(&hold_back(working), vocab, roster)
            .records
            .into_iter()
            .map(|r| strip_shared_public_identity(r, &public_knowledge)),
    );
    Split::checked(&raw, &union_extra)?;

    let cleaned_knowledge =
        Corpus::build_with(&clean_vault(knowledge, links, vocab), vocab, roster);
    let cleaned_working = clean_vault(working, links, vocab);
    let mut working_corpus = Corpus::build_with(&cleaned_working, vocab, roster);

    // A public working page whose identity a public knowledge page already
    // holds yields to it (knowledge wins, as in `VisionClaw`'s merge). Decided
    // here, on identities as authored, so the links below can honour it.
    let knowledge_identities: HashSet<String> = cleaned_knowledge
        .records
        .iter()
        .filter(|r| r.public)
        .flat_map(identity)
        .collect();
    let yields: HashSet<usize> = working_corpus
        .records
        .iter()
        .enumerate()
        .filter(|(_, r)| {
            r.public
                && identity(r)
                    .iter()
                    .any(|id| knowledge_identities.contains(id))
        })
        .map(|(i, _)| i)
        .collect();
    let yielded_ids: HashSet<String> = yields
        .iter()
        .filter_map(|i| working_corpus.records.get(*i).map(|r| r.page_id.clone()))
        .collect();

    // A working page's curated links point at the target's published slug:
    // the post-disambiguation slug for a knowledge page, the `working/` slug
    // for a working one. A target that resolves to nothing, or to a page that
    // yielded and so has no record, stays slug-verbatim, as a knowledge page's
    // does.
    for (page, record) in cleaned_working
        .pages
        .iter()
        .zip(&mut working_corpus.records)
    {
        if !record.public {
            continue;
        }
        for (link, target) in page.outbound_links().into_iter().zip(&mut record.links) {
            let slug = match links.resolve_public(VaultKind::Working, &link.target) {
                Some((VaultKind::Knowledge, i)) => {
                    cleaned_knowledge.records.get(i).map(|r| r.slug.clone())
                }
                Some((VaultKind::Working, i)) if !yields.contains(&i) => {
                    working.pages.get(i).map(|p| working_slug(&p.id))
                }
                _ => None,
            };
            if let Some(slug) = slug {
                target.iri = format!("{}{slug}", vocab.namespace);
            }
        }
    }

    let knowledge_len = cleaned_knowledge.records.len();
    let mut union = cleaned_knowledge.records;
    // A private working twin of a public knowledge page stays in the union: its
    // shared identities are public by right and are removed, but any identity
    // of its own remains private, so a reference to it is removed.
    union.extend(
        working_corpus
            .records
            .into_iter()
            .map(|r| strip_shared_public_identity(r, &knowledge_identities)),
    );
    let split = Split::checked(&union, &union_extra)?;
    let union_identities = split.identities(profile);
    let union_mask = split.mask(profile, links.allowed())?;

    // Two plain records may not share one publish slug: `Staged` compares
    // paths as strings and `promote` would write both to one file.
    {
        let mut seen: HashSet<String> = HashSet::new();
        for record in &union[knowledge_len..] {
            if !record.public || yielded_ids.contains(&record.page_id) {
                continue;
            }
            let slug = working_slug(&record.page_id);
            if !seen.insert(slug.clone()) {
                return Err(PublicationBlocked::SharedSlug(slug));
            }
        }
    }

    let mut plain = Vec::new();
    for record in &union[knowledge_len..] {
        if !record.public || yielded_ids.contains(&record.page_id) {
            continue;
        }
        let mut record = union_mask.record(union_identities.clean_record(record));
        // D2: the machine-scope page IRI is the page namespace plus the
        // working slug, so it carries no spaces and matches the record's slug.
        record.slug = working_slug(&record.page_id);
        record.page_iri = format!("{}{}", profile.iris.page_namespace, record.slug);
        record.page_id = format!("working/{}", record.page_id);
        record.has_ontology = false;
        record.iri.clear();
        record.entity_type = EntityType::Class;
        plain.push(record);
    }
    let yielded = yields.len();

    Ok(MachineProjection {
        knowledge: knowledge_corpus,
        plain,
        yielded,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::model::EntityType;

    fn record(id: &str, public: bool) -> ClassRecord {
        ClassRecord {
            page_id: id.to_owned(),
            slug: crate::input::slug::slugify(id),
            title: id.to_owned(),
            public,
            page_iri: format!("urn:visionflow:page:{}", crate::input::slug::slugify(id)),
            iri: format!("urn:ngm:class:{}", crate::input::slug::slugify(id)),
            label: id.to_owned(),
            entity_type: EntityType::Class,
            domain: String::new(),
            definition: String::new(),
            maturity: "draft".into(),
            quality: 0.0,
            legacy_term_id: String::new(),
            attestations: Default::default(),
            generated_by: None,
            certification: crate::input::okf::Certification::default(),
            v3: None,
            sub_class_of: Vec::new(),
            instance_of: Vec::new(),
            relations: IndexMap::new(),
            links: Vec::new(),
            aliases: Vec::new(),
            body: String::new(),
            has_ontology: true,
            defines_as: Vec::new(),
        }
    }

    fn corpus_of(records: Vec<ClassRecord>) -> Corpus {
        let mut by_class_slug = IndexMap::new();
        for (i, r) in records.iter().enumerate() {
            by_class_slug.entry(r.class_slug()).or_insert(i);
        }
        Corpus {
            records,
            by_class_slug,
        }
    }

    #[test]
    fn keeps_only_public_pages() {
        let c = corpus_of(vec![record("Pub", true), record("Secret", false)]);
        let p = project(&crate::profile::test_estate(), &c, &HashSet::new()).unwrap();
        assert_eq!(p.records.len(), 1);
        assert_eq!(p.records[0].page_id, "Pub");
    }

    #[test]
    fn drops_edges_that_point_at_a_private_page() {
        let mut pub_rec = record("Pub", true);
        pub_rec.sub_class_of = vec![
            Ref {
                iri: "urn:ngm:class:secret".into(),
                label: "Secret".into(),
            },
            Ref {
                iri: "urn:ngm:class:open".into(),
                label: "Open".into(),
            },
        ];
        let c = corpus_of(vec![pub_rec, record("Secret", false), record("Open", true)]);
        let p = project(&crate::profile::test_estate(), &c, &HashSet::new()).unwrap();
        let parents: Vec<&str> = p.records[0]
            .sub_class_of
            .iter()
            .map(|r| r.iri.as_str())
            .collect();
        assert_eq!(parents, vec!["urn:ngm:class:open"]);
    }

    /// ADR-2124: a definition is never weakened by projection. One private
    /// conjunct withholds the whole definition; an all-public one survives.
    #[test]
    fn a_definition_naming_a_private_page_is_withheld_whole() {
        let r = |slug: &str| Ref {
            iri: format!("urn:ngm:class:{slug}"),
            label: slug.to_owned(),
        };
        let mut leaky = record("Leaky", true);
        leaky.defines_as = vec![
            Conjunct::Named(r("open")),
            Conjunct::Some {
                relation: "has-part".into(),
                filler: r("secret"),
            },
        ];
        let mut clean = record("Clean", true);
        clean.defines_as = vec![
            Conjunct::Named(r("open")),
            Conjunct::Some {
                relation: "has-part".into(),
                filler: r("open"),
            },
        ];
        let c = corpus_of(vec![
            leaky,
            clean.clone(),
            record("Secret", false),
            record("Open", true),
        ]);
        let p = project(&crate::profile::test_estate(), &c, &HashSet::new()).unwrap();
        assert!(p.records[0].defines_as.is_empty(), "{:?}", p.records[0]);
        assert_eq!(p.records[1].defines_as, clean.defines_as);
    }

    /// What 0.16.0 masked is masked, in the fields it masked; an alias that is
    /// the public page's own stays, and so does an allowed name.
    #[test]
    fn a_private_title_label_or_identity_in_a_record_is_masked() {
        let mut pub_rec = record("Pub Secret Project notes", true);
        pub_rec.body =
            "Refer to Secret Project, secret-project; SecretProjectX, Secret Project-x are not it."
                .into();
        pub_rec.aliases = vec!["Secret Project".into(), "On Secret Project".into()];
        let mut private = record("Secret Project", false);
        private.label = "Quiet Lantern".into();
        pub_rec.definition = "A Quiet Lantern.".into();
        let c = corpus_of(vec![pub_rec.clone(), private]);
        let profile = crate::profile::test_estate();
        let r = &project(&profile, &c, &HashSet::new()).unwrap().records[0];
        assert_eq!(
            r.body,
            "Refer to [private], [private]; SecretProjectX, Secret Project-x are not it."
        );
        assert_eq!(r.title, "Pub [private] notes");
        assert_eq!(r.definition, "A [private].");
        assert_eq!(r.aliases, ["Secret Project", "On [private]"]);
        let allowed = HashSet::from(["Secret Project".to_owned()]);
        let r = &project_allowing(&profile, &c, &HashSet::new(), &allowed)
            .unwrap()
            .records[0];
        assert_eq!(r.title, pub_rec.title);
        assert_eq!(r.definition, "A [private].");
    }

    #[test]
    fn a_name_that_is_also_public_is_not_redacted() {
        let mut pub_rec = record("Pub", true);
        pub_rec.body = "Shared appears here.".into();
        let c = corpus_of(vec![pub_rec, record("Shared", true), {
            let mut r = record("Other", false);
            r.title = "Shared".into();
            r.label = "Shared".into();
            r
        }]);
        let p = project(&crate::profile::test_estate(), &c, &HashSet::new()).unwrap();
        assert_eq!(p.records[0].body, "Shared appears here.");
    }

    #[test]
    fn a_reference_to_the_web_form_of_a_private_urn_is_dropped() {
        let mut pub_rec = record("Pub", true);
        pub_rec.links = vec![
            Ref {
                iri: "https://narrativegoldmine.com/class/secret".into(),
                label: "Secret".into(),
            },
            Ref {
                iri: "https://narrativegoldmine.com/class/secret#part".into(),
                label: "Secret part".into(),
            },
            Ref {
                iri: "https://narrativegoldmine.com/class/secret-sauce".into(),
                label: "Sauce".into(),
            },
        ];
        let c = corpus_of(vec![pub_rec, record("Secret", false)]);
        let p = project(&crate::profile::test_estate(), &c, &HashSet::new()).unwrap();
        let kept: Vec<&str> = p.records[0].links.iter().map(|r| r.iri.as_str()).collect();
        assert_eq!(kept, ["https://narrativegoldmine.com/class/secret-sauce"]);
    }

    #[test]
    fn an_identity_collision_blocks_the_build() {
        let mut a = record("A", true);
        let mut b = record("B", false);
        a.iri = "urn:ngm:class:same".into();
        b.iri = "urn:ngm:class:same".into();
        let err = project(
            &crate::profile::test_estate(),
            &corpus_of(vec![a, b]),
            &HashSet::new(),
        )
        .unwrap_err();
        assert!(matches!(err, PublicationBlocked::Collision(_)));
    }

    #[test]
    fn excluded_identities_are_treated_as_private() {
        let mut pub_rec = record("Pub", true);
        pub_rec.links = vec![Ref {
            iri: "urn:ngm:class:held".into(),
            label: "Held".into(),
        }];
        let extra: HashSet<String> = ["urn:ngm:class:held".to_owned()].into_iter().collect();
        let p = project(
            &crate::profile::test_estate(),
            &corpus_of(vec![pub_rec]),
            &extra,
        )
        .unwrap();
        assert_eq!(p.records[0].links, []);
    }

    #[test]
    fn a_working_slug_keeps_its_folders_and_slugifies_each_segment() {
        assert_eq!(
            working_slug("Fixture Public Note"),
            "working/fixture-public-note"
        );
        assert_eq!(working_slug("a/Foo Bar"), "working/a/foo-bar");
    }

    #[test]
    fn machine_projection_masks_private_names_and_drops_links_to_private_pages() {
        use crate::input::page::{Page, Vault, VaultKind};
        let vault = |kind: VaultKind, pages: &[(&str, &str)]| Vault {
            root: std::path::PathBuf::new(),
            kind,
            journals: Vec::new(),
            skipped: Vec::new(),
            pages: pages
                .iter()
                .map(|(id, text)| {
                    Page::parse(format!("/v/{id}.md"), format!("{id}.md"), *id, text).unwrap()
                })
                .collect(),
        };
        let knowledge = vault(VaultKind::Knowledge, &[]);
        let working = vault(
            VaultKind::Working,
            &[
                (
                    "Open",
                    "---\ntype: Note\npublic: true\n---\nRefer to Secret Project for detail; see [[Secret Project]].\n",
                ),
                ("Secret Project", "---\ntype: Note\n---\nHidden.\n"),
            ],
        );
        let vocab =
            Vocabulary::from_yaml_str("version: 1\nnamespace: \"urn:ngm:class:\"\n").unwrap();
        let links = crate::build::redact::PrivateLinks::new(&[&knowledge, &working]);
        let projected = project_machine(
            &crate::profile::test_estate(),
            &knowledge,
            &working,
            &vocab,
            &HashSet::new(),
            &links,
        )
        .unwrap();
        assert_eq!(projected.plain.len(), 1);
        let record = &projected.plain[0];
        assert_eq!(
            record.body.trim(),
            "Refer to [private] for detail; see (private link)."
        );
        assert_eq!(record.page_id, "working/Open");
        assert_eq!(record.slug, "working/open");
        assert!(!record.has_ontology && record.iri.is_empty());
        assert_eq!(projected.merged().by_class_slug.len(), 0);
    }

    #[test]
    fn census_counts_and_balances() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::create_dir_all(root.join("_misc")).unwrap();
        std::fs::create_dir_all(root.join("templates")).unwrap();
        std::fs::write(root.join("A.md"), "---\npublic: true\n---\n").unwrap();
        std::fs::write(root.join("B.md"), "---\npublic: false\n---\n").unwrap();
        std::fs::write(root.join("C.md"), "no frontmatter\n").unwrap();
        std::fs::write(root.join("_misc/D.md"), "---\npublic: true\n---\n").unwrap();
        // Obsidian furniture: counted as `excluded_directory`, never parsed, so
        // even a non-boolean `public` in a template cannot refuse the build.
        std::fs::write(root.join("templates/T.md"), "---\npublic: \"true\"\n---\n").unwrap();
        let census = inspect_inputs(root).unwrap();
        assert_eq!(census.public_pages, 1);
        assert_eq!(census.non_public_pages, 1);
        assert_eq!(census.excluded, 3);
        assert_eq!(census.counts["excluded_directory"], 2);
        assert_eq!(census.counts["input_files"], 5);
        assert!(census.balanced);
    }

    #[test]
    fn a_string_public_flag_refuses_the_build() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        std::fs::write(root.join("A.md"), "---\npublic: \"true\"\n---\n").unwrap();
        assert!(matches!(
            inspect_inputs(root),
            Err(PublicationBlocked::Census(_))
        ));
    }
}
