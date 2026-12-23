//! Structural redaction: the one rule every public export surface follows
//! (EXP-04, ADR-OM-014 note of 21 December 2026).
//!
//! # The rule
//!
//! A published artefact never contains a **reference** to a page that is not
//! public. Free text is never rewritten: no string replacement of a name, slug
//! or alias in prose, titles, labels, tags, definitions or any free-text
//! field, in any artefact. A public page's own title, aliases, label, slug and
//! file name are published exactly as written.
//!
//! # The renderer is the specification
//!
//! What counts as a reference to a private page is whatever a public reader's
//! software turns into a link, embed, index entry or identifier: the corpus's
//! vendored Quartz with its own configuration, the site-root explorer, and
//! Obsidian for collaborators (ADR-OM-014 note of 21 December). This
//! module MODELS those readers, and a model can be wrong; the check that
//! decides is the corpus's post-render scan, which runs the real readers on
//! the real output and stops publication on a hit. `ontomark private-set`
//! gives it the private names, slugs and IRIs.
//!
//! A *reference* is one of the constructs below. Each is resolved by the
//! build's own name rules (`NameIndex`: page id, title, slug and aliases,
//! case-insensitively, first page wins), in the page's own vault first and
//! then the other vault, the way a link in `working/` reaches a `knowledge/`
//! page; then by the site's slugifier (Quartz's `sluggify` and
//! `slugifyFilePath`: any whitespace a `-`, `?` and `#` dropped, `.md` and
//! `.html` stripped in any case, compared without case); then among the
//! corpus's retired non-public pages (`ontology/retired-pages.yaml`,
//! [`super::retired`]); or, for an IRI, by the identity IRIs of the pages
//! that are not public, and any working page IRI (`urn:visionflow:page:…`)
//! that is not a public page's. A target is also read without its Unicode
//! format characters (zero-width and bidirectional marks, U+FEFF, soft
//! hyphens), and an absolute `http(s)` or protocol-relative URL on one of the
//! site's own origins (`publication.site_origins` in the profile; with or
//! without `www.`, a port or a trailing dot) is read as the page path it
//! holds. A reference that resolves to nothing names no
//! private page and is left alone, as is one that resolves to a public page.
//!
//! The body is never read line by line. It is parsed to a tree by a
//! CommonMark parser (`pulldown-cmark`, with GFM tables, footnotes, task
//! lists, strikethrough, math and Obsidian wikilinks) with the source range of
//! every node, raw HTML is read by the WHATWG tokenizer (`html5ever`), and a
//! reference is removed by rewriting the source over its range, so every
//! byte outside a removed reference is as written. The body is read as
//! Obsidian reads it and as the public site reads it (Quartz's
//! Obsidian-flavoured text transform, all four steps, then CommonMark with
//! GFM and math, then Quartz's own wikilink expression over the parsed text),
//! each with and without math and once more with `$$` blocks read as
//! `remark-math` reads them; and a wikilink or private IRI is also searched
//! for in the raw text, code included, because readers disagree about where
//! code ends (`redact::tree`). The output is read again the same ways until
//! nothing more is found; a page that still holds a reference by these
//! readings, or that leaves an HTML tag open where a renderer reading on
//! could complete it into one, is refused ([`Refused`]), never passed
//! through. "Holds no reference by these readings" is the redactor's own
//! claim about its models; an earlier version of them missed three constructs
//! that real Quartz linked, which is why the post-render scan
//! decides.
//!
//! | Construct | What is emitted when it names a page that is not public |
//! |---|---|
//! | `[[Target]]`, `[[Target#Heading]]`, `[[Target#^block]]`, `[[path/Target]]` | [`MARKER`]: the link's visible text is the target's name, so it is the reference |
//! | `[[Target\|Shown]]` | `Shown`, unless it carries the target's title, id, slug, IRI or an alias in any spelling (case, spacing and punctuation ignored); then [`MARKER`] |
//! | `![[Target]]` (embed or transclusion) | nothing: removed entirely |
//! | `[text](dest)`, `[text][ref]`, `[text]`, a link split across lines, in a table, a footnote or a callout (dest a page path, a private page IRI, or an `obsidian:` URL opening a private page) | `text`, under the same rule as `Shown`; an empty text gives [`MARKER`] |
//! | `![alt](dest)` (image or embed) | nothing: removed entirely |
//! | `<iri>` (autolink) | [`MARKER`] |
//! | `[label]: dest` (link reference definition, wherever CommonMark allows one: in a quotation or list, with the destination on the next line, a duplicate label) | the definition is removed |
//! | an HTML start tag whose URL-bearing attribute (`href`, `src`, `xlink:href`, `srcset`, `data`, `poster`, `action`, `formaction`, `cite`, …, a `style` `url()`, a refresh `content`, an `srcdoc` document) names a private page, or any attribute holding a private IRI or wikilink | that value becomes `"#"` and the rest of the tag stays as written; only a tag whose source does not line up with the tokenizer's reading (a repeated attribute, a tag split over quotation markers) is written out again whole |
//! | a wikilink written where the parser sees no link (inside a link's destination, a definition) | as `[[Target]]` |
//! | a wikilink or embed to a private page written inside code (a code span, an indented or fenced block, a math span) | as in prose: [`MARKER`], the alias, or nothing |
//! | a private page's identity IRI, a retired page's, a working page IRI (`urn:visionflow:page:…`) that is not a public page's, or an IRI minted under one (`#…`, `/…`, `?…`), anywhere, code included: in prose, inside emphasis, after `id=`, inside another URL, percent-encoded, or in another letter case in its scheme and authority (URN namespace identifier) | [`MARKER`] in place of the IRI and nothing else: from its first character to the last one an IRI may hold there (RFC 3987), less trailing sentence punctuation (`redact::iri`) |
//! | an absolute URL on one of the site's own origins whose path is a private page's, anywhere, code included | [`MARKER`] in place of the URL, bounded the same way |
//! | a frontmatter field whose vocabulary type is a page reference or a list of them (every vocabulary relation, `links`, and under vocabulary 3 `superseded-by`) | the entry is removed; a key left with no entry is removed |
//! | `defines-as` naming a private page anywhere | the whole definition is removed (ADR-2124: never weakened) |
//! | vocabulary 3 `sources` entry whose `resource` names a private page, or a page this build cannot see | the whole entry (its `id`, `rel`, `at` and `locator` too), and its id in every `statements[].sources` |
//! | vocabulary 3 `supersedes` entry whose `resource` names a private page | the whole entry |
//! | vocabulary 3 `statements` entry whose `value` or `replaced-by` names a private page | the whole entry |
//! | any other frontmatter string that is exactly one private link or IRI | the entry (or key) is removed |
//! | any other frontmatter string | read as Markdown like the body; one the redactor refuses is removed |
//!
//! Everything else is published as written. Code, as the parser reads it
//! (code spans, indented blocks and closed fenced blocks), is authored text,
//! not a link, and is left byte for byte as written, except that a wikilink
//! to a private page and a private IRI are removed wherever they are written,
//! code included (a reader that ends the code elsewhere would link it; on the
//! real corpus this changes no published byte). Math is not code. A line that
//! starts with backticks but is not a fence is prose. A fenced block left
//! open to the end of its container is read as prose (fail closed: a renderer
//! may read its extent otherwise). A public page's `title`, `label`,
//! `aliases` and `slug` are its own identity and are never rewritten.
//!
//! What this does not cover: a private page's name written as plain words
//! (free text, published as written; `validate` warns); a Markdown link or
//! HTML written inside closed code (text to every reader); and a page that
//! was deleted or renamed and is not in the corpus's tombstone list.
//!
//! # One record
//!
//! [`PrivateLinks::clean_page`] is the only function that applies the rule. The
//! staged `publish/` page is rendered from the page it returns, and the corpus
//! every other artefact is built from (Turtle, JSON-LD, page APIs, search and
//! scaffold indexes, OKF, graph tiers, the Markdown mirror) is built from the
//! same cleaned pages, so no two artefacts differ in what they show of one
//! sentence.
//!
//! An author is told when a public page's free text names a private page in
//! plain words: `ontomark validate` reports `PRIVATE_NAME_IN_PUBLIC_TEXT`
//! (`check::private_names`). The build does not hide it: masking a name
//! reveals it by the mask, rewrites public content, and is never complete.

use std::collections::{BTreeMap, HashMap, HashSet};

use serde::Serialize;
use serde_norway::Value as Yaml;

use crate::input::frontmatter::{Frontmatter, Wikilink};
use crate::input::page::{Page, Vault, VaultKind};
use crate::ir::model::NameIndex;

#[cfg(test)]
pub(crate) mod conservation;
mod html;
mod iri;
mod tree;

pub use tree::Refused;

/// `source` as Quartz's Obsidian-flavoured `textTransform` leaves it before
/// the site parses it (comments outside fenced code deleted, a callout's
/// title on a line of its own, the pipes of wikilinks inside tables
/// escaped): the text the public site actually reads.
#[must_use]
pub fn quartz_text(source: &str) -> String {
    tree::quartz_view(source).text
}

/// What replaces a reference to a private page that has no safe visible text.
pub const MARKER: &str = "(private link)";

/// Frontmatter keys that are a public page's own identity and are never
/// rewritten.
const IDENTITY_KEYS: &[&str] = &[
    "title",
    "label",
    "aliases",
    "slug",
    "resource",
    "page_resource",
];

/// Counts of what one redaction pass changed.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct Tally {
    /// Frontmatter list entries and scalar values removed.
    pub frontmatter_entries_removed: usize,
    /// Frontmatter keys removed because nothing was left under them.
    pub frontmatter_keys_removed: usize,
    /// References embedded in longer frontmatter text that were rewritten.
    pub frontmatter_inline_rewrites: usize,
    /// Body references rewritten to their visible text or to [`MARKER`].
    pub body_links_rewritten: usize,
    /// Of those, the ones that kept the author's own visible text.
    pub body_labels_kept: usize,
    /// Body embeds (`![[…]]`, `![…](…)`) removed.
    pub embeds_removed: usize,
}

impl Tally {
    /// `true` when the pass changed anything.
    #[must_use]
    pub fn changed(&self) -> bool {
        *self != Self::default()
    }

    /// Add `other` into `self`.
    pub fn add(&mut self, other: &Tally) {
        self.frontmatter_entries_removed += other.frontmatter_entries_removed;
        self.frontmatter_keys_removed += other.frontmatter_keys_removed;
        self.frontmatter_inline_rewrites += other.frontmatter_inline_rewrites;
        self.body_links_rewritten += other.body_links_rewritten;
        self.body_labels_kept += other.body_labels_kept;
        self.embeds_removed += other.embeds_removed;
    }
}

/// Totals for one surface (a vault's `publish/` pages).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct SurfaceRedaction {
    /// Public pages whose output differs from the source.
    pub pages_changed: usize,
    /// What changed across them.
    #[serde(flatten)]
    pub tally: Tally,
}

impl SurfaceRedaction {
    /// Fold one page's tally in.
    pub fn record(&mut self, page: &Tally) {
        if page.changed() {
            self.pages_changed += 1;
        }
        self.tally.add(page);
    }
}

/// What redaction did in one build.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RedactionReport {
    /// The `publish/` staging, by vault name.
    pub publish: BTreeMap<String, SurfaceRedaction>,
    /// The `api/markdown` mirror. It is written from the same cleaned records
    /// as every other artefact, so it carries exactly the staged pages'
    /// changes; kept for the report's shape.
    pub mirror: SurfaceRedaction,
}

/// A page as the resolver sees it.
#[derive(Debug, Clone)]
struct Entry {
    private: bool,
    id: String,
    title: String,
    slug: String,
    aliases: Vec<String>,
    /// The page's identity IRI: `page_resource` on a working page when it has
    /// one, else `resource`, else the namespace and slug.
    iri: String,
    /// The page's `type`.
    type_name: Option<String>,
    /// Names no link resolves by: the `label`, and the values of a singular
    /// `alias`.
    unlinked: Vec<String>,
    /// What an allow list calls the page: its own IRI, or, when it states
    /// none, its vault's role and its path without the suffix.
    page: String,
    /// The file is not part of the corpus ([`Vault::unloaded_pages`]).
    unloaded: bool,
}

impl Entry {
    fn of(p: &Page, kind: VaultKind, private: bool, namespace: &str) -> Self {
        let stated = |key: &str| {
            p.frontmatter
                .text(key)
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
        };
        let own = if kind == VaultKind::Working {
            stated("page_resource").or_else(|| stated("resource"))
        } else {
            stated("resource").or_else(|| stated("page_resource"))
        };
        let mut unlinked = p.frontmatter.strings("alias");
        unlinked.extend(p.frontmatter.text("label"));
        Self {
            private,
            id: p.id.clone(),
            title: p.title(),
            slug: p.slug(),
            aliases: p.frontmatter.strings("aliases"),
            iri: if kind == VaultKind::Working {
                p.frontmatter
                    .text("page_resource")
                    .unwrap_or_else(|| p.resource(namespace))
            } else {
                p.resource(namespace)
            },
            type_name: p.frontmatter.text("type"),
            unlinked,
            page: own.unwrap_or_else(|| {
                let path = p.rel_path.with_extension("");
                format!(
                    "{}/{}",
                    kind.role_name(),
                    path.to_string_lossy().replace('\\', "/")
                )
            }),
            unloaded: false,
        }
    }
}

#[derive(Debug)]
struct VaultIndex {
    kind: VaultKind,
    names: NameIndex,
    /// Every name of every entry (id, file stem, title, slug, aliases) by its
    /// Quartz slug key ([`quartz_slug_key`]), first entry wins: the spellings
    /// the site's slugifier sends to the same page.
    slugs: HashMap<String, usize>,
    entries: Vec<Entry>,
    /// `resource` and `page_resource` values to positions in `entries`.
    by_iri: HashMap<String, usize>,
}

/// What a `sources` reference names, judged by the same rule that redacts
/// links (ADR-VG-010 §7: a source that points at a non-public page is not
/// emitted in a public build).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceTarget {
    /// A public page: its identity IRI and `type`.
    Public {
        /// The page's identity IRI.
        iri: String,
        /// The page's `type`, when it has one.
        type_name: Option<String>,
    },
    /// A page that is not public. Nothing about it may be published.
    Private,
    /// Not a page of any loaded vault.
    Unresolved,
}

/// The outcome of resolving a link target.
#[derive(Debug, Clone, Copy)]
enum Resolution<'a> {
    /// A public page: its vault and its position in [`Vault::pages`].
    Public(VaultKind, usize),
    Private(&'a Entry),
    Unresolved,
}

/// Resolves references to public/private pages, and removes the private ones.
#[derive(Debug)]
pub struct PrivateLinks {
    vaults: Vec<VaultIndex>,
    /// The identity IRIs of pages that are not public (and that no public page
    /// also holds): `resource`, `page_resource`, the namespace-and-slug class
    /// IRI, and, after [`PrivateLinks::with_profile`], the page IRI a machine
    /// bundle would mint and every published web form. An IRI is a reference
    /// whatever field or sentence it is written in.
    private_iris: HashSet<String>,
    /// The same for public pages, so an IRI minted under a public page is never
    /// mistaken for one minted under a private page that shares its prefix.
    public_iris: HashSet<String>,
    /// Every private IRI, found anywhere in a string (`iri::IriMatcher`).
    iris: iri::IriMatcher,
    /// Vocabulary 3: the structured reference fields (`sources`, `supersedes`,
    /// `statements`) are read entry by entry.
    v3: bool,
    /// Frontmatter keys whose vocabulary type is a page reference or a list of
    /// page references ([`reference_keys`]).
    reference_keys: HashSet<String>,
    /// Non-public pages that are not loaded: the retired ones
    /// ([`PrivateLinks::with_retired`]) and the files the walk did not load
    /// ([`Vault::unloaded_pages`]).
    retired: Vec<(Option<VaultKind>, Entry)>,
    /// Retired names, lower-cased, to positions in `retired`.
    retired_names: HashMap<String, usize>,
    /// Retired names by Quartz slug key.
    retired_slugs: HashMap<String, usize>,
    /// The IRIs of retired pages ([`PrivateLinks::with_retired`]).
    retired_iris: Vec<String>,
    /// The profile given to [`PrivateLinks::with_profile`], so IRIs added
    /// later are projected to their web forms too.
    profile: Option<crate::profile::Profile>,
    /// The vocabulary's controlled words
    /// ([`Vocabulary::controlled_terms`](crate::input::vocabulary::Vocabulary::controlled_terms)).
    controlled: HashSet<String>,
    /// The hosts of the public site's own origins, normalised by
    /// [`site_host`] ([`PrivateLinks::with_site_origins`]).
    site_hosts: Vec<String>,
    /// Private names the corpus allows ([`PrivateLinks::with_allowed`]).
    allowed: HashSet<String>,
}

/// The frontmatter keys whose vocabulary type is a page reference or a list of
/// page references, read from the vocabulary definition:
///
/// * every key under `relations:` (each is an object property whose values
///   are pages), `defines-as` included (it is also withheld whole);
/// * `links`, the curated outbound links (a reserved key of every vocabulary);
/// * under vocabulary 3, `superseded-by` (ADR-VG-010 §3). The other vocabulary
///   3 reference fields are structured and are read entry by entry:
///   `sources[].resource`, `supersedes[].resource`, `statements[].value` and
///   `statements[].replaced-by`.
///
/// Without a vocabulary the built-in relation keys stand in for `relations:`.
#[must_use]
pub fn reference_keys(vocab: Option<&crate::input::vocabulary::Vocabulary>) -> HashSet<String> {
    let mut keys: HashSet<String> = HashSet::new();
    match vocab {
        Some(v) => keys.extend(v.relations.keys().cloned()),
        None => {
            keys.extend(
                crate::ir::model::RELATION_KEYS
                    .iter()
                    .map(|(k, _)| (*k).to_owned()),
            );
            keys.extend(
                [
                    crate::ir::model::IS_A_KEY,
                    crate::ir::model::INSTANCE_OF_KEY,
                    crate::input::definition::DEFINES_AS_KEY,
                ]
                .map(str::to_owned),
            );
        }
    }
    keys.insert("links".to_owned());
    if vocab.is_some_and(crate::input::vocabulary::Vocabulary::is_v3) {
        keys.insert("superseded-by".to_owned());
    }
    keys
}

impl PrivateLinks {
    /// Index every page (and journal) of the given vaults.
    #[must_use]
    pub fn new(vaults: &[&Vault]) -> Self {
        Self::new_with(vaults, None)
    }

    /// [`PrivateLinks::new`] deciding publicity by `vocab`: under vocabulary 3
    /// a working page is public by `visibility: public`, not `public: true`.
    #[must_use]
    pub fn new_with(
        vaults: &[&Vault],
        vocab: Option<&crate::input::vocabulary::Vocabulary>,
    ) -> Self {
        let namespace = vocab.map_or("", |v| v.namespace.as_str());
        // A file the walk found and did not load is no page of the corpus, and
        // its names are private all the same.
        let unloaded: Vec<(VaultKind, Page)> = vaults
            .iter()
            .flat_map(|v| v.unloaded_pages().into_iter().map(|p| (v.kind, p)))
            .collect();
        let vaults: Vec<VaultIndex> = vaults
            .iter()
            .map(|vault| {
                let regular = vault.pages.iter().map(|p| {
                    (
                        p,
                        !crate::check::v3::state::is_published_in(p, vault.kind, vocab),
                    )
                });
                // Journals are never published: a link to one is a link to a
                // non-public page. Regular pages come first so they win a clash.
                let journals = vault.journals.iter().map(|p| (p, true));
                let all: Vec<(&Page, bool)> = regular.chain(journals).collect();
                let entries: Vec<Entry> = all
                    .iter()
                    .map(|(p, private)| Entry::of(p, vault.kind, *private, namespace))
                    .collect();
                let mut by_iri = HashMap::new();
                for (i, (p, _)) in all.iter().enumerate() {
                    for key in ["resource", "page_resource"] {
                        if let Some(value) = p.frontmatter.text(key) {
                            by_iri.entry(value).or_insert(i);
                        }
                    }
                }
                let mut slugs = HashMap::new();
                for (i, e) in entries.iter().enumerate() {
                    for name in entry_names(e) {
                        slugs.entry(quartz_slug_key(&name)).or_insert(i);
                    }
                }
                VaultIndex {
                    kind: vault.kind,
                    names: NameIndex::build_iter(all.iter().map(|(p, _)| *p)),
                    slugs,
                    entries,
                    by_iri,
                }
            })
            .collect();
        let mut links = Self {
            vaults,
            private_iris: HashSet::new(),
            public_iris: HashSet::new(),
            iris: iri::IriMatcher::default(),
            v3: vocab.is_some_and(crate::input::vocabulary::Vocabulary::is_v3),
            reference_keys: reference_keys(vocab),
            retired: Vec::new(),
            retired_names: HashMap::new(),
            retired_slugs: HashMap::new(),
            retired_iris: Vec::new(),
            profile: None,
            controlled: vocab.map_or_else(
                HashSet::new,
                crate::input::vocabulary::Vocabulary::controlled_terms,
            ),
            site_hosts: Vec::new(),
            allowed: HashSet::new(),
        };
        for (kind, page) in &unloaded {
            let entry = Entry {
                unloaded: true,
                ..Entry::of(page, *kind, true, namespace)
            };
            let iris = ["resource", "page_resource"]
                .iter()
                .filter_map(|key| page.frontmatter.text(key))
                // A template's placeholder is not an IRI.
                .filter(|iri| !iri.contains(['<', '{', ' ']))
                .collect();
            links.add_absent(Some(*kind), entry, iris);
        }
        links.index_iris(None);
        links
    }

    /// Add the IRIs `profile` derives from each page to the identity sets: the
    /// page IRI a machine bundle mints for a working page, and the published
    /// web form of every identity IRI. Call this whenever the build has a
    /// profile, so a private page's IRI cannot reappear in its web spelling.
    #[must_use]
    pub fn with_profile(mut self, profile: &crate::profile::Profile) -> Self {
        self.index_iris(Some(profile));
        self.profile = Some(profile.clone());
        self.with_site_origins(&profile.publication.site_origins)
    }

    /// Read an absolute URL on any of `origins` (`https://example.org` or a
    /// bare host; the profile's `publication.site_origins`) as a link within
    /// the public site: its path is resolved as a relative link's is. The
    /// host is compared as a browser reaches it: without letter case, user
    /// information, port, a trailing `.`, a leading `www.` or format
    /// characters, and with backslashes read as slashes.
    #[must_use]
    pub fn with_site_origins(mut self, origins: &[String]) -> Self {
        for origin in origins {
            let host = site_host(origin);
            if !host.is_empty() && !self.site_hosts.contains(&host) {
                self.site_hosts.push(host);
            }
        }
        self
    }

    /// Treat every page of the corpus's tombstone list as a page that is not
    /// public: its names and IRIs resolve to a private page.
    /// A name a current page carries stays that page's, and an IRI a public
    /// page holds stays public.
    #[must_use]
    pub fn with_retired(mut self, list: &super::retired::Retired) -> Self {
        for page in &list.retired {
            let entry = Entry {
                private: true,
                id: page.name.trim().to_owned(),
                title: page
                    .title
                    .clone()
                    .unwrap_or_else(|| page.name.trim().to_owned()),
                slug: crate::input::slug::slugify(page.name.trim()),
                aliases: page.aliases.clone(),
                iri: page.iris.first().cloned().unwrap_or_default(),
                type_name: None,
                unlinked: Vec::new(),
                page: page.iris.first().map_or_else(
                    || format!("retired/{}", page.name.trim()),
                    |iri| iri.trim().to_owned(),
                ),
                unloaded: false,
            };
            self.add_absent(page.vault_kind(), entry, page.iris.clone());
        }
        let profile = self.profile.take();
        self.index_iris(profile.as_ref());
        self.profile = profile;
        self
    }

    /// Add a private page that is not one of the loaded ones. A name a loaded
    /// page carries stays that page's.
    fn add_absent(&mut self, kind: Option<VaultKind>, entry: Entry, iris: Vec<String>) {
        let stem = entry.id.rsplit('/').next().unwrap_or_default().to_owned();
        let names: Vec<String> = [entry.id.clone(), entry.title.clone(), stem]
            .into_iter()
            .chain(entry.aliases.iter().cloned())
            .filter(|n| !n.trim().is_empty())
            .collect();
        let current = names.iter().any(|n| {
            self.vaults
                .iter()
                .any(|v| v.names.get(n).is_some() || v.slugs.contains_key(&quartz_slug_key(n)))
        });
        let at = self.retired.len();
        if !current {
            for name in &names {
                self.retired_names
                    .entry(name.trim().to_lowercase())
                    .or_insert(at);
                self.retired_slugs
                    .entry(quartz_slug_key(name))
                    .or_insert(at);
            }
        }
        self.retired_iris
            .extend(iris.iter().map(|i| i.trim().to_owned()));
        self.retired.push((kind, entry));
    }

    /// Fill `private_iris` and `public_iris`. An IRI any public page holds is
    /// public by right and never private.
    fn index_iris(&mut self, profile: Option<&crate::profile::Profile>) {
        let mut private = std::mem::take(&mut self.private_iris);
        let mut public = std::mem::take(&mut self.public_iris);
        for v in &self.vaults {
            let mut by_entry: Vec<Vec<String>> = vec![Vec::new(); v.entries.len()];
            for (iri, &i) in &v.by_iri {
                by_entry[i].push(iri.clone());
            }
            for (i, e) in v.entries.iter().enumerate() {
                let mut iris = std::mem::take(&mut by_entry[i]);
                iris.push(e.iri.clone());
                if let Some(profile) = profile {
                    if v.kind == VaultKind::Working {
                        iris.push(format!(
                            "{}{}",
                            profile.iris.page_namespace,
                            crate::ir::projection::working_slug(&e.id)
                        ));
                    }
                    let web: Vec<String> = iris
                        .iter()
                        .filter_map(|i| profile.iris.project(i))
                        .collect();
                    iris.extend(web);
                }
                // Only a string with a scheme is an IRI: a vault without a
                // namespace mints bare slugs, and a slug is never matched in
                // text.
                let set = if e.private { &mut private } else { &mut public };
                set.extend(iris.into_iter().filter(|i| has_scheme(i.trim())));
            }
        }
        for iri in &self.retired_iris {
            let mut forms = vec![iri.clone()];
            if let Some(profile) = profile {
                forms.extend(profile.iris.project(iri));
            }
            private.extend(forms.into_iter().filter(|i| has_scheme(i.trim())));
        }
        private.retain(|iri| !public.contains(iri));
        self.iris = iri::IriMatcher::new(&private, &public);
        self.private_iris = private;
        self.public_iris = public;
    }

    /// `true` when `iri` is the identity IRI of a page that is not public, in
    /// any of its spellings, or an IRI minted under one (followed by `#`, `/`
    /// or `?`) that is not itself a public page's.
    #[must_use]
    pub fn private_iri(&self, iri: &str) -> bool {
        let iri = iri.trim();
        if iri.is_empty() || self.public_iris.contains(iri) {
            return false;
        }
        if self.private_iris.contains(iri) {
            return true;
        }
        if is_page_urn(iri) {
            let base = iri.split(['#', '?']).next().unwrap_or(iri);
            return !self.public_iris.contains(base);
        }
        iri.char_indices()
            .filter(|(_, c)| matches!(c, '#' | '/' | '?'))
            .any(|(i, _)| {
                let base = &iri[..i];
                self.private_iris.contains(base) && !self.public_iris.contains(base)
            })
    }

    /// The private names the corpus's owner allows in public text: the mask of
    /// machine outputs leaves them as written.
    #[must_use]
    pub fn with_allowed(mut self, allowed: HashSet<String>) -> Self {
        self.allowed = allowed;
        self
    }

    /// The names given to [`Self::with_allowed`].
    pub(crate) fn allowed(&self) -> &HashSet<String> {
        &self.allowed
    }

    /// Every name of every page that is not public, and what public pages
    /// carry, for `check::private_names`: titles, aliases, labels, file names
    /// and slugs, loaded or not, retired pages included. A date that names a
    /// journal is not a name.
    #[must_use]
    pub fn private_names(&self) -> crate::check::private_names::PrivateNames {
        let mut names = crate::check::private_names::Collector::new(&self.controlled);
        let loaded = self.vaults.iter().flat_map(|v| &v.entries);
        for e in loaded.chain(self.retired.iter().map(|(_, e)| e)) {
            let stem = e.id.rsplit('/').next().unwrap_or(&e.id);
            let all = [e.title.as_str(), stem]
                .into_iter()
                .chain(e.aliases.iter().map(String::as_str))
                .chain(e.unlinked.iter().map(String::as_str));
            if e.private {
                names.private(&e.page, all, &e.slug, e.unloaded);
            } else {
                names.public(all, &e.slug);
            }
        }
        names.finish()
    }

    /// The private page IRIs in `text`, as written.
    pub(crate) fn private_iris_in<'t>(&self, text: &'t str) -> Vec<&'t str> {
        self.iris.find(text).into_iter().map(|r| &text[r]).collect()
    }

    fn lookup(&self, home: VaultKind, name: &str) -> Resolution<'_> {
        let own = self.vaults.iter().filter(|v| v.kind == home);
        let others = self.vaults.iter().filter(|v| v.kind != home);
        for v in own.chain(others) {
            if let Some(i) = v.names.get(name) {
                return Self::verdict(v, i);
            }
        }
        match self.retired_names.get(&name.trim().to_lowercase()) {
            Some(&i) => Resolution::Private(&self.retired[i].1),
            None => Resolution::Unresolved,
        }
    }

    /// [`PrivateLinks::lookup`] by Quartz slug key: the page the site's
    /// slugifier sends `name` to (any whitespace a `-`, `?` and `#` dropped,
    /// compared without case).
    fn lookup_slug(&self, home: VaultKind, name: &str) -> Resolution<'_> {
        let key = quartz_slug_key(name);
        if key.is_empty() {
            return Resolution::Unresolved;
        }
        let own = self.vaults.iter().filter(|v| v.kind == home);
        let others = self.vaults.iter().filter(|v| v.kind != home);
        for v in own.chain(others) {
            if let Some(&i) = v.slugs.get(&key) {
                return Self::verdict(v, i);
            }
        }
        match self.retired_slugs.get(&key) {
            Some(&i) => Resolution::Private(&self.retired[i].1),
            None => Resolution::Unresolved,
        }
    }

    fn verdict(v: &VaultIndex, i: usize) -> Resolution<'_> {
        let e = &v.entries[i];
        if e.private {
            Resolution::Private(e)
        } else {
            Resolution::Public(v.kind, i)
        }
    }

    /// Resolve a wikilink target as written: whole, then without a `#heading`
    /// or `#^block` fragment, then without a `.md` or `.html` suffix in any
    /// case; then each of those by the site's slugifier (Quartz's `sluggify`
    /// and `slugifyFilePath`: `[[P\tQ]]`, `[[PQ?]]` and `[[PQ.HTML]]` all
    /// render as a link to the page `PQ`).
    fn resolve(&self, home: VaultKind, target: &str) -> Resolution<'_> {
        let as_written = self.resolve_as_written(home, target);
        if matches!(as_written, Resolution::Private(_)) || !target.chars().any(is_format_char) {
            return as_written;
        }
        // Format characters are invisible and a reader that normalises names
        // drops them: the target without them is read too, and a private
        // page either reading reaches is the answer (fail closed).
        let stripped = strip_format_chars(target);
        match self.resolve_as_written(home, &stripped) {
            found @ Resolution::Private(_) => found,
            found if matches!(as_written, Resolution::Unresolved) => found,
            _ => as_written,
        }
    }

    /// [`PrivateLinks::resolve`] of the target exactly as written.
    fn resolve_as_written(&self, home: VaultKind, target: &str) -> Resolution<'_> {
        let target = target.trim();
        if target.is_empty() {
            return Resolution::Unresolved;
        }
        let base = target.split_once('#').map_or(target, |(b, _)| b).trim();
        if base.is_empty() {
            return Resolution::Unresolved; // `[[#Heading]]` is a link within the page
        }
        let mut candidates = vec![target, base];
        if let Some(stem) = strip_page_suffix(base) {
            candidates.push(stem.trim());
        }
        for c in &candidates {
            let found = self.lookup(home, c);
            if !matches!(found, Resolution::Unresolved) {
                return found;
            }
        }
        for c in &candidates {
            let found = self.lookup_slug(home, c);
            if !matches!(found, Resolution::Unresolved) {
                return found;
            }
        }
        Resolution::Unresolved
    }

    /// The private page an IRI names, when the IRI is one this resolver holds.
    fn entry_of_iri(&self, iri: &str) -> Option<&Entry> {
        self.vaults
            .iter()
            .find_map(|v| {
                v.by_iri
                    .get(iri)
                    .map(|&i| &v.entries[i])
                    .or_else(|| v.entries.iter().find(|e| e.iri == iri))
                    .filter(|e| e.private)
            })
            .or_else(|| self.retired.iter().map(|(_, e)| e).find(|e| e.iri == iri))
    }

    /// The public page `target` names, as written in a page of the `home`
    /// vault: its vault and its position in that vault's [`Vault::pages`].
    ///
    /// This is the one resolver. Redaction decides on it whether a link is
    /// private, and the machine scope's plain records use it to point their
    /// links at the pages' published slugs, so the two can never disagree about
    /// which page a link means. `None` for a private or unresolved target.
    #[must_use]
    pub(crate) fn resolve_public(
        &self,
        home: VaultKind,
        target: &str,
    ) -> Option<(VaultKind, usize)> {
        match self.resolve(home, target) {
            Resolution::Public(kind, index) => Some((kind, index)),
            Resolution::Private(_) | Resolution::Unresolved => None,
        }
    }

    /// `true` when `name` resolves to a current page (public or not) or a
    /// retired one, by the resolver's rules.
    #[must_use]
    pub fn is_page_name(&self, home: VaultKind, name: &str) -> bool {
        !matches!(self.resolve(home, name), Resolution::Unresolved)
    }

    /// `true` when `target` resolves to a page that is not public.
    #[must_use]
    pub fn is_private(&self, home: VaultKind, target: &str) -> bool {
        matches!(self.resolve(home, target), Resolution::Private(_))
    }

    /// What a `sources` reference names, written as a wikilink or as the IRI
    /// of a page's `resource` or `page_resource`. A page is judged by the rule
    /// that redacts links, so a source and a link can never disagree about
    /// which page is private. Any other string is [`SourceTarget::Unresolved`]
    /// and the caller decides whether it is an external IRI.
    #[must_use]
    pub fn source_target(&self, home: VaultKind, reference: &str) -> SourceTarget {
        let reference = reference.trim();
        if let Some(link) = Wikilink::parse(reference) {
            return match self.resolve(home, &link.target) {
                Resolution::Public(kind, i) => self.public_target(kind, i),
                Resolution::Private(_) => SourceTarget::Private,
                Resolution::Unresolved => SourceTarget::Unresolved,
            };
        }
        for v in &self.vaults {
            if let Some(&i) = v.by_iri.get(reference) {
                return if v.entries[i].private {
                    SourceTarget::Private
                } else {
                    self.public_target(v.kind, i)
                };
            }
        }
        if self.private_iri(reference) {
            return SourceTarget::Private;
        }
        SourceTarget::Unresolved
    }

    fn public_target(&self, kind: VaultKind, index: usize) -> SourceTarget {
        let entry = self
            .vaults
            .iter()
            .find(|v| v.kind == kind)
            .map(|v| &v.entries[index]);
        entry.map_or(SourceTarget::Unresolved, |e| SourceTarget::Public {
            iri: e.iri.clone(),
            type_name: e.type_name.clone(),
        })
    }

    /// `true` when a reference-field value names a page that is not public: a
    /// wikilink to one, one of its identity IRIs (or an IRI minted under one),
    /// or, since the field's type says its values are pages, a bare name that
    /// resolves to one.
    fn references_private(&self, home: VaultKind, value: &str) -> bool {
        let value = value.trim();
        if let Some(link) = Wikilink::parse(value) {
            return self.is_private(home, &link.target);
        }
        self.private_iri(value) || matches!(self.resolve(home, value), Resolution::Private(_))
    }

    /// Whether a structured frontmatter value contains a private link target.
    /// Used to withhold a `defines-as` conjunction whole.
    #[must_use]
    pub fn value_has_private_target(&self, home: VaultKind, value: &Yaml) -> bool {
        match value {
            Yaml::String(s) => self.whole_private_link(home, s),
            Yaml::Sequence(values) => values
                .iter()
                .any(|v| self.value_has_private_target(home, v)),
            Yaml::Mapping(values) => values
                .values()
                .any(|v| self.value_has_private_target(home, v)),
            Yaml::Tagged(value) => self.value_has_private_target(home, &value.value),
            _ => false,
        }
    }

    fn whole_private_link(&self, home: VaultKind, value: &str) -> bool {
        Wikilink::parse(value).is_some_and(|w| self.is_private(home, &w.target))
            || self.private_iri(value)
    }

    // ------------------------------------------------------------ the page

    /// `page` as every public surface may carry it, written in the `home`
    /// vault: its frontmatter and body with every reference to a page that is
    /// not public removed, by the table in the module documentation, and every
    /// other byte as written. This is the one place the rule is applied: the
    /// staged Markdown is rendered from what it returns and the corpus every
    /// other artefact is built from is built from it.
    #[must_use]
    pub fn clean_page(&self, home: VaultKind, page: &Page, tally: &mut Tally) -> Page {
        let mut clean = page.clone();
        clean.frontmatter = self.clean_frontmatter(home, &page.frontmatter, tally);
        clean.body = self.body(home, &page.body, tally);
        clean
    }

    /// The frontmatter half of [`PrivateLinks::clean_page`].
    #[must_use]
    pub fn clean_frontmatter(
        &self,
        home: VaultKind,
        fm: &Frontmatter,
        tally: &mut Tally,
    ) -> Frontmatter {
        let withheld = self.withheld_source_ids(home, fm);
        let mut out = serde_norway::Mapping::new();
        for (key, value) in &fm.map {
            let name = key.as_str().unwrap_or_default();
            if IDENTITY_KEYS.contains(&name) {
                out.insert(key.clone(), value.clone());
                continue;
            }
            if name == crate::input::definition::DEFINES_AS_KEY
                && self.value_has_private_target(home, value)
            {
                tally.frontmatter_keys_removed += 1;
                tally.frontmatter_entries_removed += 1;
                continue;
            }
            let cleaned = match name {
                "sources" if self.v3 => {
                    self.clean_entries(home, value, tally, |e| self.entry_withheld(home, e))
                }
                "supersedes" if self.v3 => self.clean_entries(home, value, tally, |e| {
                    mapping_text(e, "resource").is_some_and(|r| self.references_private(home, &r))
                }),
                "statements" if self.v3 => {
                    let pruned = prune_statement_sources(value, &withheld);
                    self.clean_entries(home, &pruned, tally, |e| {
                        ["value", "replaced-by"].iter().any(|k| {
                            mapping_text(e, k).is_some_and(|r| self.references_private(home, &r))
                        })
                    })
                }
                _ if self.reference_keys.contains(name) => self.clean_reference(home, value, tally),
                _ => self.clean_free(home, value, tally),
            };
            match cleaned {
                Some(v) => {
                    out.insert(key.clone(), v);
                }
                None => tally.frontmatter_keys_removed += 1,
            }
        }
        Frontmatter { map: out }
    }

    /// A list of structured entries with each entry `withheld` removed whole
    /// and the free text of the rest cleaned; `None` when nothing is left of a
    /// list that had entries.
    fn clean_entries(
        &self,
        home: VaultKind,
        value: &Yaml,
        tally: &mut Tally,
        withheld: impl Fn(&Yaml) -> bool,
    ) -> Option<Yaml> {
        let Yaml::Sequence(items) = value else {
            return self.clean_free(home, value, tally);
        };
        let mut kept = Vec::with_capacity(items.len());
        for item in items {
            if withheld(item) {
                tally.frontmatter_entries_removed += 1;
                continue;
            }
            if let Some(v) = self.clean_free(home, item, tally) {
                kept.push(v);
            }
        }
        (items.is_empty() || !kept.is_empty()).then_some(Yaml::Sequence(kept))
    }

    /// A reference field: every entry (or the scalar) that names a private page
    /// is removed; what is left keeps its text, with any reference embedded in
    /// it removed as in free text.
    fn clean_reference(&self, home: VaultKind, value: &Yaml, tally: &mut Tally) -> Option<Yaml> {
        match value {
            Yaml::String(s) if self.references_private(home, s) => {
                tally.frontmatter_entries_removed += 1;
                None
            }
            Yaml::Sequence(items) => {
                let mut kept = Vec::with_capacity(items.len());
                for item in items {
                    if item
                        .as_str()
                        .is_some_and(|s| self.references_private(home, s))
                    {
                        tally.frontmatter_entries_removed += 1;
                        continue;
                    }
                    if let Some(v) = self.clean_free(home, item, tally) {
                        kept.push(v);
                    }
                }
                (items.is_empty() || !kept.is_empty()).then_some(Yaml::Sequence(kept))
            }
            other => self.clean_free(home, other, tally),
        }
    }

    /// Free text: a string that is exactly one private link or IRI is removed;
    /// any other string keeps every byte except the references embedded in it.
    fn clean_free(&self, home: VaultKind, value: &Yaml, tally: &mut Tally) -> Option<Yaml> {
        match value {
            Yaml::String(s) if self.whole_private_link(home, s) => {
                tally.frontmatter_entries_removed += 1;
                None
            }
            Yaml::String(s) => match self.redact_text(home, s, &mut Tally::default()) {
                Ok(clean) => {
                    if clean != *s {
                        tally.frontmatter_inline_rewrites += 1;
                    }
                    Some(Yaml::String(clean))
                }
                // A string the redactor cannot make safe is not published.
                Err(_) => {
                    tally.frontmatter_entries_removed += 1;
                    None
                }
            },
            Yaml::Sequence(items) => {
                let kept: Vec<Yaml> = items
                    .iter()
                    .filter_map(|v| self.clean_free(home, v, tally))
                    .collect();
                (items.is_empty() || !kept.is_empty()).then_some(Yaml::Sequence(kept))
            }
            Yaml::Mapping(map) => {
                let kept: serde_norway::Mapping = map
                    .iter()
                    .filter_map(|(k, v)| self.clean_free(home, v, tally).map(|v| (k.clone(), v)))
                    .collect();
                (map.is_empty() || !kept.is_empty()).then_some(Yaml::Mapping(kept))
            }
            Yaml::Tagged(tagged) => {
                let mut clean = tagged.clone();
                clean.value = self.clean_free(home, &tagged.value, tally)?;
                Some(Yaml::Tagged(clean))
            }
            _ => Some(value.clone()),
        }
    }

    /// `true` when a `sources` entry cites a page this build must not publish:
    /// a private page by wikilink, `resource`, `page_resource` or an IRI minted
    /// under one, or a page reference that names no page it can see. The whole
    /// entry goes, so neither its `id`, its `at` nor its `locator` outlives the
    /// target (a journal, a shared ledger).
    fn entry_withheld(&self, home: VaultKind, entry: &Yaml) -> bool {
        let Some(resource) = mapping_text(entry, "resource") else {
            return false;
        };
        match self.source_target(home, &resource) {
            SourceTarget::Private => true,
            SourceTarget::Unresolved => {
                Wikilink::parse(&resource).is_some()
                    || resource
                        .trim()
                        .starts_with(crate::check::v3::temporal::PAGE_URN)
            }
            SourceTarget::Public { .. } => false,
        }
    }

    /// The local `id`s of the `sources` entries [`PrivateLinks::entry_withheld`]
    /// drops from this frontmatter, so a `statements[].sources` list does not
    /// keep naming a citation that is gone. Empty outside vocabulary 3.
    fn withheld_source_ids(&self, home: VaultKind, fm: &Frontmatter) -> HashSet<String> {
        let mut ids = HashSet::new();
        if !self.v3 {
            return ids;
        }
        if let Some(Yaml::Sequence(entries)) = fm.get("sources") {
            for entry in entries.iter().filter(|e| self.entry_withheld(home, e)) {
                if let Some(id) = mapping_text(entry, "id") {
                    ids.insert(id);
                }
            }
        }
        ids
    }

    // ---------------------------------------------------------------- body

    /// Remove the references in a Markdown body (or any prose) written in the
    /// `home` vault, leaving every other byte as written. A text the redactor
    /// refuses ([`PrivateLinks::redact_text`]) gives the empty string: nothing
    /// unsafe is ever passed through. A build checks every public page first
    /// ([`PrivateLinks::check_page`]) and refuses to publish such a page.
    #[must_use]
    pub fn body(&self, home: VaultKind, text: &str, tally: &mut Tally) -> String {
        self.redact_text(home, text, tally).unwrap_or_default()
    }

    /// `Ok` when every part of `page` the public surfaces carry can be
    /// redacted: its body, and every free-text string of its frontmatter.
    ///
    /// # Errors
    /// The first [`Refused`] its body gives.
    pub fn check_page(&self, home: VaultKind, page: &Page) -> Result<(), Refused> {
        self.redact_text(home, &page.body, &mut Tally::default())
            .map(|_| ())
    }

    /// Every page of `vaults` that is published (by
    /// [`is_published_in`](crate::check::v3::state::is_published_in)) and
    /// that the redactor refuses, as `(page path, refusal)`. A build that
    /// would publish such a page writes nothing instead.
    #[must_use]
    pub fn refusals(
        &self,
        vaults: &[&Vault],
        vocab: Option<&crate::input::vocabulary::Vocabulary>,
    ) -> Vec<(String, Refused)> {
        let mut out = Vec::new();
        for vault in vaults {
            for page in &vault.pages {
                if !crate::check::v3::state::is_published_in(page, vault.kind, vocab) {
                    continue;
                }
                if let Err(refused) = self.check_page(vault.kind, page) {
                    out.push((page.rel_path.display().to_string(), refused));
                }
            }
        }
        out
    }

    /// `true` when a reference names a page that is not public, by the
    /// resolver redaction uses: a wikilink target (`wikilink`) or a link
    /// destination (a path, an IRI or URL, an `obsidian:` URL). For checking
    /// an output independently of how it was redacted.
    #[must_use]
    pub fn names_private(&self, home: VaultKind, target: &str, wikilink: bool) -> bool {
        if wikilink {
            self.wikilink_private(home, target).is_some()
        } else {
            self.destination_private(home, target).is_some()
        }
    }

    /// `true` when `text` holds a private page's IRI (or one minted under
    /// it) anywhere: as written, case-insensitively in its scheme and
    /// authority, percent-encoded, or inside another URL.
    #[must_use]
    pub fn holds_private_iri(&self, text: &str) -> bool {
        self.iris.contains(text)
    }

    /// `Some` when a wikilink target names a page that is not public: by name
    /// (title, id, slug or alias, with or without `#heading` and `.md`), by
    /// the last segment of a path-qualified target (`[[knowledge/X]]`,
    /// `[[../working/X]]`), or, when it is an IRI or URL, as a link
    /// destination. A pipe escaped inside a table (`\|`) leaves a backslash
    /// on the target, which is not part of it.
    #[allow(clippy::option_option)] // "private, and maybe which page" is two facts.
    fn wikilink_private(&self, home: VaultKind, target: &str) -> Option<Option<&Entry>> {
        let target = target.trim();
        let target = target.strip_suffix('\\').unwrap_or(target).trim();
        if target.is_empty() {
            return None;
        }
        if has_scheme(target) {
            return self.destination_private(home, target);
        }
        if self.iris.contains(target) {
            return Some(None);
        }
        match self.resolve_reference(home, target) {
            Resolution::Private(e) => Some(Some(e)),
            _ => None,
        }
    }

    /// [`PrivateLinks::resolve`], then, for a path-qualified target, its last
    /// segment, as Obsidian and Quartz's shortest-path resolution read it.
    fn resolve_reference(&self, home: VaultKind, target: &str) -> Resolution<'_> {
        let whole = self.resolve(home, target);
        if !matches!(whole, Resolution::Unresolved) {
            return whole;
        }
        let base = target.split_once('#').map_or(target, |(b, _)| b).trim();
        match base.rsplit_once('/') {
            Some((_, last)) if !last.trim().is_empty() => self.resolve(home, last.trim()),
            _ => Resolution::Unresolved,
        }
    }

    /// The private page a link destination names: one whose IRI it holds
    /// anywhere (as written, percent-encoded or inside another URL); for an
    /// `obsidian:` URL, one its `file`, `path`, `filepath` or `name` parameter
    /// names; or a path whose last segment (percent-decoded, without `.md`,
    /// query or fragment) resolves to one. `Some(None)` is a private IRI with
    /// no page entry.
    #[allow(clippy::option_option)] // "private, and maybe which page" is two facts.
    fn destination_private(&self, home: VaultKind, dest: &str) -> Option<Option<&Entry>> {
        let dest = dest.trim();
        if dest.is_empty() || dest.starts_with('#') {
            return None;
        }
        if self.iris.contains(dest) {
            let base = dest.split(['#', '?']).next().unwrap_or(dest);
            return Some(self.entry_of_iri(base));
        }
        if let Some(path) = self.own_origin_path(dest) {
            return self.path_private(home, &path);
        }
        if has_scheme(dest) {
            let scheme = dest.split(':').next().unwrap_or_default();
            if scheme.eq_ignore_ascii_case("obsidian") {
                return self.obsidian_private(home, dest);
            }
            return self
                .private_iri(dest)
                .then(|| self.entry_of_iri(dest.split(['#', '?']).next().unwrap_or(dest)));
        }
        self.path_private(home, dest)
    }

    /// The private page a relative or root-relative link path names: its
    /// last segment, percent-decoded, without query or fragment, resolved
    /// by name. A backslash is a slash, as a browser reads a link on an
    /// `https` page; the path is read as written and, when it holds a tab or
    /// a line break, once more without them, as the URL standard drops them.
    #[allow(clippy::option_option)] // "private, and maybe which page" is two facts.
    fn path_private(&self, home: VaultKind, dest: &str) -> Option<Option<&Entry>> {
        let dest = dest.replace('\\', "/");
        let mut readings = vec![dest.clone()];
        if dest.contains(['\t', '\n', '\r']) {
            readings.push(dest.replace(['\t', '\n', '\r'], ""));
        }
        readings.iter().find_map(|dest| {
            let path = dest.split(['#', '?']).next().unwrap_or(dest);
            let path = path.trim_end_matches('/');
            let segment = path.rsplit('/').next().unwrap_or(path);
            let decoded = String::from_utf8_lossy(&iri::percent_decode_bytes(segment.as_bytes()))
                .into_owned();
            if decoded.trim().is_empty() {
                return None;
            }
            match self.resolve(home, &decoded) {
                Resolution::Private(e) => Some(Some(e)),
                _ => None,
            }
        })
    }

    /// When `url` is an absolute URL on one of the site's own origins
    /// ([`PrivateLinks::with_site_origins`]), in any spelling a browser
    /// sends to that site, its path (`/` and on), with backslashes as
    /// slashes. An `http` or `https` URL with any number of slashes or
    /// backslashes after the scheme, and a bare `www.` host (which the
    /// site's Markdown turns into a link), are read; ASCII tabs and line
    /// breaks are dropped first, as the URL standard drops them.
    fn own_origin_path(&self, url: &str) -> Option<String> {
        if self.site_hosts.is_empty() {
            return None;
        }
        let url: String = url
            .trim_matches(|c: char| c <= ' ')
            .chars()
            .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
            .collect();
        let rest = match url.split_once(':') {
            Some((scheme, rest))
                if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") =>
            {
                rest
            }
            _ if url
                .get(..4)
                .is_some_and(|www| www.eq_ignore_ascii_case("www.")) =>
            {
                url.as_str()
            }
            _ => return None,
        };
        let rest = rest.trim_start_matches(['/', '\\']);
        let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
        if !self.site_hosts.contains(&normalise_host(&rest[..end])) {
            return None;
        }
        let path = rest[end..].replace('\\', "/");
        Some(if path.starts_with('/') {
            path
        } else {
            format!("/{path}")
        })
    }

    /// The byte ranges of every absolute URL in `text` that is on the site's
    /// own origin and names a page that is not public, from its scheme (or
    /// `www.`) to its last character by [`iri::url_end`]. The text is read
    /// as written and once more without its format characters, which a URL can
    /// hold unseen. Empty when the site's origins are not configured.
    pub(super) fn own_origin_urls(
        &self,
        home: VaultKind,
        text: &str,
    ) -> Vec<std::ops::Range<usize>> {
        let mut out = self.own_origin_urls_in(home, text);
        if self.site_hosts.is_empty() || !text.chars().any(is_format_char) {
            return out;
        }
        let mut stripped = String::with_capacity(text.len());
        // For each byte kept, where it is in `text`.
        let mut origin: Vec<usize> = Vec::with_capacity(text.len());
        for (i, c) in text.char_indices().filter(|(_, c)| !is_format_char(*c)) {
            stripped.push(c);
            origin.extend(i..i + c.len_utf8());
        }
        out.extend(
            self.own_origin_urls_in(home, &stripped)
                .into_iter()
                .map(|r| origin[r.start]..origin[r.end - 1] + 1),
        );
        out.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
        let mut merged: Vec<std::ops::Range<usize>> = Vec::new();
        for r in out {
            match merged.last_mut() {
                Some(last) if r.start < last.end => last.end = last.end.max(r.end),
                _ => merged.push(r),
            }
        }
        merged
    }

    /// One reading of [`Self::own_origin_urls`].
    fn own_origin_urls_in(&self, home: VaultKind, text: &str) -> Vec<std::ops::Range<usize>> {
        static START: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
            regex::Regex::new(r"(?i)https?:|www\.").expect("valid expression")
        });
        if self.site_hosts.is_empty() {
            return Vec::new();
        }
        let mut out: Vec<std::ops::Range<usize>> = Vec::new();
        for m in START.find_iter(text) {
            if out.last().is_some_and(|r| m.start() < r.end) {
                continue;
            }
            // `www.` inside a longer word or host is not where a link starts.
            if m.as_str().len() == 4
                && text[..m.start()].chars().next_back().is_some_and(|c| {
                    c.is_alphanumeric() || matches!(c, '.' | '-' | '/' | '\\' | '@')
                })
            {
                continue;
            }
            // Another address written further on is read in its own right.
            let next = START
                .find_at(text, m.end())
                .map_or(text.len(), |following| following.start());
            // The shorter reading first: an unopened `)` mostly closes the link
            // the address is written in, but a page's name can hold one.
            let ends = [
                iri::url_end(text, m.start(), m.end(), true),
                iri::url_end_over_parens(&text[..next], m.start(), m.end()),
            ];
            let hit = ends.into_iter().find(|end| {
                self.own_origin_path(&text[m.start()..*end])
                    .is_some_and(|path| self.path_private(home, &path).is_some())
            });
            if let Some(end) = hit {
                out.push(m.start()..end);
            }
        }
        out
    }

    /// An `obsidian://open?vault=V&file=X` (or `path=`, `filepath=`,
    /// `name=`) URL, or `obsidian://vault/V/X`, that opens a private page.
    #[allow(clippy::option_option)]
    fn obsidian_private(&self, home: VaultKind, url: &str) -> Option<Option<&Entry>> {
        let after = url.split_once(':').map_or("", |(_, r)| r);
        let (path, query) = after.split_once('?').unwrap_or((after, ""));
        let query = query.split('#').next().unwrap_or(query);
        let mut targets: Vec<String> = query
            .split('&')
            .filter_map(|pair| pair.split_once('='))
            .filter(|(k, _)| {
                matches!(
                    k.to_ascii_lowercase().as_str(),
                    "file" | "path" | "filepath" | "name"
                )
            })
            .map(|(_, v)| {
                String::from_utf8_lossy(&iri::percent_decode_bytes(v.replace('+', " ").as_bytes()))
                    .into_owned()
            })
            .collect();
        if let Some(rest) = path.trim_start_matches('/').strip_prefix("vault/") {
            if let Some((_, page)) = rest.split_once('/') {
                targets.push(
                    String::from_utf8_lossy(&iri::percent_decode_bytes(page.as_bytes()))
                        .into_owned(),
                );
            }
        }
        targets
            .iter()
            .find_map(|t| match self.resolve_reference(home, t.trim()) {
                Resolution::Private(e) => Some(Some(e)),
                _ => None,
            })
    }
}

// --------------------------------------------------------- the private set

/// The format name of [`PrivateSet`] files.
pub const PRIVATE_SET_FORMAT: &str = "ontomark-private-set/1";

/// One side of a [`PrivateSet`]: the forms a page can be named by on the
/// published site.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NameForms {
    /// Quartz full slugs of where each page is (or would be) staged:
    /// `pages/<id>` for knowledge, `working/<id>` for working, through
    /// Quartz's `sluggify` ([`quartz_sluggify`]).
    pub slugs: std::collections::BTreeSet<String>,
    /// The last segment of each slug: what Quartz's shortest-path resolution
    /// and an unresolved link's `data-slug` carry.
    pub file_slugs: std::collections::BTreeSet<String>,
    /// File stems, titles, ontomark slugs and aliases, as written.
    pub names: std::collections::BTreeSet<String>,
    /// Each name through Quartz's `sluggify`.
    pub name_slugs: std::collections::BTreeSet<String>,
    /// Identity IRIs and their published web forms.
    pub iris: std::collections::BTreeSet<String>,
    /// IRI prefixes under which any IRI not in the public `iris` is private.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub iri_prefixes: Vec<String>,
}

/// Everything a post-render check needs to recognise a reference to a page
/// that is not public, computed by the one visibility rule from the sources.
/// PRIVATE DATA: written only by `ontomark private-set` to a
/// file the publishing workflow never uploads, prints or stages.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PrivateSet {
    /// [`PRIVATE_SET_FORMAT`].
    pub format: &'static str,
    /// A reminder for whoever opens the file.
    pub warning: &'static str,
    /// The pages that are not public (journals, held-back folders and
    /// retired pages included). A form a public page also carries (compared
    /// without case) is left out: it is public by right.
    pub private: NameForms,
    /// The public pages' forms, so a checker can tell a shared name apart.
    pub public: NameForms,
}

impl PrivateLinks {
    /// The [`PrivateSet`] of the pages this resolver indexes.
    #[must_use]
    pub fn private_set(&self) -> PrivateSet {
        let mut private = NameForms::default();
        let mut public = NameForms::default();
        let tree = |kind: VaultKind| match kind {
            VaultKind::Knowledge => "pages",
            VaultKind::Working => "working",
        };
        let add = |forms: &mut NameForms, slugs: Vec<String>, e: &Entry| {
            for slug in slugs {
                let file = slug.rsplit('/').next().unwrap_or(&slug).to_owned();
                forms.file_slugs.insert(file);
                forms.slugs.insert(slug);
            }
            for name in entry_names(e) {
                if name.contains('/') {
                    continue; // a path id: its stem is listed
                }
                forms.name_slugs.insert(quartz_sluggify(name.trim()));
                forms.names.insert(name.trim().to_owned());
            }
        };
        for v in &self.vaults {
            for e in &v.entries {
                let slug = quartz_sluggify(&format!("{}/{}", tree(v.kind), e.id));
                let forms = if e.private { &mut private } else { &mut public };
                add(forms, vec![slug], e);
            }
        }
        for (kind, e) in &self.retired {
            let kinds = match kind {
                Some(k) => vec![*k],
                None => vec![VaultKind::Knowledge, VaultKind::Working],
            };
            let slugs = kinds
                .into_iter()
                .flat_map(|k| {
                    std::iter::once(e.id.clone())
                        .chain(std::iter::once(e.title.clone()))
                        .map(move |n| quartz_sluggify(&format!("{}/{}", tree(k), n.trim())))
                })
                .collect();
            add(&mut private, slugs, e);
        }
        private.iris = self.private_iris.iter().cloned().collect();
        public.iris = self.public_iris.iter().cloned().collect();
        private.iri_prefixes = vec![crate::check::v3::temporal::PAGE_URN.to_owned()];
        // A spelling a public page carries, in any of its forms (title, alias,
        // file stem, ontomark slug, Quartz slug), is public by right: a link
        // that lands on it names the public page, whatever private page shares
        // it (a private working page titled like a public knowledge page). Full
        // slugs are compared exactly, without case.
        let form = |s: &str| -> String {
            let mut out = String::with_capacity(s.len());
            for c in s.trim().chars().flat_map(char::to_lowercase) {
                if c.is_whitespace() || c == '-' {
                    if !out.ends_with('-') {
                        out.push('-');
                    }
                } else {
                    out.push(c);
                }
            }
            out
        };
        let public_forms: HashSet<String> = public
            .names
            .iter()
            .chain(&public.name_slugs)
            .chain(&public.file_slugs)
            .map(|s| form(s))
            .collect();
        let public_slugs: HashSet<String> = public.slugs.iter().map(|s| s.to_lowercase()).collect();
        private
            .slugs
            .retain(|s| !public_slugs.contains(&s.to_lowercase()));
        private
            .file_slugs
            .retain(|s| !public_forms.contains(&form(s)));
        private.names.retain(|s| !public_forms.contains(&form(s)));
        private
            .name_slugs
            .retain(|s| !public_forms.contains(&form(s)));
        PrivateSet {
            format: PRIVATE_SET_FORMAT,
            warning: "Private data: never publish, upload, log or print this file.",
            private,
            public,
        }
    }
}

// ------------------------------------------------------------------ helpers

/// The text under `key` of a mapping entry, trimmed.
fn mapping_text(entry: &Yaml, key: &str) -> Option<String> {
    entry
        .as_mapping()
        .and_then(|m| m.get(Yaml::String(key.into())))
        .and_then(Yaml::as_str)
        .map(|s| s.trim().to_owned())
}

/// A `statements` value with the withheld source `ids` removed from every
/// entry's `sources` list (and the list dropped when it empties).
fn prune_statement_sources(value: &Yaml, withheld: &HashSet<String>) -> Yaml {
    let mut value = value.clone();
    if withheld.is_empty() {
        return value;
    }
    if let Yaml::Sequence(entries) = &mut value {
        for entry in entries.iter_mut().filter_map(Yaml::as_mapping_mut) {
            let sources = Yaml::String("sources".into());
            let Some(Yaml::Sequence(ids)) = entry.get_mut(&sources) else {
                continue;
            };
            let before = ids.len();
            ids.retain(|id| id.as_str().is_none_or(|id| !withheld.contains(id.trim())));
            if ids.len() != before && ids.is_empty() {
                entry.remove(&sources);
            }
        }
    }
    value
}

/// `true` when `iri` is a working page's IRI (`urn:visionflow:page:…`), the
/// scheme and namespace compared without case. Any such IRI that is not a
/// public page's is treated as private: page IRIs are minted
/// for working pages, which are private unless they say otherwise.
fn is_page_urn(iri: &str) -> bool {
    let prefix = crate::check::v3::temporal::PAGE_URN;
    iri.len() > prefix.len()
        && iri.is_char_boundary(prefix.len())
        && iri[..prefix.len()].eq_ignore_ascii_case(prefix)
}

/// The names an entry is known by: its id, the id's last path segment (the
/// file stem Obsidian and Quartz resolve), title, slug and aliases.
fn entry_names(e: &Entry) -> Vec<String> {
    let stem = e.id.rsplit('/').next().unwrap_or(&e.id).to_owned();
    [e.id.clone(), stem, e.title.clone(), e.slug.clone()]
        .into_iter()
        .chain(e.aliases.iter().cloned())
        .filter(|n| !n.trim().is_empty())
        .collect()
}

/// `name` without a `.md` or `.html` suffix in any letter case, when it has
/// one (Quartz's `slugifyFilePath` strips both).
fn strip_page_suffix(name: &str) -> Option<&str> {
    let lower = name.to_ascii_lowercase();
    [".md", ".html"]
        .iter()
        .find(|s| lower.ends_with(*s) && name.len() > s.len())
        .map(|s| &name[..name.len() - s.len()])
}

/// Quartz's `sluggify` (`quartz/util/path.ts`) of one name, lower-cased: any
/// whitespace a `-`, `&` `-and-`, `%` `-percent`, `?` and `#` dropped, a
/// trailing `/` removed. Two spellings with the same key are one page to the
/// site.
#[must_use]
pub fn quartz_slug_key(name: &str) -> String {
    quartz_sluggify(name.trim()).to_lowercase()
}

/// Quartz's `sluggify`, exactly (no lower-casing): per `/`-separated
/// segment, any whitespace (JavaScript's `\s`, [`is_js_whitespace`]) to `-`, `&` to `-and-`, `%` to `-percent`, `?`
/// and `#` dropped; then a trailing `/` removed. The published slug of a
/// staged file is this of its path without `.md`.
#[must_use]
pub fn quartz_sluggify(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            c if is_js_whitespace(c) => out.push('-'),
            '&' => out.push_str("-and-"),
            '%' => out.push_str("-percent"),
            '?' | '#' => {}
            c => out.push(c),
        }
    }
    out.strip_suffix('/').map(str::to_owned).unwrap_or(out)
}

/// `true` for a Unicode format character: general category Cf, which holds
/// the bidirectional controls (U+061C, U+200E, U+200F, U+202A to U+202E,
/// U+2066 to U+2069), the zero-width characters (U+200B to U+200D, U+2060,
/// U+FEFF), the soft hyphen and the tag characters. None is visible, and a
/// reader that normalises a name or a host drops it.
#[must_use]
pub fn is_format_char(c: char) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory};
    get_general_category(c) == GeneralCategory::Format
}

/// `s` without its format characters ([`is_format_char`]).
#[must_use]
pub fn strip_format_chars(s: &str) -> String {
    s.chars().filter(|c| !is_format_char(*c)).collect()
}

/// JavaScript's `\s`, which the site's slugifier replaces with `-`: the
/// ECMAScript white space (tab, vertical tab, form feed, U+FEFF and every
/// space separator, category Zs) and line terminators (line feed, carriage
/// return, U+2028, U+2029). Unlike Rust's `char::is_whitespace`, it holds
/// U+FEFF and not U+0085.
#[must_use]
pub fn is_js_whitespace(c: char) -> bool {
    use unicode_general_category::{get_general_category, GeneralCategory};
    matches!(
        c,
        '\t' | '\n' | '\u{b}' | '\u{c}' | '\r' | '\u{feff}' | '\u{2028}' | '\u{2029}'
    ) || get_general_category(c) == GeneralCategory::SpaceSeparator
}

/// The host of a site origin (`https://example.org`, `example.org:443` or
/// `www.example.org.`) as [`PrivateLinks::own_origin_path`] compares it.
fn site_host(origin: &str) -> String {
    let origin = origin.trim();
    let rest = match origin.split_once("://") {
        Some((_, rest)) => rest,
        None => origin,
    };
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    normalise_host(&rest[..end])
}

/// A URL's authority reduced to the host a browser connects to, for
/// comparison: without user information and port, percent-decoded, without
/// format characters, lower-cased, without a trailing `.` and a leading
/// `www.`.
fn normalise_host(authority: &str) -> String {
    let host = authority.rsplit_once('@').map_or(authority, |(_, h)| h);
    let host = if host.starts_with('[') {
        host.split_inclusive(']').next().unwrap_or(host)
    } else {
        host.split(':').next().unwrap_or(host)
    };
    let decoded = String::from_utf8_lossy(&iri::percent_decode_bytes(host.as_bytes())).into_owned();
    let host = strip_format_chars(&decoded).to_lowercase();
    let host = host.trim_end_matches('.');
    host.strip_prefix("www.").unwrap_or(host).to_owned()
}

/// `true` when `s` starts with a URI scheme and a colon (`urn:`, `https:`).
fn has_scheme(s: &str) -> bool {
    let Some((scheme, rest)) = s.split_once(':') else {
        return false;
    };
    !rest.is_empty()
        && scheme.len() >= 2
        && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// May the author's visible text stand in for a reference to a private page?
/// Not when it is (or contains) a name that identifies that page: the text of
/// a reference is never allowed to carry its target. Names are compared
/// without case, spacing or punctuation, so `HiddenPrototype`,
/// `hidden-prototype` and `Hidden_Prototype` all carry `Hidden Prototype`.
fn safe_label(shown: &str, entry: &Entry) -> bool {
    let low = shown.to_lowercase();
    let compact_shown = compact(shown);
    let names = [&entry.title, &entry.id, &entry.slug, &entry.iri]
        .into_iter()
        .chain(entry.aliases.iter());
    for n in names {
        let n = n.trim().to_lowercase();
        if !n.is_empty() && low.contains(&n) {
            return false;
        }
        let c = compact(&n);
        if !c.is_empty() && compact_shown.contains(&c) {
            return false;
        }
    }
    true
}

/// Letters and digits only, lower-cased.
fn compact(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vault(kind: VaultKind, pages: &[(&str, &str)]) -> Vault {
        Vault {
            root: std::path::PathBuf::from("/v"),
            kind,
            pages: pages
                .iter()
                .map(|(id, text)| {
                    Page::parse(format!("/v/{id}.md"), format!("{id}.md"), *id, text).unwrap()
                })
                .collect(),
            journals: Vec::new(),
            skipped: Vec::new(),
        }
    }

    fn knowledge() -> Vault {
        vault(
            VaultKind::Knowledge,
            &[
                ("Open Page", "---\ntype: Class\npublic: true\n---\nx\n"),
                (
                    "Secret Thing",
                    "---\ntype: Class\npublic: false\nresource: urn:ngm:class:secret-thing\naliases: [Hush, Secret Alias]\n---\nx\n",
                ),
                ("No Frontmatter", "just prose\n"),
                ("Düsseldorf Plan", "---\ntype: Class\n---\nx\n"),
                ("AI", "---\ntype: Class\npublic: false\n---\nx\n"),
            ],
        )
    }

    fn working() -> Vault {
        vault(
            VaultKind::Working,
            &[
                ("Private Note", "---\ntype: Note\n---\nx\n"),
                (
                    "soundcheck",
                    "---\ntype: Note\nvisibility: private\n---\nx\n",
                ),
            ],
        )
    }

    fn v3() -> crate::input::vocabulary::Vocabulary {
        crate::input::vocabulary::Vocabulary::from_yaml_str(
            "version: 3\nnamespace: \"urn:ngm:class:\"\nworking_private_store: git\nrelations:\n  is-a: { owl: \"rdfs:subClassOf\" }\n  related-to: { owl: \"vc:relatedTo\" }\n  defines-as: { owl: \"owl:equivalentClass\" }\nscalars:\n  summary: { type: text }\n  keywords: { type: list }\n  parent-note: { type: text }\n",
        )
        .unwrap()
    }

    fn links() -> PrivateLinks {
        PrivateLinks::new(&[&knowledge(), &working()])
    }

    fn body(text: &str) -> (String, Tally) {
        let mut t = Tally::default();
        let out = links().body(VaultKind::Knowledge, text, &mut t);
        (out, t)
    }

    fn fm(links: &PrivateLinks, text: &str) -> (serde_norway::Value, Tally) {
        let mut t = Tally::default();
        let parsed = Frontmatter::parse(text).unwrap();
        let out = links.clean_frontmatter(VaultKind::Knowledge, &parsed, &mut t);
        (serde_norway::Value::Mapping(out.map), t)
    }

    // ------------------------------------------------------------- body

    #[test]
    fn a_plain_link_to_a_private_page_becomes_the_marker() {
        let (out, t) = body("See [[Secret Thing]] now.\n");
        assert_eq!(out, "See (private link) now.\n");
        assert_eq!(t.body_links_rewritten, 1);
        assert_eq!(t.body_labels_kept, 0);
    }

    #[test]
    fn a_heading_link_becomes_the_marker() {
        assert_eq!(body("[[Secret Thing#Detail]]\n").0, "(private link)\n");
        assert_eq!(body("[[Secret Thing#^abc123]]\n").0, "(private link)\n");
    }

    #[test]
    fn a_safe_display_text_survives_and_an_unsafe_one_does_not() {
        assert_eq!(
            body("[[Secret Thing|a neutral alias]]\n").0,
            "a neutral alias\n"
        );
        assert_eq!(
            body("[[Secret Thing|secret thing]]\n").0,
            "(private link)\n"
        );
        assert_eq!(body("[[Secret Thing|Hush]]\n").0, "(private link)\n");
        assert_eq!(
            body("[[Secret Thing|the Secret Thing page]]\n").0,
            "(private link)\n"
        );
        assert_eq!(body("[[Secret Thing|]]\n").0, "(private link)\n");
        let (_, t) = body("[[Secret Thing|a neutral alias]]\n");
        assert_eq!(t.body_labels_kept, 1);
    }

    #[test]
    fn an_embed_of_a_private_page_is_removed() {
        let (out, t) = body("before ![[Secret Thing]] after\n");
        assert_eq!(out, "before  after\n");
        assert_eq!(t.embeds_removed, 1);
        assert_eq!(body("![[Secret Thing|300]]\n").0, "\n");
        assert_eq!(body("![[Secret Thing#^block]]\n").0, "\n");
    }

    #[test]
    fn resolution_follows_the_builds_name_rules() {
        assert_eq!(body("[[secret thing]]\n").0, "(private link)\n");
        assert_eq!(body("[[Hush]]\n").0, "(private link)\n");
        assert_eq!(body("[[Private Note]]\n").0, "(private link)\n");
        assert_eq!(body("[[No Frontmatter]]\n").0, "(private link)\n");
        assert_eq!(body("[[Secret Thing.md]]\n").0, "(private link)\n");
    }

    #[test]
    fn public_and_unresolved_targets_are_untouched() {
        let text = "[[Open Page]] [[Nothing Here]] [[Open Page|shown]] [[#Local]] [x](Open%20Page.md) [y](https://example.org/Secret%20Thing) <https://example.org/x>\n";
        let (out, t) = body(text);
        assert_eq!(out, text);
        assert!(!t.changed());
    }

    #[test]
    fn a_markdown_link_to_a_private_page_keeps_its_text_and_loses_its_destination() {
        assert_eq!(
            body("Read [the notes](Secret%20Thing.md) first.\n").0,
            "Read the notes first.\n"
        );
        assert_eq!(
            body("Read [the notes](../pages/Secret Thing) first.\n").0,
            "Read [the notes](../pages/Secret Thing) first.\n",
            "a destination with a space is not a CommonMark link destination"
        );
        assert_eq!(
            body("Read [the notes](<../pages/Secret Thing.md#Part>) first.\n").0,
            "Read the notes first.\n"
        );
        assert_eq!(
            body("Read [Secret Thing](Secret%20Thing.md).\n").0,
            "Read (private link).\n"
        );
        assert_eq!(body("Read [](Hush.md).\n").0, "Read (private link).\n");
        assert_eq!(
            body("An IRI [the class](urn:ngm:class:secret-thing) here.\n").0,
            "An IRI the class here.\n"
        );
    }

    /// A wikilink written inside a public link's destination is still a
    /// reference.
    #[test]
    fn a_wikilink_inside_a_public_links_destination_is_still_a_reference() {
        assert_eq!(
            body(
                "The [repo](https://github.com/x/[[Secret Thing]]-tool?tab=1) and [[Open Page]].\n"
            )
            .0,
            "The [repo](https://github.com/x/(private link)-tool?tab=1) and [[Open Page]].\n"
        );
        assert_eq!(
            body("<https://x.org/[[Secret Thing]]> <a href=\"https://x.org/[[Hush]]\">x</a>\n").0,
            "<https://x.org/(private link)> <a href=\"#\">x</a>\n"
        );
    }

    #[test]
    fn a_markdown_image_or_embed_of_a_private_page_is_removed() {
        let (out, t) = body("before ![a diagram](Secret%20Thing.md) after\n");
        assert_eq!(out, "before  after\n");
        assert_eq!(t.embeds_removed, 1);
        let text = "![an asset](assets/image_1.png)\n";
        assert_eq!(body(text).0, text);
    }

    #[test]
    fn an_iri_of_a_private_page_or_minted_under_one_is_a_reference() {
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()))
            .with_profile(&crate::profile::test_estate());
        let mut t = Tally::default();
        let out = links.body(
            VaultKind::Knowledge,
            "See urn:ngm:class:secret-thing, <urn:ngm:class:secret-thing#axiom> and https://narrativegoldmine.com/class/secret-thing/part; not urn:ngm:class:secret-thing-two.\n",
            &mut t,
        );
        assert_eq!(
            out,
            "See (private link), (private link) and (private link); not urn:ngm:class:secret-thing-two.\n"
        );
        assert!(links.private_iri("urn:ngm:class:secret-thing?x=1"));
        assert!(!links.private_iri("urn:ngm:class:open-page"));
    }

    #[test]
    fn a_link_reference_definition_and_an_html_link_to_a_private_page_lose_their_destination() {
        let text = "See [notes][n] and <a href=\"Secret%20Thing.md\">this</a>.\n\n[n]: Secret%20Thing.md\n[^1]: Secret Thing, a footnote.\nend\n";
        assert_eq!(
            body(text).0,
            "See notes and <a href=\"#\">this</a>.\n\n\n[^1]: Secret Thing, a footnote.\nend\n"
        );
        // A line under a paragraph is not a definition (a definition cannot
        // interrupt a paragraph): it is prose, and `[notes][n]` links nowhere.
        let text = "See [notes][n].\n[n]: Secret%20Thing.md\n";
        assert_eq!(body(text).0, text);
    }

    /// Code is authored text, left as written, except that a wikilink to a
    /// private page is removed wherever it is written (readers
    /// disagree about where code ends). A fence the parser does not close is
    /// still read as prose.
    #[test]
    fn code_is_as_written_but_for_a_reference_to_a_private_page() {
        let text = "```\n[[Secret Thing]] [[Open Page]] x\n```\n`[[Secret Thing]]` and ``[[Open Page]]``\n~~~md\n[[Secret Thing]]\n~~~\n";
        let (out, _) = body(text);
        assert_eq!(
            out,
            "```\n(private link) [[Open Page]] x\n```\n`(private link)` and ``[[Open Page]]``\n~~~md\n(private link)\n~~~\n"
        );
        let text = "```\n[x](Secret%20Thing.md) Secret Thing\n```\n";
        assert_eq!(body(text).0, text, "a Markdown link in closed code is text");
        let (out, _) = body("a `x` [[Secret Thing]] `y`\n");
        assert_eq!(out, "a `x` (private link) `y`\n");
        assert_eq!(body("`oops [[Secret Thing]]\n").0, "`oops (private link)\n");
        let text = "````\n```\n[x](Secret%20Thing.md)\n````\n[[Secret Thing]]\n";
        assert_eq!(
            body(text).0,
            "````\n```\n[x](Secret%20Thing.md)\n````\n(private link)\n"
        );
    }

    #[test]
    fn crlf_and_missing_final_newline_are_preserved() {
        let (out, _) = body("one [[Secret Thing]]\r\ntwo\r\nthree [[Hush|ok]]");
        assert_eq!(out, "one (private link)\r\ntwo\r\nthree ok");
        let text = "```\r\n[[Open Page]]\r\n```\r\n";
        assert_eq!(body(text).0, text);
        assert_eq!(
            body("```\r\n[[Secret Thing]]\r\n```\r\n").0,
            "```\r\n(private link)\r\n```\r\n"
        );
    }

    #[test]
    fn unicode_prose_is_byte_identical_around_a_rewrite() {
        let (out, _) =
            body("naïve – [[Secret Thing]] – 日本語 [[Düsseldorf Plan|Düsseldorf Plan]] ✓\n");
        assert_eq!(out, "naïve – (private link) – 日本語 (private link) ✓\n");
        let (out, _) = body("[[Secret Thing|日本語の別名]]\n");
        assert_eq!(out, "日本語の別名\n");
    }

    #[test]
    fn an_escaped_pipe_in_a_table_is_a_pipe() {
        assert_eq!(body("| [[Secret Thing\\|neutral]] |\n").0, "| neutral |\n");
    }

    #[test]
    fn a_working_page_resolves_into_the_knowledge_vault() {
        let mut t = Tally::default();
        let out = links().body(
            VaultKind::Working,
            "[[Secret Thing]] [[Open Page]]\n",
            &mut t,
        );
        assert_eq!(out, "(private link) [[Open Page]]\n");
    }

    #[test]
    fn a_held_back_folder_and_a_journal_are_non_public() {
        let mut k = vault(
            VaultKind::Knowledge,
            &[("Misc Page", "---\ntype: Class\npublic: true\n---\nx\n")],
        );
        k.pages[0].rel_path = std::path::PathBuf::from("misc/Misc Page.md");
        k.journals.push(
            Page::parse(
                "/v/journals/2026-10-01.md",
                "journals/2026-10-01.md",
                "2026-10-01",
                "x",
            )
            .unwrap(),
        );
        let l = PrivateLinks::new(&[&k]);
        let mut t = Tally::default();
        assert_eq!(
            l.body(
                VaultKind::Knowledge,
                "[[Misc Page]] [[2026-10-01]]\n",
                &mut t
            ),
            "(private link) (private link)\n"
        );
    }

    /// A private page's name in
    /// plain text is free text and is never rewritten, in any spelling.
    #[test]
    fn free_text_naming_a_private_page_is_never_rewritten() {
        for text in [
            "Harbour default soundcheck, a soundcheck of soundchecks.\n",
            "AI and A.I. and AIs; Secret Thing, Secret Things, Secret-Thing-v2, SECRET THING.\n",
            "Hush, Secret Alias, secret-thing, Private Note, private-note, soundcheck.\n",
            "Cafe\u{301} Noir and Café Noir; Düsseldorf Plan.\n",
        ] {
            let (out, t) = body(text);
            assert_eq!(out, text);
            assert!(!t.changed(), "{text}");
        }
    }

    #[test]
    fn a_private_title_is_never_emitted_by_a_rewritten_reference() {
        let samples = [
            "x [[Secret Thing]] y\n",
            "x [[Secret Thing|Secret Thing]] y\n",
            "x [[secret thing#H|My Secret Thing note]] y\n",
            "![[Secret Thing]]\n",
            "x [[Hush]] y\n",
            "x [[Hush|HUSH]] y\n",
            "x [Hush](Secret%20Thing.md) y\n",
            "x [urn:ngm:class:secret-thing](urn:ngm:class:secret-thing) y\n",
        ];
        for s in samples {
            let out = body(s).0.to_lowercase();
            for banned in ["secret thing", "hush", "secret alias", "secret-thing"] {
                assert!(!out.contains(banned), "{s:?} -> {out:?}");
            }
        }
    }

    // ------------------------- what the site's own renderer links

    /// Math is not code. The site loads `remark-math` and Obsidian
    /// parses math, so a code span that math splits, or a fence that a `$$`
    /// block swallows, hides nothing.
    #[test]
    fn math_hides_no_reference() {
        assert_eq!(
            body("$`$ [[Secret Thing]] $`$\n").0,
            "$`$ (private link) $`$\n"
        );
        assert_eq!(
            body("$$\n```\n$$\n[[Secret Thing]] and [notes](Secret%20Thing.md)\n$$\n```\n$$\n").0,
            "$$\n```\n$$\n(private link) and notes\n$$\n```\n$$\n"
        );
        assert_eq!(body("$x [[Secret Thing]] y$\n").0, "$x (private link) y$\n");
        let text = "$$\nE = mc^2\n$$\nand $a$ with [[Open Page]]\n";
        assert_eq!(body(text).0, text, "math with no reference is as written");
    }

    /// Quartz rewrites every wikilink's anchor to its slug before it
    /// parses the page, so a backtick in an anchor opens no code span. The
    /// one-line form was redacted by 0.16.0 and passed by the first tree redactor.
    #[test]
    fn quartzs_anchor_rewrite_opens_no_code_span() {
        assert_eq!(
            body("[[Open Page#`|y]] [[Secret Thing]] `end`\n").0,
            "[[Open Page#`|y]] (private link) `end`\n"
        );
        assert_eq!(
            body("[[Open Page#`|y]] [[Secret Thing]]\n`end`\n").0,
            "[[Open Page#`|y]] (private link)\n`end`\n"
        );
        assert_eq!(
            body("[[Open Page#$|y]] [[Secret Thing]] $end$\n").0,
            "[[Open Page#$|y]] (private link) $end$\n"
        );
    }

    /// The site's slugifier sends these spellings to the private page.
    #[test]
    fn a_spelling_quartz_slugifies_to_a_private_page_is_a_reference() {
        for (input, expected) in [
            ("x [[Secret\tThing]] y\n", "x (private link) y\n"),
            ("x [[Secret\nThing]] y\n", "x (private link) y\n"),
            ("x [[Secret\u{a0}Thing]] y\n", "x (private link) y\n"),
            ("x [[Secret Thing?]] y\n", "x (private link) y\n"),
            ("x [[Secret Thing.html]] y\n", "x (private link) y\n"),
            ("x [[Secret Thing.MD]] y\n", "x (private link) y\n"),
            ("x [[SECRET THING.Html|neutral]] y\n", "x neutral y\n"),
            (
                "x [notes](../working/Private%20Note.html) y\n",
                "x notes y\n",
            ),
            ("x [notes](../pages/Secret-Thing.HTML) y\n", "x notes y\n"),
            ("x [notes](Secret%09Thing.md) y\n", "x notes y\n"),
        ] {
            assert_eq!(body(input).0, expected, "{input:?}");
        }
        // A spelling that is a different slug is a different page.
        let text = "x [[SecretThing]] [[Secret_Thing]] [[Open Page.md]] y\n";
        assert_eq!(body(text).0, text);
    }

    /// An address in any script is read, whatever its first bytes are: with an
    /// own origin set, a short address was once cut inside a character.
    #[test]
    fn an_address_that_starts_with_non_latin_text_is_read() {
        let links = PrivateLinks::new(&[&knowledge(), &working()])
            .with_site_origins(&["https://notes.example.org".to_owned()]);
        let text = "a [b](\u{65e5}\u{672c}.md) [c](ab\u{2014}d) [d](\u{1f980}\u{1f980}) <\u{e9}t\u{e9}s> e\n";
        let clean = links.body(VaultKind::Knowledge, text, &mut Tally::default());
        assert_eq!(clean, text);
    }

    /// The public site's own origin in every spelling a browser sends to the
    /// same site: an absolute URL on it to a private page is a reference,
    /// as a relative link is. Another site's URL with the same path, and a
    /// URL on the own origin to a public page, are untouched.
    #[test]
    fn an_absolute_url_on_the_sites_own_origin_is_a_reference_in_every_spelling() {
        let links = PrivateLinks::new(&[&knowledge(), &working()])
            .with_site_origins(&["https://notes.example.org".to_owned()]);
        let clean = |text: &str| {
            let mut t = Tally::default();
            links.body(VaultKind::Knowledge, text, &mut t)
        };
        for url in [
            "https://notes.example.org/notes/working/Private-Note",
            "https://notes.example.org:443/notes/working/Private-Note",
            "http://notes.example.org:80/notes/working/Private-Note",
            "https://notes.example.org./notes/working/Private-Note",
            "https://www.notes.example.org/notes/working/Private-Note",
            "HTTPS://NOTES.EXAMPLE.ORG/notes/working/Private-Note",
            "https://reader:pw@notes.example.org/notes/working/Private-Note",
            "https:/notes.example.org/notes/working/Private-Note",
            "https://notes.example.org:443/notes/working/Private-Note#part",
            "https://notes.example.org/notes/working/Private-Note?view=1",
            "https://notes.exa\u{200b}mple.org/notes/working/Private-Note",
            "https://notes.example.org/notes/Secret-Thing",
            "https://notes.example.org/page/Secret%20Thing",
        ] {
            assert_eq!(
                clean(&format!("x [words]({url}) y\n")),
                "x words y\n",
                "{url:?}"
            );
            assert_eq!(
                clean(&format!("x <a href=\"{url}\">words</a> y\n")),
                "x <a href=\"#\">words</a> y\n",
                "{url:?}"
            );
            assert_eq!(
                clean(&format!("see {url} now.\n")),
                "see (private link) now.\n",
                "{url:?}"
            );
            assert!(
                links.names_private(VaultKind::Knowledge, url, false),
                "{url:?}"
            );
        }
        // Backslashes are slashes to a browser reading an `https` URL.
        let text =
            "x <a href=\"https:\\\\notes.example.org\\notes\\working\\Private-Note\">w</a> y\n";
        assert_eq!(clean(text), "x <a href=\"#\">w</a> y\n");
        // A bare `www.` link (the site's Markdown autolinks it).
        assert_eq!(
            clean("see www.notes.example.org/notes/working/Private-Note now\n"),
            "see (private link) now\n"
        );
        for text in [
            "x [w](https://other.example.org/notes/working/Private-Note) y\n",
            "x [w](https://notes.example.org:443/notes/Open-Page) y\n",
            "see https://notes.example.org/notes/Open-Page now\n",
            "see https://notes.example.org.evil.example/notes/working/Private-Note now\n",
        ] {
            assert_eq!(clean(text), text, "{text:?}");
        }
        // No origin configured: an absolute URL is another site's.
        let text = "x [w](https://notes.example.org/notes/working/Private-Note) y\n";
        assert_eq!(body(text).0, text);
    }

    /// A format character (general category Cf, the bidirectional controls
    /// among them) inside a link target is dropped before the target is
    /// resolved; a character the site's slugifier reads as whitespace
    /// (JavaScript's `\s`, U+FEFF included) separates words as a space does;
    /// U+0085, which that slugifier does not read as whitespace, does not.
    #[test]
    fn a_format_character_inside_a_link_target_hides_no_reference() {
        for c in [
            '\u{ad}',
            '\u{61c}',
            '\u{180e}',
            '\u{200b}',
            '\u{200c}',
            '\u{200d}',
            '\u{200e}',
            '\u{200f}',
            '\u{202a}',
            '\u{202b}',
            '\u{202c}',
            '\u{202d}',
            '\u{202e}',
            '\u{2060}',
            '\u{2061}',
            '\u{2066}',
            '\u{2067}',
            '\u{2068}',
            '\u{2069}',
            '\u{feff}',
            '\u{fff9}',
            '\u{e0001}',
            '\u{e0041}',
        ] {
            for text in [
                format!("x [[Secret Th{c}ing]] y\n"),
                format!("x [[{c}Secret Thing]] y\n"),
                format!("x [[Secret Thing{c}|shown]] y\n"),
                format!("x [w](Secret%20Th{c}ing.md) y\n"),
            ] {
                let out = body(&text).0;
                assert!(
                    out == "x (private link) y\n" || out == "x shown y\n" || out == "x w y\n",
                    "U+{:04X}: {out:?}",
                    c as u32
                );
            }
        }
        assert_eq!(
            body("x [[Secret\u{feff}Thing]] y\n").0,
            "x (private link) y\n"
        );
        let nel = "x [[Secret\u{85}Thing]] y\n";
        assert_eq!(body(nel).0, nel);
    }

    /// The same in frontmatter: the corpus's `Properties` component turns a
    /// frontmatter wikilink into a link by the same slugifier.
    #[test]
    fn a_frontmatter_value_quartz_slugifies_to_a_private_page_is_removed() {
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()));
        let (out, _) = fm(
            &links,
            "type: Class\nis-a: ['[[Secret Thing.MD]]', '[[Open Page]]']\nsummary: \"see [[Secret\\tThing]] now\"\nsee-also: '[[Secret Thing?]]'\n",
        );
        assert_eq!(out["is-a"].as_sequence().unwrap().len(), 1);
        assert_eq!(out["summary"].as_str(), Some("see (private link) now"));
        assert!(out.get("see-also").is_none(), "{out:?}");
    }

    /// The raw text is searched whatever any reader takes for code: readers
    /// disagree about where code ends (math, the anchor rewrite, the
    /// explorer's own code split), and a wikilink in code is never needed as
    /// a link. A private IRI is an identifier wherever it is written.
    #[test]
    fn a_reference_in_code_is_removed_and_other_code_is_as_written() {
        let text = "```\n[[Secret Thing]] urn:ngm:class:secret-thing\n```\n`[[Open Page]]` `x`\n";
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()))
            .with_profile(&crate::profile::test_estate());
        let out = links.body(VaultKind::Knowledge, text, &mut Tally::default());
        assert_eq!(
            out,
            "```\n(private link) (private link)\n```\n`[[Open Page]]` `x`\n"
        );
    }

    fn retired_list() -> super::super::retired::Retired {
        super::super::retired::Retired::parse(
            "version: 1\nretired:\n  - name: Old Prototype\n    vault: knowledge\n    aliases: [Zero Model]\n    iris: [urn:ngm:class:old-prototype]\n  - name: Open Page\n",
            "retired.yaml",
        )
        .unwrap()
    }

    /// A deleted or renamed private page stays private.
    #[test]
    fn a_retired_page_is_private_and_a_name_a_current_page_carries_is_not() {
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()))
            .with_profile(&crate::profile::test_estate())
            .with_retired(&retired_list());
        let mut t = Tally::default();
        let out = links.body(
            VaultKind::Working,
            "[[Old Prototype]] [[zero model|a neutral label]] ![[Old Prototype]] [x](Old%20Prototype.md) <urn:ngm:class:old-prototype> [[Old\tPrototype]] [[Open Page]]\n",
            &mut t,
        );
        assert_eq!(
            out,
            "(private link) a neutral label  x (private link) (private link) [[Open Page]]\n"
        );
        assert!(links.private_iri("urn:ngm:class:old-prototype"));
        assert!(!links.is_private(VaultKind::Knowledge, "Open Page"));
    }

    /// A working page's IRI that is not a public page's is private, held
    /// by a current page or not.
    #[test]
    fn any_page_iri_that_is_not_a_public_pages_is_private() {
        let w = vault(
            VaultKind::Working,
            &[(
                "Open",
                "---\ntype: Note\nvisibility: public\npage_resource: urn:visionflow:page:bbb222\n---\nx\n",
            )],
        );
        let links = PrivateLinks::new_with(&[&knowledge(), &w], Some(&v3()));
        let mut t = Tally::default();
        let out = links.body(
            VaultKind::Knowledge,
            "gone urn:visionflow:page:zzz999, <URN:VisionFlow:page:zzz999#x> and urn%3Avisionflow%3Apage%3Azzz999; kept urn:visionflow:page:bbb222 and urn:visionflow:page:bbb222#part and urn:visionflow:page: alone\n",
            &mut t,
        );
        assert_eq!(
            out,
            "gone (private link), (private link) and (private link); kept urn:visionflow:page:bbb222 and urn:visionflow:page:bbb222#part and urn:visionflow:page: alone\n"
        );
        assert!(links.private_iri("urn:visionflow:page:zzz999"));
        assert!(!links.private_iri("urn:visionflow:page:bbb222"));
    }

    /// The private set: a private page's slugs, names and IRIs, but no
    /// spelling a public page carries in any form.
    #[test]
    fn the_private_set_leaves_out_every_spelling_a_public_page_carries() {
        let k = vault(
            VaultKind::Knowledge,
            &[(
                "Bright Harbour",
                // A declared slug: the private page's ontomark slug is then a
                // spelling no exact comparison finds on the public side.
                "---\ntype: Class\npublic: true\nslug: harbour-light\n---\nx\n",
            )],
        );
        let w = vault(
            VaultKind::Working,
            &[
                ("Bright Harbour", "---\ntype: Note\nvisibility: private\n---\nx\n"),
                (
                    "Dim Lamp",
                    "---\ntype: Note\nvisibility: private\naliases: [Quiet Wick]\npage_resource: urn:visionflow:page:dim-lamp\n---\nx\n",
                ),
            ],
        );
        let set = PrivateLinks::new_with(&[&k, &w], Some(&v3())).private_set();
        assert_eq!(set.format, PRIVATE_SET_FORMAT);
        assert!(set.private.slugs.contains("working/Bright-Harbour"));
        assert!(set.private.slugs.contains("working/Dim-Lamp"));
        for shared in ["Bright Harbour", "bright-harbour", "Bright-Harbour"] {
            assert!(!set.private.names.contains(shared), "{shared}");
            assert!(!set.private.name_slugs.contains(shared), "{shared}");
            assert!(!set.private.file_slugs.contains(shared), "{shared}");
        }
        assert!(set.private.names.contains("Quiet Wick"));
        assert!(set.private.name_slugs.contains("Quiet-Wick"));
        assert!(set.private.file_slugs.contains("Dim-Lamp"));
        assert!(set.private.iris.contains("urn:visionflow:page:dim-lamp"));
        assert!(set.public.slugs.contains("pages/Bright-Harbour"));
        assert_eq!(set.private.iri_prefixes, ["urn:visionflow:page:"]);
    }

    /// An edit that ends where Quartz deleted a `%%` comment does not
    /// reach into the comment.
    #[test]
    fn an_edit_beside_a_deleted_comment_removes_only_the_reference() {
        assert_eq!(
            body("See [[Secret Thing]]%% keep me %% end\n").0,
            "See (private link)%% keep me %% end\n"
        );
        assert_eq!(
            body("%% one %%[[Secret Thing]]%% two %%\n").0,
            "%% one %%(private link)%% two %%\n"
        );
    }

    /// A text run holding an escape or an entity maps a hit to the
    /// reference alone, not to the whole run.
    #[test]
    fn a_reference_in_a_run_with_an_escape_or_entity_removes_only_the_reference() {
        assert_eq!(
            body("a \\*b [[Secret Thing]] c &amp; d\n").0,
            "a \\*b (private link) c &amp; d\n"
        );
        assert_eq!(
            body("x &copy; [[Hush|neutral]] y \\_z\n").0,
            "x &copy; neutral y \\_z\n"
        );
        assert_eq!(
            body("&#x41;&eacute; \\[[Secret Thing]] w\n").0,
            "&#x41;&eacute; \\(private link) w\n"
        );
    }

    /// The same as a property over generated bodies: references to
    /// private pages, public links, `%%` comments, escapes, entities, code,
    /// math, fences, tables, HTML, multi-byte, zero-width and no-break
    /// characters, CRLF and a byte-order mark, in any order. Every sentinel
    /// word (`w0`, `w1`, …, never part of a reference) survives, the output
    /// names no private page as a link, a second pass changes nothing, and
    /// nothing panics.
    mod generated {
        use super::*;
        use proptest::prelude::*;

        const PIECES: &[&str] = &[
            "[[Secret Thing]]",
            "[[Hush|a neutral label]]",
            "![[Secret Thing]]",
            "[[Open Page]]",
            "[[Open Page#`|y]]",
            "[notes](Secret%20Thing.md)",
            "[open](Open%20Page.md)",
            "%%",
            "%% c %%",
            "\\*",
            "\\_",
            "\\[",
            "&amp;",
            "&eacute;",
            "&#x41;",
            "`",
            "``",
            "$",
            "$$",
            "\n```\n",
            "\n~~~\n",
            "\n$$\n",
            "| a | b |\n|---|---|\n| ",
            " |",
            "<span>",
            "</span>",
            "<a href=\"Open%20Page.md\">o</a>",
            "> [!note] t\n> ",
            "* ",
            "\n",
            "\r\n",
            "\n\n",
            " ",
            "naïve",
            "日本語",
            "\u{200b}",
            "\u{a0}",
            "**",
            "_",
            "[",
            "]",
            "(",
            ")",
            "#",
            "#^b1",
            "|",
        ];

        fn body_strategy() -> impl Strategy<Value = (String, Vec<String>)> {
            proptest::collection::vec((0..PIECES.len(), any::<bool>()), 1..40).prop_map(|parts| {
                let mut text = String::new();
                let mut sentinels = Vec::new();
                if parts.first().is_some_and(|(_, bom)| *bom) && parts.len() % 7 == 0 {
                    text.push('\u{feff}');
                }
                for (i, (piece, word)) in parts.into_iter().enumerate() {
                    text.push_str(PIECES[piece]);
                    if word {
                        let w = format!(" w{i} ");
                        sentinels.push(format!("w{i}"));
                        text.push_str(&w);
                    }
                }
                (text, sentinels)
            })
        }

        proptest! {
            #![proptest_config(ProptestConfig { cases: 3000, ..ProptestConfig::default() })]
            #[test]
            fn redaction_removes_references_only_and_settles(input in body_strategy()) {
                let (text, sentinels) = input;
                let l = links();
                let mut t = Tally::default();
                let Ok(once) = l.redact_text(VaultKind::Knowledge, &text, &mut t) else {
                    // A refusal publishes nothing: nothing to compare.
                    return Ok(());
                };
                for w in &sentinels {
                    prop_assert_eq!(
                        once.matches(w.as_str()).count(),
                        text.matches(w.as_str()).count(),
                        "sentinel {} lost: {:?} -> {:?}", w, text, once
                    );
                }
                prop_assert!(!once.contains("[[Secret Thing"), "{:?} -> {:?}", text, once);
                // A Markdown link in code is text to every reader; the
                // fixed-example tests cover Markdown links in prose.
                let twice = l
                    .redact_text(VaultKind::Knowledge, &once, &mut Tally::default())
                    .expect("a redacted text is never refused");
                prop_assert_eq!(&twice, &once, "not idempotent: {:?}", text);
            }
        }
    }

    // ------------------------------------------------------ frontmatter

    #[test]
    fn a_reference_field_loses_its_private_entries_and_free_text_keeps_every_word() {
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()));
        let (out, t) = fm(
            &links,
            "type: Class\ntitle: Harbour default soundcheck\naliases: [Secret Thing notes]\ntags: [soundcheck, AI]\nis-a: ['[[Secret Thing]]', '[[Open Page]]']\nrelated-to: ['[[Hush]]', 'urn:ngm:class:secret-thing', 'Secret Thing']\nsummary: 'Read beside Hush and [[Secret Thing]]; cites urn:ngm:class:secret-thing.'\nkeywords: [anchor, Secret Thing, '[[Secret Thing]]']\nparent-note: '[[Private Note]]'\n",
        );
        assert_eq!(out["title"].as_str(), Some("Harbour default soundcheck"));
        assert_eq!(out["aliases"][0].as_str(), Some("Secret Thing notes"));
        assert_eq!(out["tags"][0].as_str(), Some("soundcheck"));
        assert_eq!(out["tags"][1].as_str(), Some("AI"));
        assert_eq!(out["is-a"].as_sequence().unwrap().len(), 1);
        assert_eq!(out["is-a"][0].as_str(), Some("[[Open Page]]"));
        assert!(out.get("related-to").is_none(), "{out:?}");
        assert_eq!(
            out["summary"].as_str(),
            Some("Read beside Hush and (private link); cites (private link).")
        );
        let keywords: Vec<&str> = out["keywords"]
            .as_sequence()
            .unwrap()
            .iter()
            .filter_map(serde_norway::Value::as_str)
            .collect();
        assert_eq!(keywords, ["anchor", "Secret Thing"]);
        assert!(out.get("parent-note").is_none());
        assert_eq!(t.frontmatter_keys_removed, 2);
    }

    #[test]
    fn a_private_definition_is_withheld_whole() {
        let links = PrivateLinks::new_with(&[&knowledge()], Some(&v3()));
        let (out, _) = fm(
            &links,
            "defines-as:\n- '[[Open Page]]'\n- { some: related-to, filler: '[[Secret Thing]]' }\nis-a: ['[[Open Page]]']\n",
        );
        assert!(out.get("defines-as").is_none(), "{out:?}");
        assert_eq!(out["is-a"][0].as_str(), Some("[[Open Page]]"));
    }

    #[test]
    fn an_untouched_frontmatter_is_unchanged() {
        let links = PrivateLinks::new_with(&[&knowledge()], Some(&v3()));
        let text = "type: Class\nis-a: ['[[Open Page]]', '[[Nowhere]]']\nsummary: plain words, Secret Thing included\n";
        let (out, t) = fm(&links, text);
        let original: serde_norway::Value = serde_norway::from_str(text).unwrap();
        assert_eq!(out, original);
        assert!(!t.changed());
    }

    #[test]
    fn vocabulary_3_sources_statements_and_supersessions_drop_private_entries_whole() {
        let w = vault(
            VaultKind::Working,
            &[
                (
                    "Hush Note",
                    "---\ntype: Note\nvisibility: shared\npage_resource: urn:visionflow:page:aaa111\n---\nx\n",
                ),
                (
                    "Open",
                    "---\ntype: Note\nvisibility: public\npage_resource: urn:visionflow:page:bbb222\n---\nx\n",
                ),
            ],
        );
        let links = PrivateLinks::new_with(&[&knowledge(), &w], Some(&v3()));
        let (out, t) = fm(
            &links,
            "sources:\n- { id: a, resource: urn:visionflow:page:aaa111, locator: 'p. 4 of Hush Note' }\n- { id: b, resource: 'urn:visionflow:page:bbb222', locator: 'the Hush Note review' }\n- { id: c, resource: urn:visionflow:page:ccc333 }\n- { id: d, resource: '[[Secret Thing]]' }\nstatements:\n- { key: related-to, value: '[[Secret Thing]]' }\n- { key: related-to, value: '[[Open Page]]', sources: [a, b] }\nsupersedes:\n- { resource: '[[Secret Thing]]', reason: renamed }\n- { resource: '[[Open Page]]', reason: renamed }\n",
        );
        let ids: Vec<&str> = out["sources"]
            .as_sequence()
            .unwrap()
            .iter()
            .filter_map(|e| e["id"].as_str())
            .collect();
        assert_eq!(ids, ["b"]);
        assert_eq!(
            out["sources"][0]["locator"].as_str(),
            Some("the Hush Note review"),
            "free text is kept"
        );
        assert_eq!(out["statements"].as_sequence().unwrap().len(), 1);
        assert_eq!(out["statements"][0]["sources"][0].as_str(), Some("b"));
        assert_eq!(
            out["statements"][0]["sources"].as_sequence().unwrap().len(),
            1
        );
        assert_eq!(out["supersedes"].as_sequence().unwrap().len(), 1);
        assert_eq!(t.frontmatter_entries_removed, 5);
    }

    #[test]
    fn clean_page_cleans_both_halves() {
        let links = PrivateLinks::new_with(&[&knowledge(), &working()], Some(&v3()));
        let page = Page::parse(
            "/v/Open Page.md",
            "Open Page.md",
            "Open Page",
            "---\ntype: Class\npublic: true\nis-a: ['[[Secret Thing]]']\n---\nNames Secret Thing; links [[Secret Thing]].\n",
        )
        .unwrap();
        let mut t = Tally::default();
        let clean = links.clean_page(VaultKind::Knowledge, &page, &mut t);
        assert!(clean.frontmatter.get("is-a").is_none());
        assert_eq!(clean.body, "Names Secret Thing; links (private link).\n");
        assert_eq!(clean.id, page.id);
    }

    // ----------------------------------------------------- the identities

    #[test]
    fn a_private_iri_a_public_page_also_holds_is_public() {
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Shared",
                    "---\ntype: Class\npublic: true\nresource: urn:ngm:class:shared\n---\nx\n",
                ),
                (
                    "Twin",
                    "---\ntype: Class\npublic: false\nresource: urn:ngm:class:shared\n---\nx\n",
                ),
            ],
        );
        let links = PrivateLinks::new(&[&k]);
        assert!(!links.private_iri("urn:ngm:class:shared"));
    }

    #[test]
    fn private_names_are_every_identifier_a_public_page_does_not_also_carry() {
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Tidewell Index",
                    "---\ntype: Class\npublic: true\naliases: [Book]\n---\nx\n",
                ),
                (
                    "Tidewell",
                    "---\ntype: Class\npublic: false\ntitle: Tide Well\nlabel: The Well\nslug: well-of-tides\naliases: [Tidewell Index, QL, Book, Quantum Tidewell]\nalias: Welly\nresource: urn:ngm:class:tw\n---\nx\n",
                ),
            ],
        );
        let names = PrivateLinks::new(&[&k]).private_names();
        let mut found: Vec<(&str, bool)> = names
            .names
            .iter()
            .map(|n| (n.name.as_str(), n.common))
            .collect();
        found.sort_unstable();
        assert_eq!(
            found,
            [
                ("QL", true),
                ("Quantum Tidewell", false),
                ("The Well", false),
                ("Tide Well", false),
                ("Tidewell", false),
                ("Welly", false),
                ("well-of-tides", false),
            ]
        );
        assert!(names
            .names
            .iter()
            .all(|n| n.pages.iter().eq(["urn:ngm:class:tw"])));
    }
}
