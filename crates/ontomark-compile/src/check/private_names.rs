//! `PRIVATE_NAME_IN_PUBLIC_TEXT`: find the names of pages that are not public
//! in what public pages publish.
//!
//! The build removes every *reference* to a private page (`build::redact`). A
//! private page's name written as plain words is the author's prose, and the
//! staged pages publish it as written. So `validate` warns about each place,
//! and `gate` and `build` refuse unless the corpus allows that name
//! ([`crate::check::allowed_names`]). In machine outputs the build also masks
//! what release 0.16.0 masked (`ir::projection`), as a second layer.
//!
//! # What is looked for
//!
//! Every identifier of every page that is not public
//! ([`PrivateLinks::private_names`]): its `title`, `aliases` (and `alias`),
//! `label`, file name, slug and IRIs. The pages are the corpus's private
//! pages, its journals (a date is not a name), its retired pages
//! (`ontology/retired-pages.yaml`), and every Markdown file the loader leaves
//! out: `templates/`, `bases/`, `assets/`, a profile's own excluded folders
//! and files ending `.MD`. A name a public page also carries, as any of the
//! same identifiers, is public by right and is not looked for.
//!
//! # Where
//!
//! In every string a public page publishes, after the build has removed its
//! references: its frontmatter, keys and identifiers included, its body, and
//! its path. The text is read as a reader sees it, not as Markdown source
//! (`check::published_text`): emphasis, entities, invisible characters, line
//! breaks, percent-encoding and `_` or `-` between words do not hide a name.
//! Last, a build reads back every file it is about to publish
//! ([`Checked::refuse_unexpected_in`]), so a name cannot reach a file by a way this
//! check does not know. A mention in another letter case excuses the exact name
//! there only in a slug or label the build makes from that very value.
//!
//! # What blocks and what warns
//!
//! * A name in its own letter case, as whole words, **blocks**.
//! * A name in another letter case **warns** ([`OTHER_CASE`]).
//! * A name that is also an ordinary word **warns** ([`COMMON_WORD`]): fewer
//!   than [`MIN_BLOCKING_LEN`] characters, no letter in it, a word of the
//!   vocabulary, a slug of one word, or a one-word name of a file that is no
//!   page (a template). Blocking on these would stop every build.
//!
//! Every warning is counted, and `ontomark validate --show-private-names`
//! lists each place.
//!
//! # What it cannot find
//!
//! A plural or other inflection, an abbreviation, a misspelling, a
//! translation, look-alike letters, a name with words between its words, or run
//! together, or split over two blocks or table cells, the name of a folder or
//! of an attachment, a name that is an ordinary word in another letter case (it
//! is not counted either), and a description that names nothing. A passed check does not prove that
//! public text says nothing about a private page.
//!
//! # Why nothing here prints a name
//!
//! Validation output can be public: a public repository's CI log is. So a
//! finding carries the public page, the line and a count, and a name is a
//! number. The names are printed at a local terminal only, on request.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::ops::Range;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};
use serde::Serialize;
use unicode_normalization::{char::canonical_combining_class, UnicodeNormalization};

use crate::build::redact::{PrivateLinks, Tally};
use crate::check::allowed_names::AllowedNames;
use crate::check::published_text::{
    fold, html_text, joiner, readings, unspaced, word_char, Folded, Kind, Readings,
};
use crate::input::page::{Page, Vault, VaultKind};
use crate::input::vocabulary::Vocabulary;

/// The code of a private name in public text.
pub const CODE: &str = "PRIVATE_NAME_IN_PUBLIC_TEXT";

/// The code of the warning that counts private names in another letter case.
pub const OTHER_CASE: &str = "PRIVATE_NAME_OTHER_CASE";

/// The code of the warning that counts private names that are ordinary words.
pub const COMMON_WORD: &str = "PRIVATE_NAME_COMMON_WORD";

/// The shortest name that blocks, in characters. A shorter one (`AI`, `Q3`) is
/// an ordinary word far more often than it is a private page's name, so it
/// warns.
pub const MIN_BLOCKING_LEN: usize = 4;

/// One name of one or more private pages. For local use only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrivateName {
    /// The name, as the first page that has it writes it.
    pub name: String,
    /// It is a slug (`quiet-lantern`), which is only found written that way.
    pub slug: bool,
    /// It is also an ordinary word: it warns and does not block.
    pub common: bool,
    /// The private pages that have it, as an allow list names them.
    pub pages: BTreeSet<String>,
    /// The form it is compared in.
    key: String,
}

/// Every private name of a corpus, and the names its public pages carry.
#[derive(Debug, Clone, Default)]
pub struct PrivateNames {
    /// The names.
    pub names: Vec<PrivateName>,
    public: HashSet<String>,
    public_slugs: HashSet<String>,
    controlled: HashSet<String>,
}

/// Gathers [`PrivateNames`] page by page.
#[derive(Debug)]
pub(crate) struct Collector<'a> {
    controlled: &'a HashSet<String>,
    /// By slug form and compared form: the name as written, its pages, and
    /// whether every page is a file that is no page.
    private: BTreeMap<(bool, String), (String, BTreeSet<String>, bool)>,
    public: HashSet<(bool, String)>,
}

/// `true` for a name written as a slug is: no white space, no upper-case
/// letter, and a hyphen or underscore in it.
fn slug_form(name: &str) -> bool {
    name.contains(['-', '_']) && !name.contains(|c: char| c.is_whitespace() || c.is_uppercase())
}

impl<'a> Collector<'a> {
    pub(crate) fn new(controlled: &'a HashSet<String>) -> Self {
        Self {
            controlled,
            private: BTreeMap::new(),
            public: HashSet::new(),
        }
    }

    fn key(name: &str) -> (bool, String) {
        let slug = slug_form(name);
        (slug, fold(name, !slug))
    }

    /// The names of a public page.
    pub(crate) fn public<'n>(&mut self, names: impl Iterator<Item = &'n str>, slug: &str) {
        self.public.extend(names.map(Self::key));
        self.public.insert((true, fold(slug, false)));
    }

    /// The names of the private page an allow list calls `page`. `unloaded`:
    /// the file is no page of the corpus.
    pub(crate) fn private<'n>(
        &mut self,
        page: &str,
        names: impl Iterator<Item = &'n str>,
        slug: &str,
        unloaded: bool,
    ) {
        let mut derived = false;
        let mut found: Vec<((bool, String), &str)> = Vec::new();
        for name in names.map(str::trim) {
            derived |= crate::input::slug::slugify(name) == slug;
            found.push((Self::key(name), name));
        }
        // A slug of one word that follows from a name is that name in lower
        // case, which is found and counted as another letter case.
        if slug.contains('-') || !derived {
            found.push(((true, fold(slug, false)), slug));
        }
        for (key, name) in found {
            if key.1.is_empty() || crate::input::page::journal_date(name).is_some() {
                continue;
            }
            let entry = self
                .private
                .entry(key)
                .or_insert_with(|| (name.to_owned(), BTreeSet::new(), true));
            entry.1.insert(page.to_owned());
            entry.2 &= unloaded;
        }
    }

    pub(crate) fn finish(self) -> PrivateNames {
        let names = self
            .private
            .into_iter()
            .filter(|(key, _)| !self.public.contains(key))
            .map(|((slug, key), (name, pages, unloaded))| {
                let one_word = !key.contains(if slug { '-' } else { ' ' });
                let common = key.chars().count() < MIN_BLOCKING_LEN
                    || !key.contains(char::is_alphabetic)
                    || self.controlled.contains(&name)
                    || self.controlled.contains(&key)
                    || (one_word && (slug || unloaded));
                PrivateName {
                    name,
                    slug,
                    common,
                    pages,
                    key,
                }
            })
            .collect();
        PrivateNames {
            names,
            public_slugs: self
                .public
                .iter()
                .flat_map(|(slug, key)| {
                    let made = crate::input::slug::slugify(key);
                    [Some(made), slug.then(|| key.clone())]
                })
                .flatten()
                .collect(),
            public: self
                .public
                .into_iter()
                .filter_map(|(slug, key)| (!slug).then_some(key))
                .collect(),
            controlled: self.controlled.clone(),
        }
    }
}

/// How a private name was found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Found {
    /// In its own letter case: it blocks unless the corpus allows it.
    Name,
    /// In another letter case: a warning.
    OtherCase,
    /// It is also an ordinary word: a warning.
    CommonWord,
}

/// One private name found in a public page. Carries the name, so it is for
/// local output only: see the module documentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mention {
    /// The public page's id.
    pub page: String,
    /// The public page's vault-relative path.
    pub path: String,
    /// The 1-based line of the source file.
    pub line: usize,
    /// The private name; in another letter case, as the text has it.
    pub name: String,
    /// How it was found.
    pub found: Found,
    /// The private pages that have the name, as an allow list names them.
    pub private_pages: Vec<String>,
    /// Position in [`PrivateNames::names`]; `None` for an IRI.
    #[serde(skip)]
    key: Option<usize>,
    /// The whole value or path part that has it; `None` in the body. The build
    /// makes slugs and a label from these, in letter cases of its own.
    #[serde(skip)]
    value: Option<String>,
}

/// One hit in one text.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
struct Hit {
    line: usize,
    /// Position in [`PrivateNames::names`].
    name: usize,
    found: Found,
    /// The text's own spelling, for another letter case.
    spelled: String,
}

/// The names to look for, compiled once.
#[derive(Debug)]
pub struct Matcher {
    names: PrivateNames,
    /// Over the lower-case form of every name that is not a slug.
    automaton: Option<AhoCorasick>,
    /// For each of its patterns, the names with that lower-case form.
    patterns: Vec<Vec<usize>>,
    /// Over the slugs.
    slugs: Option<AhoCorasick>,
    slug_patterns: Vec<usize>,
    /// Over the other grammatical number of every name that blocks
    /// ([`other_number`]), in lower case, for [`Matcher::named_in`].
    inflected: Option<AhoCorasick>,
    /// For each of its patterns, the form in the name's own letter case.
    inflected_forms: Vec<String>,
    /// Every name and its other number, in lower case.
    quoted: HashSet<String>,
}

/// The regular English plurals of `name`, and the singulars of which it could be
/// one: `s`, `es`, and `y` against `ies`, on its last word. An irregular plural
/// (`foci`), another ending (`-ing`) and other languages are not covered.
fn other_number(name: &str) -> Vec<String> {
    let mut out = vec![format!("{name}s"), format!("{name}es")];
    if let Some(stem) = name.strip_suffix('y') {
        out.push(format!("{stem}ies"));
    }
    let singulars = [
        name.strip_suffix("ies").map(|stem| format!("{stem}y")),
        name.strip_suffix("es").map(str::to_owned),
        name.strip_suffix('s').map(str::to_owned),
    ];
    // What is left of a very short word is no name.
    let long_enough = |n: &String| n.chars().count() >= MIN_BLOCKING_LEN;
    out.extend(singulars.into_iter().flatten().filter(long_enough));
    out
}

fn automaton(patterns: &[String]) -> Result<Option<AhoCorasick>, aho_corasick::BuildError> {
    if patterns.is_empty() {
        return Ok(None);
    }
    // Overlapping matches: a name inside a longer one is a name too.
    AhoCorasickBuilder::new()
        .match_kind(MatchKind::Standard)
        .build(patterns)
        .map(Some)
}

impl Matcher {
    /// A matcher over `names`.
    ///
    /// # Errors
    /// The automaton could not be built (a corpus with an extraordinary number
    /// of private names).
    pub fn new(names: PrivateNames) -> Result<Self, aho_corasick::BuildError> {
        let mut by_lower: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        let mut slugs = Vec::new();
        let mut slug_patterns = Vec::new();
        for (i, n) in names.names.iter().enumerate() {
            if n.slug {
                slugs.push(n.key.clone());
                slug_patterns.push(i);
            } else {
                by_lower.entry(n.key.to_lowercase()).or_default().push(i);
            }
        }
        let (keys, patterns): (Vec<String>, Vec<Vec<usize>>) = by_lower.into_iter().unzip();
        let inflected: Vec<String> = names
            .names
            .iter()
            .filter(|n| !n.common)
            .flat_map(|n| other_number(&n.key))
            .filter(|n| !names.public.contains(n))
            .collect();
        let quoted = names
            .names
            .iter()
            .flat_map(|n| {
                let other = other_number(&n.key).into_iter();
                other
                    .filter(|o| !names.public.contains(o))
                    .chain([n.key.clone()])
            })
            .map(|n| n.to_lowercase())
            .collect();
        let lower: Vec<String> = inflected.iter().map(|n| n.to_lowercase()).collect();
        Ok(Self {
            automaton: automaton(&keys)?,
            patterns,
            slugs: automaton(&slugs)?,
            slug_patterns,
            inflected: automaton(&lower)?,
            inflected_forms: inflected,
            quoted,
            names,
        })
    }

    /// The names it looks for.
    #[must_use]
    pub fn names(&self) -> &[PrivateName] {
        &self.names.names
    }

    /// Every hit in one reading, with its place in `text.text`.
    fn find(&self, text: &Folded, mut hit: impl FnMut(Hit, Range<usize>)) {
        let Some(automaton) = &self.automaton else {
            return;
        };
        for m in automaton.find_overlapping_iter(&text.lower) {
            // A match can start or end inside a character's lower-case form
            // only when the name does too; its bounds in the text are then
            // that character's.
            let (from, to) = (text.origin[m.start()], text.origin[m.end()]);
            let spelled = &text.text[from..to];
            if !stands_alone(&text.text, from, to) {
                continue;
            }
            let named = &self.patterns[m.pattern().as_usize()];
            let exact = named
                .iter()
                .find(|i| self.names.names[**i].key == spelled)
                .copied();
            let (name, found) = match exact {
                Some(i) if self.names.names[i].common => (i, Found::CommonWord),
                Some(i) => (i, Found::Name),
                // Spelled as a public page's own name.
                None if self.names.public.contains(spelled) => continue,
                None if self.names.names[named[0]].common => continue,
                None => (named[0], Found::OtherCase),
            };
            let found = Hit {
                line: text.line_of(from),
                name,
                found,
                spelled: spelled.to_owned(),
            };
            hit(found, from..to);
        }
    }

    fn find_slugs(&self, text: &Folded, mut hit: impl FnMut(Hit, Range<usize>)) {
        let Some(automaton) = &self.slugs else {
            return;
        };
        for m in automaton.find_overlapping_iter(&text.text) {
            // A slug inside a longer slug is another slug.
            let part = |mut around: Box<dyn Iterator<Item = char> + '_>| match around.next() {
                Some('-') => around.next().is_some_and(word_char),
                Some(c) => word_char(c),
                None => false,
            };
            if part(Box::new(text.text[..m.start()].chars().rev()))
                || part(Box::new(text.text[m.end()..].chars()))
            {
                continue;
            }
            let name = self.slug_patterns[m.pattern().as_usize()];
            let found = Hit {
                line: text.line_of(m.start()),
                name,
                found: if self.names.names[name].common {
                    Found::CommonWord
                } else {
                    Found::Name
                },
                spelled: text.text[m.range()].to_owned(),
            };
            hit(found, m.range());
        }
    }

    /// Every hit in the readings of one text. A place that several readings
    /// show is one hit.
    fn hits(&self, text: &Readings) -> Vec<Hit> {
        let count = |hits: Vec<Hit>| {
            let mut counts: BTreeMap<Hit, usize> = BTreeMap::new();
            for h in hits {
                *counts.entry(h).or_default() += 1;
            }
            counts
        };
        let mut all: BTreeMap<Hit, usize> = BTreeMap::new();
        for (i, reading) in text.names.iter().enumerate() {
            let mut hits = Vec::new();
            self.find(reading, |hit, _| hits.push(hit));
            let found = count(hits);
            if i < 2 {
                for (h, n) in found {
                    let have = all.entry(h).or_default();
                    *have = (*have).max(n);
                }
                continue;
            }
            // The site's own reading has no line of its own: only what it
            // shows beyond the others is added.
            for (h, n) in found {
                let have: usize = all
                    .iter()
                    .filter(|(o, _)| (o.name, o.found) == (h.name, h.found))
                    .map(|(_, n)| n)
                    .sum();
                if n > have {
                    all.insert(h, n - have);
                }
            }
        }
        let mut slugs = Vec::new();
        self.find_slugs(&text.slugs, |hit, _| slugs.push(hit));
        for (h, n) in count(slugs) {
            // `quiet-lantern` is a slug, and not also `Quiet Lantern` in
            // another letter case.
            let words = h.spelled.replace(['-', '_'], " ");
            for (o, have) in &mut all {
                if o.line == h.line && o.found == Found::OtherCase && o.spelled == words {
                    *have = have.saturating_sub(n);
                }
            }
            all.insert(h, n);
        }
        all.into_iter()
            .flat_map(|(h, n)| std::iter::repeat_n(h, n))
            .collect()
    }

    /// Where one reading, the one for `slugs` or one for names, has `name` in its
    /// own letter case.
    fn places(&self, name: usize, reading: &Folded, slugs: bool) -> Vec<Range<usize>> {
        let mut places = Vec::new();
        let hit = |hit: Hit, place| {
            if hit.name == name && hit.found == Found::Name {
                places.push(place);
            }
        };
        if slugs {
            self.find_slugs(reading, hit);
        } else {
            self.find(reading, hit);
        }
        places
    }

    /// `true` when `text` holds the other grammatical number of a private name,
    /// in the name's own letter case or, with `any_case`, in any.
    fn inflected_in(&self, text: &Folded, any_case: bool) -> bool {
        self.inflected.as_ref().is_some_and(|automaton| {
            automaton.find_overlapping_iter(&text.lower).any(|m| {
                let (from, to) = (text.origin[m.start()], text.origin[m.end()]);
                (any_case || self.inflected_forms[m.pattern().as_usize()] == text.text[from..to])
                    && stands_alone(&text.text, from, to)
            })
        })
    }

    /// `true` when `path` holds a private name or its other grammatical number,
    /// in any letter case.
    pub(crate) fn in_path(&self, path: &str) -> bool {
        self.any_in(path) || self.inflected_in(&readings(path, 1, Kind::Plain).names[0], true)
    }

    /// `true` when `text` holds any private name, in any letter case.
    fn any_in(&self, text: &str) -> bool {
        !self.hits(&readings(text, 1, Kind::Plain)).is_empty()
    }

    /// `true` when a message that is printed or published would name a private
    /// page: a name in its own letter case anywhere in it, or any private name,
    /// in any letter case, alone between back-quotes. A regular English plural
    /// of a name counts as the name, and so does the singular of one
    /// (`-s`, `-es`, `-y`/`-ies`).
    #[must_use]
    pub fn named_in(&self, message: &str) -> bool {
        let mut hits = Vec::new();
        let text = readings(message, 1, Kind::Plain);
        self.find(&text.names[0], |hit, _| hits.push(hit));
        self.find_slugs(&text.slugs, |hit, _| hits.push(hit));
        if hits.iter().any(|h| h.found == Found::Name) {
            return true;
        }
        if self.inflected_in(&text.names[0], false) || self.inflected_in(&text.slugs, false) {
            return true;
        }
        message.split('`').skip(1).step_by(2).any(|quoted| {
            let quoted = quoted
                .trim()
                .trim_start_matches("[[")
                .trim_end_matches("]]");
            let words = fold(quoted, true).to_lowercase();
            let slug = fold(quoted, false);
            !self.names.controlled.contains(quoted)
                && (self.quoted.contains(&words) || self.quoted.contains(&slug))
        })
    }
}

/// `true` when `text[from..to]` is a run of whole words. In a script that
/// writes no spaces between words, a neighbouring character says nothing, so
/// it does not count against a name.
fn stands_alone(text: &str, from: usize, to: usize) -> bool {
    let edge = |inside: Option<char>, outside: Option<char>| match (inside, outside) {
        (Some(i), Some(o)) => !word_char(i) || !word_char(o) || unspaced(i) || unspaced(o),
        _ => true,
    };
    let name = &text[from..to];
    edge(name.chars().next(), text[..from].chars().next_back())
        && edge(name.chars().next_back(), text[to..].chars().next())
}

/// Every private name in what every public page of `vault` publishes. With
/// `clean`, the pages are read after the build's reference rule (`links`) has
/// removed their references; without it, as an unredacted build stages them.
#[must_use]
pub fn mentions(
    vault: &Vault,
    links: &PrivateLinks,
    vocab: Option<&Vocabulary>,
    matcher: &Matcher,
    clean: bool,
) -> Vec<Mention> {
    let public: Vec<&Page> = vault
        .pages
        .iter()
        .filter(|p| crate::check::v3::state::is_published_in(p, vault.kind, vocab))
        .collect();
    in_parallel(&public, |page| {
        page_mentions(page, vault.kind, links, matcher, clean)
    })
}

/// `each` over `items` on every core, its results in order.
fn in_parallel<T: Sync, R: Send>(items: &[T], each: impl Fn(&T) -> Vec<R> + Sync) -> Vec<R> {
    let threads = std::thread::available_parallelism().map_or(1, usize::from);
    let chunk = items.len().div_ceil(threads).max(16);
    if items.len() <= chunk {
        return items.iter().flat_map(each).collect();
    }
    std::thread::scope(|scope| {
        let running: Vec<_> = items
            .chunks(chunk)
            .map(|part| scope.spawn(|| part.iter().flat_map(&each).collect::<Vec<R>>()))
            .collect();
        running
            .into_iter()
            .flat_map(|t| t.join().unwrap_or_else(|e| std::panic::resume_unwind(e)))
            .collect()
    })
}

fn page_mentions(
    page: &Page,
    kind: VaultKind,
    links: &PrivateLinks,
    matcher: &Matcher,
    clean: bool,
) -> Vec<Mention> {
    let path = page.rel_path.to_string_lossy().replace('\\', "/");
    let mut out = Vec::new();
    for piece in public_texts(page, kind, links, clean) {
        for hit in matcher.hits(&readings(&piece.text, piece.line, piece.kind)) {
            if (piece.identifier && hit.found == Found::OtherCase)
                || (hit.found == Found::CommonWord
                    && matcher.names.controlled.contains(piece.text.trim()))
            {
                continue;
            }
            let name = &matcher.names.names[hit.name];
            out.push(Mention {
                page: page.id.clone(),
                path: path.clone(),
                line: hit.line,
                name: match hit.found {
                    Found::OtherCase => hit.spelled,
                    _ => name.name.clone(),
                },
                found: hit.found,
                private_pages: name.pages.iter().cloned().collect(),
                key: Some(hit.name),
                value: (piece.kind != Kind::Markdown).then(|| piece.text.clone()),
            });
        }
        if piece.text.contains(':') {
            for iri in links.private_iris_in(&piece.text) {
                out.push(Mention {
                    page: page.id.clone(),
                    path: path.clone(),
                    line: piece.line,
                    name: iri.to_owned(),
                    found: Found::Name,
                    private_pages: Vec::new(),
                    key: None,
                    value: None,
                });
            }
        }
    }
    out
}

/// One text of a public page, with its source line.
struct Piece {
    text: String,
    line: usize,
    kind: Kind,
    /// The text is an identifier: only a name in its own letter case counts.
    identifier: bool,
}

/// Every string a public page publishes.
fn public_texts(page: &Page, kind: VaultKind, links: &PrivateLinks, clean: bool) -> Vec<Piece> {
    let cleaned;
    let published = if clean {
        cleaned = links.clean_page(kind, page, &mut Tally::default());
        &cleaned
    } else {
        page
    };
    let mut out = Vec::new();
    // Frontmatter: every string and every key, at its top-level key's line.
    let key_lines = frontmatter_key_lines(&page.source);
    for (key, value) in &published.frontmatter.map {
        let name = key.as_str().unwrap_or_default();
        let line = key_lines.get(name).copied().unwrap_or(1);
        let mut texts = vec![name];
        strings(value, &mut texts);
        out.extend(texts.into_iter().map(|text| Piece {
            text: text.to_owned(),
            line,
            kind: Kind::Value,
            identifier: IDENTIFIER_KEYS.contains(&name) || is_identifier(text),
        }));
    }
    // Cleaning keeps every line of a body, so line `i` of the cleaned body is
    // line `i` of the source body.
    out.push(Piece {
        text: published.body.clone(),
        line: page.body_line,
        kind: Kind::Markdown,
        identifier: false,
    });
    // The path is in the published address. A file name that repeats the title
    // was read above, with the title.
    let titled = page.frontmatter.text("title");
    let mut parts: Vec<String> = page
        .rel_path
        .with_extension("")
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    if parts.last().map(String::as_str) == titled.as_deref() {
        parts.pop();
    }
    out.extend(parts.into_iter().map(|text| Piece {
        text,
        line: 1,
        kind: Kind::Plain,
        identifier: false,
    }));
    out
}

/// Keys whose values are identifiers, not text.
const IDENTIFIER_KEYS: &[&str] = &["resource", "page_resource", "slug"];

/// A single URN or DID is an identifier, not text. (A tag such as
/// `topic:Name` is text, and so is a web address.)
fn is_identifier(text: &str) -> bool {
    let t = text.trim();
    !t.contains(char::is_whitespace)
        && t.split_once(':').is_some_and(|(scheme, _)| {
            scheme.eq_ignore_ascii_case("urn") || scheme.eq_ignore_ascii_case("did")
        })
}

fn strings<'a>(value: &'a serde_norway::Value, out: &mut Vec<&'a str>) {
    use serde_norway::Value as Yaml;
    match value {
        Yaml::String(s) => out.push(s),
        Yaml::Sequence(items) => items.iter().for_each(|v| strings(v, out)),
        Yaml::Mapping(map) => {
            for (k, v) in map {
                strings(k, out);
                strings(v, out);
            }
        }
        Yaml::Tagged(t) => strings(&t.value, out),
        _ => {}
    }
}

/// The 1-based source line of each top-level frontmatter key.
fn frontmatter_key_lines(source: &str) -> BTreeMap<String, usize> {
    let mut lines = BTreeMap::new();
    let mut inside = false;
    for (i, line) in source.lines().enumerate() {
        let trimmed = line.trim_end();
        if trimmed == "---" {
            if inside {
                break;
            }
            inside = true;
            continue;
        }
        if !inside || line.starts_with([' ', '\t', '-', '#']) {
            continue;
        }
        if let Some((key, _)) = line.split_once(':') {
            let key = key.trim().trim_matches(['\'', '"']);
            lines.entry(key.to_owned()).or_insert(i + 1);
        }
    }
    lines
}

/// The check as `gate` and `build` run it: over the public text of `checked`,
/// with the allow list and the retired pages of the corpus at `repo_root`, and
/// with every vault the layout places there read for its private names,
/// whatever was selected.
///
/// `redacted` is `false` for a build that keeps references to private pages:
/// its pages are then read with those references in them, and no result of it
/// passes ([`NameCheck::redaction_off`]).
///
/// # Errors
/// An allow list, a list of retired pages or a vault that is there and cannot
/// be read.
pub fn check_corpus(
    repo_root: &std::path::Path,
    profile: &crate::profile::Profile,
    vocab: &Vocabulary,
    checked: &[&Vault],
    redacted: bool,
) -> anyhow::Result<Checked> {
    let allowed = AllowedNames::discover(repo_root)?;
    let links = corpus_links(repo_root, profile, vocab, checked)?;
    Ok(check(checked, links, Some(vocab), &allowed, redacted)?)
}

/// The links of every vault the layout places at `repo_root`, and of the retired
/// pages.
fn corpus_links(
    repo_root: &std::path::Path,
    profile: &crate::profile::Profile,
    vocab: &Vocabulary,
    checked: &[&Vault],
) -> anyhow::Result<PrivateLinks> {
    let retired = crate::build::retired::Retired::discover(repo_root)?;
    let mut others = Vec::new();
    for kind in [VaultKind::Knowledge, VaultKind::Working] {
        if !checked.iter().any(|v| v.kind == kind) {
            others.extend(crate::build::publish::sibling_vault(
                repo_root,
                &profile.layout,
                kind,
            )?);
        }
    }
    let all: Vec<&Vault> = checked.iter().copied().chain(&others).collect();
    Ok(PrivateLinks::new_with(&all, Some(vocab))
        .with_profile(profile)
        .with_retired(&retired))
}

/// How often one unlisted name occurs.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NameCount {
    /// The name's number: 1 is the name with the most mentions in the checked
    /// vaults, and names with equal counts are in byte order. The number, never
    /// the name, is what is printed.
    pub index: usize,
    /// Mentions.
    pub mentions: usize,
    /// Public pages with a mention.
    pub pages: usize,
}

/// How many mentions of unlisted names one public page has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PageCount {
    /// The page's vault-relative path, or `None` when the path itself holds a
    /// private name.
    pub path: Option<String>,
    /// Mentions.
    pub mentions: usize,
}

/// Mentions that warn and do not block.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct WarnCount {
    /// Mentions.
    pub mentions: usize,
    /// Distinct names, letter case ignored.
    pub names: usize,
    /// Public pages with one.
    pub pages: usize,
}

impl WarnCount {
    fn of(mentions: &[Mention], found: Found) -> Self {
        let mut out = Self::default();
        let (mut names, mut pages) = (HashSet::new(), HashSet::new());
        for m in mentions.iter().filter(|m| m.found == found) {
            out.mentions += 1;
            names.insert(m.name.to_lowercase());
            pages.insert(m.path.as_str());
        }
        out.names = names.len();
        out.pages = pages.len();
        out
    }

    fn text(self, found: Found) -> Option<String> {
        let what = match found {
            Found::OtherCase => "are written in another letter case",
            _ => "are of names that are also ordinary words, or shorter than 4 characters,",
        };
        (self.mentions > 0).then(|| {
            format!(
                "{} mention(s) of {} name(s) on {} page(s) {what} and do not block; \
                 `ontomark validate --show-private-names` lists them",
                self.mentions, self.names, self.pages
            )
        })
    }
}

/// One vault's result. It holds counts only, so it can be printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NameCheck {
    /// The profile or the build keeps references to private pages, so nothing
    /// built this way may be published: the gate fails.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub redaction_off: bool,
    /// The unlisted names in this vault's public text. Not empty: the gate
    /// fails.
    pub blocked_names: Vec<NameCount>,
    /// The public pages that hold them, most mentions first.
    pub blocked_pages: Vec<PageCount>,
    /// Distinct allowed names in this vault's public text.
    pub allowed_names: usize,
    /// Their mentions.
    pub allowed_mentions: usize,
    /// Entries of the allow list, by number, whose page does not have that
    /// name.
    pub unused_entries: Vec<usize>,
    /// Mentions in another letter case: a warning.
    pub other_case: WarnCount,
    /// Mentions of names that are also ordinary words: a warning.
    pub common_word: WarnCount,
}

/// What the check found, with the names. The names are for a local terminal
/// only, so a debug print withholds them.
#[derive(Clone, Default)]
pub struct FoundNames {
    /// Every mention that no allow-list entry covers, by vault role, the
    /// warnings included.
    pub mentions: BTreeMap<&'static str, Vec<Mention>>,
    /// The number of each name that blocks.
    pub index: BTreeMap<String, usize>,
}

impl std::fmt::Debug for FoundNames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "FoundNames({} names, withheld)", self.index.len())
    }
}

/// Says whether a text that is about to be printed names a private page of the
/// corpus: of any vault, whichever is selected, or a retired one.
#[derive(Debug)]
pub struct Withholder {
    matcher: Matcher,
    links: PrivateLinks,
}

impl Withholder {
    /// Over the whole corpus at `repo_root`. `selected` are the vaults already
    /// loaded; any other the layout places there is read.
    ///
    /// # Errors
    /// A vault or a list of retired pages that is there and cannot be read.
    /// Nothing is then known of what a text names, so withhold all of it.
    pub fn load(
        repo_root: &std::path::Path,
        profile: &crate::profile::Profile,
        vocab: &Vocabulary,
        selected: &[&Vault],
    ) -> anyhow::Result<Self> {
        let links = corpus_links(repo_root, profile, vocab, selected)?;
        Ok(Self {
            matcher: Matcher::new(links.private_names())?,
            links,
        })
    }

    pub(crate) fn over(matcher: Matcher, links: PrivateLinks) -> Self {
        Self { matcher, links }
    }

    /// `true` when `text` names a private page, by a name
    /// ([`Matcher::named_in`]) or an IRI.
    #[must_use]
    pub fn names_private(&self, text: &str) -> bool {
        self.matcher.named_in(text) || !self.links.private_iris_in(text).is_empty()
    }

    /// Mark each finding of `report` whose message or path names a private page,
    /// so that redacted output withholds it.
    pub fn mark(&self, report: &mut crate::check::validate::Report) {
        for issue in &mut report.issues {
            issue.message_names_private |= self.names_private(&issue.message);
            issue.path_names_private |=
                self.names_private(&issue.path) || self.matcher.in_path(&issue.path);
        }
    }
}

/// The result of [`check_corpus`].
#[derive(Debug)]
pub struct Checked {
    /// Each checked vault's result, by role.
    pub checks: BTreeMap<&'static str, NameCheck>,
    /// The names behind the numbers.
    pub found: FoundNames,
    /// The allow list used, for the generation marker; `None` when the corpus
    /// has none.
    pub allow_list: Option<crate::build::generation::AllowListUsed>,
    /// The allowed names, as written.
    pub allowed: HashSet<String>,
    /// What a printed text must not quote.
    pub names: Withholder,
    /// Names a written file may hold: the allowed ones.
    permitted: HashSet<usize>,
    /// For a name reported in another letter case in a value or a path, those
    /// values, [`squeezed`]. A slug or a label made from one can have the name in
    /// its own letter case.
    recased: BTreeMap<usize, HashSet<String>>,
    /// The slugs of public pages, and those the build makes from their names for
    /// a link. Each is written, and can be the slug of a private page, or a
    /// lower-case title of one word.
    public_slugs: HashSet<String>,
}

/// The letters and digits of `text`, in lower case: the same for a value, its
/// slug and its title-cased form.
fn squeezed(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// `true` for a slug or squeezed value that can excuse a name. A name that
/// blocks has [`MIN_BLOCKING_LEN`] characters, so nothing shorter can hold one;
/// a title in a script a slug cannot keep makes an empty slug.
fn can_excuse(known: &str) -> bool {
    squeezed(known).chars().count() >= MIN_BLOCKING_LEN
}

/// Look for private names in the public text of `checked`; `links` holds every
/// vault of the corpus, because a name is private or public by all of them.
///
/// # Errors
/// The names did not compile into one automaton.
pub fn check(
    checked: &[&Vault],
    links: PrivateLinks,
    vocab: Option<&Vocabulary>,
    allowed: &AllowedNames,
    redacted: bool,
) -> Result<Checked, aho_corasick::BuildError> {
    let matcher = Matcher::new(links.private_names())?;
    // A name is allowed for a page; it is allowed in text when it is allowed
    // for every private page that has it.
    let entries: HashSet<((bool, String), &str)> = allowed
        .allowed
        .iter()
        .map(|e| (Collector::key(&e.name), e.page.as_str()))
        .collect();
    let covers = |n: &PrivateName| {
        n.pages
            .iter()
            .all(|p| entries.contains(&((n.slug, n.key.clone()), p.as_str())))
    };
    let permitted: HashSet<usize> = (0..)
        .zip(matcher.names())
        .filter(|(_, n)| covers(n))
        .map(|(i, _)| i)
        .collect();
    let unused: Vec<usize> = (1..)
        .zip(&allowed.allowed)
        .filter(|(_, e)| {
            let key = Collector::key(&e.name);
            !matcher
                .names()
                .iter()
                .any(|n| (n.slug, &n.key) == (key.0, &key.1) && n.pages.contains(&e.page))
        })
        .map(|(i, _)| i)
        .collect();

    let mut checks = BTreeMap::new();
    let mut found = FoundNames::default();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    let mut recased: BTreeMap<usize, HashSet<String>> = BTreeMap::new();
    for vault in checked {
        let role = vault.kind.role_name();
        let (allowed_here, rest): (Vec<Mention>, Vec<Mention>) =
            mentions(vault, &links, vocab, &matcher, redacted)
                .into_iter()
                .partition(|m| {
                    m.found != Found::OtherCase && m.key.is_some_and(|k| permitted.contains(&k))
                });
        for m in &rest {
            match m.found {
                Found::Name => *totals.entry(m.name.clone()).or_default() += 1,
                Found::OtherCase => {
                    if let (Some(name), Some(value)) = (m.key, &m.value) {
                        let value = squeezed(value);
                        if can_excuse(&value) {
                            recased.entry(name).or_default().insert(value);
                        }
                    }
                }
                Found::CommonWord => {}
            }
        }
        checks.insert(
            role,
            NameCheck {
                redaction_off: !redacted,
                allowed_names: allowed_here
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<HashSet<_>>()
                    .len(),
                allowed_mentions: allowed_here.len(),
                unused_entries: unused.clone(),
                other_case: WarnCount::of(&rest, Found::OtherCase),
                common_word: WarnCount::of(&rest, Found::CommonWord),
                ..NameCheck::default()
            },
        );
        found.mentions.insert(role, rest);
    }
    let mut order: Vec<(String, usize)> = totals.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    found.index = order
        .into_iter()
        .enumerate()
        .map(|(i, (name, _))| (name, i + 1))
        .collect();
    for (role, mentions) in &found.mentions {
        if let Some(result) = checks.get_mut(role) {
            count_blocked(result, mentions, &found.index, &matcher);
        }
    }
    Ok(Checked {
        checks,
        found,
        allow_list: allowed
            .sha256
            .clone()
            .map(|sha256| crate::build::generation::AllowListUsed {
                entries: allowed.allowed.len(),
                sha256,
            }),
        allowed: permitted
            .iter()
            .map(|i| matcher.names()[*i].name.clone())
            .collect(),
        public_slugs: matcher
            .names
            .public_slugs
            .iter()
            .filter(|slug| can_excuse(slug))
            .cloned()
            .collect(),
        names: Withholder { matcher, links },
        permitted,
        recased,
    })
}

fn count_blocked(
    result: &mut NameCheck,
    mentions: &[Mention],
    index: &BTreeMap<String, usize>,
    matcher: &Matcher,
) {
    let mut by_name: BTreeMap<usize, (usize, HashSet<&str>)> = BTreeMap::new();
    let mut by_page: BTreeMap<&str, usize> = BTreeMap::new();
    for m in mentions.iter().filter(|m| m.found == Found::Name) {
        let entry = by_name.entry(index[&m.name]).or_default();
        entry.0 += 1;
        entry.1.insert(&m.path);
        *by_page.entry(&m.path).or_default() += 1;
    }
    result.blocked_names = by_name
        .into_iter()
        .map(|(index, (mentions, pages))| NameCount {
            index,
            mentions,
            pages: pages.len(),
        })
        .collect();
    let mut pages: Vec<(&str, usize)> = by_page.into_iter().collect();
    pages.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));
    result.blocked_pages = pages
        .into_iter()
        .map(|(path, mentions)| PageCount {
            path: (!matcher.in_path(path)).then(|| path.to_owned()),
            mentions,
        })
        .collect();
}

/// The most pages one verdict line lists; the JSON verdict lists all.
const PAGES_SHOWN: usize = 20;

impl NameCheck {
    /// `true` when no unlisted name was found and references to private pages
    /// are removed.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.blocked_names.is_empty() && !self.redaction_off
    }

    /// The verdict's text: counts and public paths, never a name.
    #[must_use]
    pub fn detail(&self) -> String {
        use crate::check::allowed_names::ALLOWED_FILE;
        let mut parts = Vec::new();
        if self.redaction_off {
            parts.push(
                "REDACTION_OFF: references to private pages are kept (`redact_private_links` is \
                 false), so nothing built this way may be published"
                    .to_owned(),
            );
        }
        if self.blocked_names.is_empty() {
            parts.push("no unlisted private name in public text".to_owned());
        } else {
            let names: Vec<String> = self
                .blocked_names
                .iter()
                .map(|n| format!("name {}: {} on {} page(s)", n.index, n.mentions, n.pages))
                .collect();
            let mut pages: Vec<String> = self
                .blocked_pages
                .iter()
                .take(PAGES_SHOWN)
                .map(|p| {
                    let path = p.path.as_deref();
                    let path = path.unwrap_or("(a public page whose path holds a private name)");
                    format!("{path}: {}", p.mentions)
                })
                .collect();
            if self.blocked_pages.len() > PAGES_SHOWN {
                pages.push(format!(
                    "and {} more page(s), listed with --json",
                    self.blocked_pages.len() - PAGES_SHOWN
                ));
            }
            parts.push(format!(
                "{CODE}: public text holds {} private page name(s) that {ALLOWED_FILE} does not \
                 allow. By name: {}. By page: {}. To see the names, run `ontomark validate \
                 --vault all --show-private-names` at a local terminal",
                self.blocked_names.len(),
                names.join(", "),
                pages.join(", "),
            ));
        }
        if self.allowed_names > 0 {
            parts.push(format!(
                "{} allowed name(s), {} mention(s)",
                self.allowed_names, self.allowed_mentions
            ));
        }
        if !self.unused_entries.is_empty() {
            let entries: Vec<String> = self
                .unused_entries
                .iter()
                .map(ToString::to_string)
                .collect();
            parts.push(format!(
                "warning: entry {} of {ALLOWED_FILE} names no private page that has that name",
                entries.join(", ")
            ));
        }
        parts.extend(self.warnings().map(|text| format!("warning: {text}")));
        parts.join("; ")
    }

    fn warnings(&self) -> impl Iterator<Item = String> {
        [
            (OTHER_CASE, self.other_case.text(Found::OtherCase)),
            (COMMON_WORD, self.common_word.text(Found::CommonWord)),
        ]
        .into_iter()
        .filter_map(|(code, text)| Some(format!("{code}: {}", text?)))
    }
}

/// A private name in a file that was about to be published, though no page's
/// public text showed it. The text gives file names and counts; the names are
/// in [`Self::names`], for a local terminal only.
#[derive(Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "PRIVATE_NAME_IN_OUTPUT: {} private page name(s) in the written files that the check of the \
     pages did not find or allow; nothing is published. Files: {files}", names.len()
)]
pub struct PrivateNamesInOutput {
    /// The names found.
    pub names: BTreeSet<String>,
    files: String,
}

// Not derived: a debug print must not say the names.
impl std::fmt::Debug for PrivateNamesInOutput {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self}")
    }
}

/// The text of one written file, as pieces to read.
fn file_texts(path: &str, bytes: &[u8]) -> Vec<(String, Kind)> {
    let text = String::from_utf8_lossy(bytes);
    let kind = |s: &str| {
        if s.contains('\n') {
            Kind::Markdown
        } else {
            Kind::Value
        }
    };
    let extension = path.rsplit('.').next().unwrap_or_default();
    let json = match extension {
        "json" | "jsonld" => serde_json::from_str(&text).ok().map(|v| vec![v]),
        "jsonl" => text
            .lines()
            .filter(|l| !l.trim().is_empty())
            .map(|l| serde_json::from_str(l).ok())
            .collect(),
        _ => None,
    };
    if let Some(values) = json {
        let mut out = Vec::new();
        for value in &values {
            json_strings(value, &mut out);
        }
        return out
            .into_iter()
            .map(|s: &str| (s.to_owned(), kind(s)))
            .collect();
    }
    match extension {
        "md" => vec![(text.into_owned(), Kind::Markdown)],
        "ttl" => turtle_texts(&text)
            .into_iter()
            .map(|s| {
                let kind = kind(&s);
                (s, kind)
            })
            .collect(),
        _ => text.lines().map(|l| (l.to_owned(), Kind::Plain)).collect(),
    }
}

fn json_strings<'a>(value: &'a serde_json::Value, out: &mut Vec<&'a str>) {
    use serde_json::Value as Json;
    match value {
        Json::String(s) => out.push(s),
        Json::Array(items) => items.iter().for_each(|v| json_strings(v, out)),
        Json::Object(map) => {
            for (k, v) in map {
                out.push(k);
                json_strings(v, out);
            }
        }
        _ => {}
    }
}

/// The literals, IRIs, comments and other terms of a Turtle file, each as one
/// text with its escapes decoded, as [`json_strings`] gives those of JSON. An
/// unclosed literal or IRI runs to the end: no text is left out.
fn turtle_texts(text: &str) -> Vec<String> {
    /// The length of `rest` up to the unescaped `close`, and with it.
    fn until(rest: &str, close: &str) -> (usize, usize) {
        let mut escaped = false;
        for (i, c) in rest.char_indices() {
            if !escaped && rest[i..].starts_with(close) {
                return (i, i + close.len());
            }
            escaped = c == '\\' && !escaped;
        }
        (rest.len(), rest.len())
    }
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        if first.is_whitespace() {
            rest = &rest[first.len_utf8()..];
            continue;
        }
        let (open, close) = match first {
            '<' => ("<", ">"),
            '#' => ("#", "\n"),
            _ => ["\"\"\"", "\'\'\'", "\"", "\'"]
                .into_iter()
                .find(|quote| rest.starts_with(quote))
                .map_or(("", ""), |quote| (quote, quote)),
        };
        let inside = &rest[open.len()..];
        let (end, next) = if open.is_empty() {
            let end = inside
                .find(|c: char| c.is_whitespace() || matches!(c, '<' | '"' | '\''))
                .unwrap_or(inside.len());
            (end, end)
        } else {
            until(inside, close)
        };
        out.push(unescape_turtle(&inside[..end]));
        rest = &inside[next..];
    }
    out
}

/// Every text below `root`, once, with the first file that holds it: the same
/// prose is in several files. The parts of each path are texts too.
fn written_texts(root: &std::path::Path) -> anyhow::Result<Vec<(String, String, Kind)>> {
    let mut seen: HashSet<(String, Kind)> = HashSet::new();
    let mut texts: Vec<(String, String, Kind)> = Vec::new();
    for entry in walkdir::WalkDir::new(root).sort_by_file_name() {
        let entry = entry?;
        if !entry.file_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .strip_prefix(root)
            .unwrap_or(entry.path())
            .to_string_lossy()
            .replace('\\', "/");
        let bytes = std::fs::read(entry.path())?;
        let mut pieces = file_texts(&path, &bytes);
        pieces.extend(path.split('/').map(|p| (p.to_owned(), Kind::Plain)));
        for piece in pieces {
            if !piece.0.trim().is_empty() && !seen.contains(&piece) {
                texts.push((path.clone(), piece.0.clone(), piece.1));
                seen.insert(piece);
            }
        }
    }
    Ok(texts)
}

/// Turtle with the escapes of its strings and IRIs decoded.
fn unescape_turtle(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n' | 'r') => out.push('\n'),
            Some('t' | 'b' | 'f') => out.push(' '),
            Some(u @ ('u' | 'U')) => {
                let hex: String = chars.by_ref().take(if u == 'u' { 4 } else { 8 }).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// What [`Checked::parted`] puts at the edge of a slug. It ends a word, as any
/// character that is no letter or digit does, and is not punctuation, which
/// could make or end emphasis. No text has a use for it: it is a private one.
const SEPARATOR: char = '\u{e000}';

/// The scan warns when one text needs so many groups of edges. Each group is one
/// more reading of the text, and most texts need one for each excused name. In a
/// release build 200 readings of 300 KB take about ten seconds.
const SLOW_GROUPS: usize = 200;

/// How much of the slug at `place` a code in front of it takes, in bytes, with
/// the character that ends the code: `3a-` of `%3a-old-pier`, `58-` of
/// `&#58-old-pier`, `copy-` of `&copy-old-pier`. Without that character, what
/// stands behind could make the code another one. A slug holds no character that
/// begins a code.
fn coded(text: &str, place: &Range<usize>) -> usize {
    let (before, slug) = (&text[..place.start], &text[place.clone()]);
    let through = |code: usize| {
        let end = slug[code..].chars().next();
        code + end.map_or(0, char::len_utf8)
    };
    if before.ends_with('%') {
        let digits = slug.bytes().take(2).take_while(u8::is_ascii_hexdigit);
        return through(digits.count());
    }
    let Some(open) = ["&#", "&"].iter().find(|open| before.ends_with(**open)) else {
        return 0;
    };
    let source = format!("{open}{slug}");
    let read = html_text(&source);
    if read == source {
        // `&#x` begins a code that a digit would complete.
        let begun = *open == "&#" && slug.starts_with('x');
        return if begun { through(1) } else { 0 };
    }
    // One character is read for the code, and the rest as it is.
    let rest = read.chars().next().map_or(0, |c| read.len() - c.len_utf8());
    through(slug.len().saturating_sub(rest))
}

/// `text` with each of `places`, which are in order and apart, cut down to its
/// first and last letter and a `0` between them. What stands beside a place is
/// then read as it was: a hyphen, or a letter of a script written without
/// spaces, hides no name beside it, and a `0` there would. What a code in front
/// takes is kept too, and a `_` where the slug has what no mail address may have,
/// a part of more than 63 characters included: `<x@old_pier.md>` is text.
/// Each slug but the first has a number, so that two of them are not one label.
fn without(text: &str, places: &[Range<usize>]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    let mut numbers = HashMap::new();
    for place in places {
        out.push_str(&text[done..place.start]);
        let slug = &text[place.clone()];
        let mark = |c: char| canonical_combining_class(c) != 0;
        let first = slug
            .char_indices()
            .skip(1)
            .find(|(_, c)| !mark(*c))
            .map_or(slug.len(), |(at, _)| at);
        let last = slug.rfind(|c| !mark(c)).unwrap_or(0);
        let first = first.max(coded(text, place));
        out.push_str(&slug[..first]);
        out.push('0');
        let next = numbers.len();
        let number = *numbers.entry(slug).or_insert(next);
        if number > 0 {
            out.push_str(&number.to_string());
        }
        let inner = slug.get(first..last).unwrap_or_default();
        let long = |label: &str| label.len() > 63;
        if inner.contains(|c: char| c == '_' || !c.is_ascii()) || slug.split('.').any(long) {
            out.push_str("_0");
        }
        out.push_str(&slug[last..]);
        done = place.end;
    }
    out.push_str(&text[done..]);
    out
}

/// One character of the decomposed form of a character at `at`.
struct Part {
    c: char,
    at: Range<usize>,
    first: bool,
}

/// Where `apart` has a [`SEPARATOR`] that `whole` does not, as places in `whole`:
/// an empty one between two characters, that of a letter whose accent the
/// separator parts from it, or that of a space for which `apart` has the hyphens
/// it was read from, as it has beside a separator. `None` when they differ in
/// anything else.
fn separated(whole: &str, apart: &str) -> Option<Vec<Range<usize>>> {
    let mut apart = apart.nfd().peekable();
    let mut out = Vec::new();
    // A letter and its marks, which are compared in canonical order.
    let mut letter: Vec<Part> = Vec::new();
    for (at, c) in whole.char_indices() {
        let at = at..at + c.len_utf8();
        for (i, c) in c.nfd().enumerate() {
            if canonical_combining_class(c) == 0 {
                letter_separated(&mut letter, &mut apart, &mut out)?;
            }
            letter.push(Part {
                c,
                at: at.clone(),
                first: i == 0,
            });
        }
    }
    letter_separated(&mut letter, &mut apart, &mut out)?;
    for rest in apart {
        if rest != SEPARATOR {
            return None;
        }
        out.push(whole.len()..whole.len());
    }
    Some(out)
}

/// [`separated`] for one `letter` with its marks, which it empties.
fn letter_separated(
    letter: &mut Vec<Part>,
    apart: &mut std::iter::Peekable<impl Iterator<Item = char>>,
    out: &mut Vec<Range<usize>>,
) -> Option<()> {
    letter.sort_by_key(|part| canonical_combining_class(part.c));
    for (i, part) in letter.iter().enumerate() {
        while apart.next_if_eq(&SEPARATOR).is_some() {
            let behind = &letter[i..];
            // A character that has begun in front of the separator.
            let parted = behind
                .iter()
                .find(|p| !p.first && !behind.iter().any(|q| q.first && q.at == p.at));
            let start = behind.iter().map(|p| p.at.start).min()?;
            out.push(parted.map_or(start..start, |p| p.at.clone()));
        }
        if apart.next_if_eq(&part.c).is_some() {
            continue;
        }
        if part.c != ' ' || apart.next_if(|c| joiner(*c)).is_none() {
            return None;
        }
        while apart.next_if(|c| joiner(*c) || *c == SEPARATOR).is_some() {}
        out.push(part.at.clone());
    }
    letter.clear();
    Some(())
}

/// The part of `whole` that `apart` does not have, from the first difference to
/// the last. It is empty where `apart` only has more.
fn changed(whole: &str, apart: &str) -> Range<usize> {
    let (whole, apart) = (whole.as_bytes(), apart.as_bytes());
    let same = |(a, b): &(&u8, &u8)| a == b;
    let start = whole.iter().zip(apart).take_while(same).count();
    let rest = whole[start..].iter().rev().zip(apart[start..].iter().rev());
    start..whole.len() - rest.take_while(same).count()
}

impl Checked {
    /// The private names that block, in a written `text`, that nothing explains.
    /// An excuse is for one name in one place: what the build made from public
    /// text ([`Checked::known_places`]) is taken out, and the rest is read again.
    /// A name that lies across the edge of such a place is not excused by it.
    /// `slow` is called once, with the number of groups so far, when the text
    /// needs [`SLOW_GROUPS`] of them.
    fn unexpected(&self, text: &str, kind: Kind, slow: impl Fn(usize)) -> Vec<usize> {
        let groups = Cell::new(0);
        let one_more = || {
            groups.set(groups.get() + 1);
            if groups.get() == SLOW_GROUPS {
                slow(SLOW_GROUPS);
            }
        };
        let blocking = |text: &Readings| -> BTreeSet<usize> {
            let hits = self.names.matcher.hits(text);
            let hits = hits.into_iter().filter(|h| h.found == Found::Name);
            hits.map(|h| h.name).collect()
        };
        let whole = readings(text, 1, kind);
        blocking(&whole)
            .into_iter()
            .filter(|name| !self.permitted.contains(name))
            .filter(|name| {
                let places = self.known_places(*name, text);
                places.is_empty()
                    || blocking(&readings(&without(text, &places), 1, kind)).contains(name)
                    || self.crosses_an_edge(*name, (text, &whole), kind, &places, &one_more)
            })
            .collect()
    }

    /// `true` when `name` lies across the edge of one of `places` in `text`:
    /// `wharf pier` in `/wharf-pier-old-wharf pier`.
    fn crosses_an_edge(
        &self,
        name: usize,
        (text, whole): (&str, &Readings),
        kind: Kind,
        places: &[Range<usize>],
        one_more: &dyn Fn(),
    ) -> bool {
        // Nothing stands beside the whole text.
        if matches!(places, [place] if *place == (0..text.len())) {
            return false;
        }
        // It could not be told from the name's own.
        if self.names.matcher.names()[name].key.contains(SEPARATOR) {
            return true;
        }
        let edges: Vec<usize> = places.iter().flat_map(|p| [p.start, p.end]).collect();
        self.parted(name, (text, whole), kind, &edges, one_more)
    }

    /// `true` when a [`SEPARATOR`] at one of `edges` parts a `name` that a reading
    /// of `text` shows. A separator can also bring a match back, so to count
    /// them is not enough: where it stands in the reading decides, or, for one
    /// edge that changes more than that, whether a match reaches into the change.
    fn parted(
        &self,
        name: usize,
        (text, whole): (&str, &Readings),
        kind: Kind,
        edges: &[usize],
        one_more: &dyn Fn(),
    ) -> bool {
        one_more();
        let mut apart = String::with_capacity(text.len() + edges.len());
        let mut done = 0;
        for edge in edges {
            apart.push_str(&text[done..*edge]);
            apart.push(SEPARATOR);
            done = *edge;
        }
        apart.push_str(&text[done..]);
        let apart = readings(&apart, 1, kind);

        let mut unclear = false;
        let names = whole.names.iter().enumerate().map(|(i, reading)| {
            // A reading that shows the same as the one before it is left out.
            let last = &apart.names[apart.names.len() - 1];
            (reading, apart.names.get(i).unwrap_or(last), false)
        });
        for (whole, apart, slugs) in
            std::iter::once((&whole.slugs, &apart.slugs, true)).chain(names)
        {
            let found = self.names.matcher.places(name, whole, slugs);
            if found.is_empty() {
                continue;
            }
            let exact = separated(&whole.text, &apart.text);
            let clear = exact.is_some() || edges.len() == 1;
            let at = exact.unwrap_or_else(|| vec![changed(&whole.text, &apart.text)]);
            let parted = |m: &Range<usize>| {
                let next = at.partition_point(|at| at.end <= m.start);
                at.get(next).is_some_and(|at| at.start < m.end)
            };
            if found.iter().any(parted) {
                if clear {
                    return true;
                }
                unclear = true;
            }
        }
        // A separator changed more, as inside an end tag, which is then text, and
        // a match lies somewhere in between: fewer at a time.
        unclear && {
            let (first, second) = edges.split_at(edges.len() / 2);
            [first, second]
                .into_iter()
                .any(|edges| self.parted(name, (text, whole), kind, edges, one_more))
        }
    }

    /// Where the build wrote a public page's slug, or a public value in a letter
    /// case of its own, that holds `name` in `text`: the whole of a one-line
    /// text, or one part of an address in it.
    fn known_places(&self, name: usize, text: &str) -> Vec<Range<usize>> {
        let wanted = squeezed(&self.names.matcher.names()[name].key);
        let recased = self.recased.get(&name);
        let holds = |known: &str| can_excuse(known) && squeezed(known).contains(&wanted);
        let is_value = |t: &str| recased.is_some_and(|values| values.contains(&squeezed(t)));
        let is_slug = |t: &str| {
            !t.contains(|c: char| c.is_whitespace() || c.is_uppercase())
                && (self.public_slugs.contains(t) || is_value(t))
        };
        let stem = |t: &str| {
            [".md", ".json", ".html"]
                .iter()
                .find_map(|extension| t.strip_suffix(extension))
                .map(str::len)
        };
        if !text.contains('\n') {
            let whole = &text[..stem(text).unwrap_or(text.len())];
            if holds(whole) && (is_slug(whole) || is_value(whole)) {
                return std::iter::once(0..whole.len()).collect();
            }
        }
        let mut places = Vec::new();
        let mut from = 0;
        while from < text.len() {
            let len = text[from..]
                .find(|c: char| !(c.is_alphanumeric() || matches!(c, '-' | '_' | '.')))
                .unwrap_or(text.len() - from);
            let part = &text[from..from + len];
            // A full stop after an address ends the sentence.
            let part = part.trim_end_matches('.');
            let bare = stem(part);
            let part = &part[..bare.unwrap_or(part.len())];
            let mut before = text[..from].chars().rev();
            let in_address = match before.next() {
                Some('/') => true,
                // After a space or at the start, these begin a word.
                Some('#' | ':') => before.next().is_some_and(|c| !c.is_whitespace()),
                _ => bare.is_some(),
            };
            if in_address && holds(part) && is_slug(part) {
                places.push(from..from + part.len());
            }
            from += len;
            from += text[from..].chars().next().map_or(0, char::len_utf8);
        }
        places
    }

    /// The last check of a build: read every file below `root` back from disk,
    /// its path included, and refuse a private name that blocks and that the
    /// check of the pages did not report or allow.
    ///
    /// # Errors
    /// [`PrivateNamesInOutput`], or a file that cannot be read.
    pub fn refuse_unexpected_in(&self, root: &std::path::Path) -> anyhow::Result<()> {
        self.scan_files(root, |warning| eprintln!("ontomark: {warning}"))
    }

    fn scan_files(
        &self,
        root: &std::path::Path,
        warn: impl Fn(String) + Sync,
    ) -> anyhow::Result<()> {
        let shown = |path: &str| {
            if self.names.matcher.in_path(path) {
                "(a file whose path holds a private name)".to_owned()
            } else {
                path.to_owned()
            }
        };
        let texts = written_texts(root)?;
        let found: Vec<(String, String)> = in_parallel(&texts, |(path, text, kind)| {
            let names = self
                .unexpected(text, *kind, |groups| {
                    warn(format!(
                        "the last scan for private names is slow in {}: it has read one text \
                         there in {groups} groups of edges so far",
                        shown(path)
                    ));
                })
                .into_iter()
                .map(|name| self.names.matcher.names()[name].name.clone());
            let iris = if text.contains(':') {
                self.names.links.private_iris_in(text)
            } else {
                Vec::new()
            };
            names
                .chain(iris.into_iter().map(str::to_owned))
                .map(|name| (path.clone(), name))
                .collect()
        });
        if found.is_empty() {
            return Ok(());
        }
        let mut by_file: BTreeMap<String, usize> = BTreeMap::new();
        for (path, _) in &found {
            *by_file.entry(shown(path)).or_default() += 1;
        }
        let mut files: Vec<String> = by_file
            .iter()
            .take(PAGES_SHOWN)
            .map(|(path, n)| format!("{path}: {n}"))
            .collect();
        if by_file.len() > PAGES_SHOWN {
            files.push(format!("and {} more", by_file.len() - PAGES_SHOWN));
        }
        Err(PrivateNamesInOutput {
            names: found.into_iter().map(|(_, name)| name).collect(),
            files: files.join(", "),
        }
        .into())
    }
}

/// `validate`'s warnings: one per public page and line for the names that
/// block, and one for each kind that does not, with counts only.
pub(crate) fn report(report: &mut crate::check::validate::Report, mentions: &[Mention]) {
    use crate::check::validate::Severity;
    let mut per_line: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    for m in mentions.iter().filter(|m| m.found == Found::Name) {
        *per_line.entry((m.page.as_str(), m.line)).or_default() += 1;
    }
    for ((page, line), count) in per_line {
        report.push(
            page,
            Severity::Warning,
            CODE,
            format!(
                "line {line}: public text holds {count} name(s) of private pages as plain words. \
                 They are published as written, and `ontomark gate` fails unless the corpus \
                 allows them; the names are withheld here because this output can be public. \
                 List them at a local terminal with `ontomark validate --show-private-names`"
            ),
        );
    }
    for (found, code) in [
        (Found::OtherCase, OTHER_CASE),
        (Found::CommonWord, COMMON_WORD),
    ] {
        if let Some(text) = WarnCount::of(mentions, found).text(found) {
            report.push("", Severity::Warning, code, text);
        }
    }
}

#[cfg(test)]
mod crossing;

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn vault(kind: VaultKind, pages: &[(&str, &str)]) -> Vault {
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

    /// A matcher over private pages with these file names.
    fn matcher(private: &[&str], public: &[&str]) -> Matcher {
        let page = |name: &str, public: bool| {
            Page::parse(
                format!("/v/{name}.md"),
                format!("{name}.md"),
                name,
                &format!("---\ntype: Class\npublic: {public}\n---\nx\n"),
            )
            .unwrap()
        };
        let mut v = vault(VaultKind::Knowledge, &[]);
        v.pages.extend(private.iter().map(|n| page(n, false)));
        v.pages.extend(public.iter().map(|n| page(n, true)));
        Matcher::new(PrivateLinks::new(&[&v]).private_names()).unwrap()
    }

    fn found(m: &Matcher, text: &str) -> Vec<(Found, String)> {
        m.hits(&readings(text, 1, Kind::Markdown))
            .into_iter()
            .map(|h| (h.found, h.spelled))
            .collect()
    }

    #[test]
    fn whole_words_and_a_name_inside_a_longer_name_is_found_too() {
        let m = matcher(&["Tidewell", "Quantum Tidewell", "Soundcheck"], &[]);
        let exact = |text: &str| -> Vec<String> {
            found(&m, text)
                .into_iter()
                .filter(|(f, _)| *f == Found::Name)
                .map(|(_, s)| s)
                .collect()
        };
        assert_eq!(
            exact("A Quantum Tidewell; Tidewells, xTidewell."),
            ["Quantum Tidewell", "Tidewell"]
        );
        for text in [
            "Tidewell_x",
            "_Tidewell_",
            "Tidewell-ready",
            "Tidewell's",
            "(Tidewell)",
        ] {
            assert_eq!(exact(text), ["Tidewell"], "{text}");
        }
        assert_eq!(
            found(&m, "tidewell TIDEWELL"),
            [
                (Found::OtherCase, "TIDEWELL".to_owned()),
                (Found::OtherCase, "tidewell".to_owned())
            ]
        );
    }

    #[test]
    fn a_name_beside_a_script_without_spaces_is_found() {
        let m = matcher(&["Tidewell", "\u{6771}\u{4eac}\u{8a08}\u{753b}"], &[]);
        assert_eq!(found(&m, "\u{79c1}\u{306e}Tidewell\u{306f}").len(), 1);
        assert_eq!(
            found(&m, "\u{65b0}\u{6771}\u{4eac}\u{8a08}\u{753b}\u{306e}").len(),
            1
        );
        assert_eq!(found(&m, "\u{e9}Tidewell").len(), 0);
    }

    #[test]
    fn a_name_seen_in_several_readings_is_one_mention() {
        let m = matcher(&["Quiet Lantern"], &[]);
        assert_eq!(
            found(&m, "Quiet Lantern, **Quiet** Lantern, Quiet Lantern").len(),
            3
        );
        assert_eq!(found(&m, "[[quiet-lantern]] quiet-lantern").len(), 2);
    }

    #[test]
    fn a_public_pages_own_name_is_public_by_right_in_that_spelling() {
        let m = matcher(&["Tidewell", "Harbour"], &["tidewell"]);
        assert_eq!(found(&m, "tidewell"), []);
        assert_eq!(found(&m, "Tidewell").len(), 1);
    }

    #[test]
    fn a_message_that_quotes_a_name_is_known() {
        let m = matcher(&["Quiet Lantern", "Q3", "Desk"], &[]);
        for text in [
            "see Quiet Lantern",
            "at `quiet lantern`",
            "to `[[Q3]]`",
            "`Quiet-Lantern`",
        ] {
            assert!(m.named_in(text), "{text}");
        }
        for text in ["the Q3 plan", "a desk", "`lantern`"] {
            assert!(!m.named_in(text), "{text}");
        }
    }

    #[test]
    fn turtle_is_read_term_by_term() {
        let ttl = "@prefix x: <urn:x#> . # A note\nx:a x:b \"\"\"One \"two\"\nthree\"\"\"@en, \
                   \"a \\\"b\\\" \\u0051uay\", \'c # d\' ; x:c <urn:y/z> .\nx:q \"open quay";
        let texts = turtle_texts(ttl);
        for want in [
            "urn:x#",
            " A note",
            "One \"two\"\nthree",
            "a \"b\" Quay",
            "c # d",
            "urn:y/z",
            "x:q",
            "open quay",
        ] {
            assert!(texts.iter().any(|t| t == want), "{want}: {texts:?}");
        }
        assert_eq!(turtle_texts("<unclosed \u{e9}"), ["unclosed \u{e9}"]);
    }

    #[test]
    fn a_message_that_quotes_the_other_number_of_a_name_is_known() {
        let m = matcher(
            &[
                "Quiet Lantern",
                "Dim Bay",
                "Harbour City",
                "Salt Cellars",
                "Glass Box",
                "AI",
            ],
            &["Dim Bays"],
        );
        for text in [
            "see Quiet Lanterns",
            "the Quiet Lantern's",
            "the Quiet Lanterns' day",
            "quiet-lanterns",
            "`quiet lanterns`",
            "two Harbour Cities",
            "one Salt Cellar",
            "Glass Boxes",
            "`AIs`",
        ] {
            assert!(m.named_in(text), "{text}");
        }
        // Another ending, a public page's own name, and plain words.
        for text in ["Quiet Lanterning", "Dim Bays", "see quiet lanterns", "AIs"] {
            assert!(!m.named_in(text), "{text}");
        }
        assert!(m.in_path("notes/on quiet lanterns.md"));
        assert!(!m.in_path("notes/on lanterns.md"));
    }

    #[test]
    fn only_a_re_cased_value_is_expected_in_a_written_file() {
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Copper Wharf: a day",
                    "---\ntype: Class\npublic: true\n---\nThe Copper Wharf.\n",
                ),
                ("copper wharf", "---\ntype: Class\npublic: false\n---\nx\n"),
            ],
        );
        let links = PrivateLinks::new(&[&k]);
        let checked = check(&[&k], links, None, &AllowedNames::default(), true).unwrap();
        for (text, expected) in [
            ("https://x.org/page/copper-wharf-a-day.json", true),
            ("urn:x:copper-wharf-a-day", true),
            ("copper wharf", false),
            ("The copper wharf.", false),
            ("urn:x:copper-wharf-b", false),
        ] {
            let name = (0..checked.names.matcher.names().len())
                .find(|i| checked.names.matcher.names()[*i].name == "copper wharf")
                .unwrap();
            let excused = !checked.known_places(name, text).is_empty();
            assert_eq!(excused, expected, "{text}");
            assert_eq!(
                checked.unexpected(text, Kind::Value, |_| {}).is_empty(),
                expected
            );
        }
    }

    /// A corpus whose public pages are called what addresses are made of, with
    /// an alias that has no letter a slug can keep.
    fn common_addresses() -> Checked {
        let public = "---\ntype: Class\npublic: true\n---\nx\n";
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Class",
                    "---\ntype: Class\npublic: true\naliases: ['\u{706f}\u{53f0}']\n---\nx\n",
                ),
                ("http", public),
                ("Domain", public),
                ("Data", public),
                ("Pages", public),
                ("Nostr", public),
                ("Copperwharf", public),
                ("Quiet Lantern", "---\ntype: Class\npublic: false\n---\nx\n"),
            ],
        );
        let w = vault(
            VaultKind::Working,
            &[("copperwharf", "---\ntype: Note\npublic: false\n---\nx\n")],
        );
        let links = PrivateLinks::new(&[&k, &w]);
        check(&[&k], links, None, &AllowedNames::default(), true).unwrap()
    }

    #[test]
    fn a_staged_page_with_a_known_address_is_still_scanned() {
        let checked = common_addresses();
        assert!(checked.public_slugs.iter().all(|s| can_excuse(s)));
        assert!(!can_excuse("") && !can_excuse("-") && !can_excuse("api"));
        for body in [
            "The Quiet Lantern.",
            "urn:ngm:class:open-quay\n\nThe Quiet Lantern.",
            "[x](https://x.example/data/pages/copperwharf). The Quiet Lantern.",
            "a//b. The Quiet Lantern.",
            "urn:ngm:class:copperwharf and copperwharf",
            "https://x.example/quiet-lantern/copperwharf.md",
            // After a space these start a word, not a part of an address.
            "a #copperwharf b",
            "a ?copperwharf b",
            "a :copperwharf b",
            ":copperwharf",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join("note.md");
            std::fs::write(
                &file,
                format!("---\nresource: urn:ngm:class:a\n---\n{body}\n"),
            )
            .unwrap();
            assert!(checked.refuse_unexpected_in(dir.path()).is_err(), "{body}");
            std::fs::write(
                &file,
                "see urn:ngm:class:copperwharf and x/copperwharf.md\n",
            )
            .unwrap();
            checked.refuse_unexpected_in(dir.path()).unwrap();
        }
    }

    /// `:` and `#` begin a word, not a part of an address, after any space and
    /// at the very start of a text, front matter or not.
    #[test]
    fn a_colon_or_hash_needs_a_character_before_it_to_be_in_an_address() {
        let checked = common_addresses();
        let refused = |file: &str, text: &str| {
            let dir = tempfile::tempdir().unwrap();
            std::fs::write(dir.path().join(file), text).unwrap();
            checked.refuse_unexpected_in(dir.path()).is_err()
        };
        for mark in [':', '#'] {
            // The rule itself: after a character, the slug is in an address.
            assert!(
                !refused("a.md", &format!("x{mark}copperwharf b\n")),
                "{mark}"
            );
            for (file, text) in [
                ("a.md", format!("{mark}copperwharf b\n")),
                ("a.json", format!("[\"{mark}copperwharf b\"]")),
                ("a.md", format!("a\t{mark}copperwharf b\n")),
                ("a.md", format!("a\u{a0}{mark}copperwharf b\n")),
            ] {
                assert!(refused(file, &text), "{file}: {text:?}");
            }
        }
    }

    /// What the exception leaves alone. The public page has the tag
    /// `copper wharf`, so a slug or label made from that is excused for the
    /// private title `Copper Wharf`, and for nothing else.
    #[test]
    fn an_excuse_goes_no_further_than_what_the_build_made() {
        let private = "---\ntype: Class\npublic: false\n---\nx\n";
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Pages",
                    "---\ntype: Class\npublic: true\ntags: [copper wharf]\n---\nx\n",
                ),
                ("Copper Wharf", private),
                ("pages ledger", private),
                ("Quiet Lantern", private),
            ],
        );
        let links = PrivateLinks::new(&[&k]);
        let checked = check(&[&k], links, None, &AllowedNames::default(), true).unwrap();
        let refused = |path: &str, text: &str| {
            let dir = tempfile::tempdir().unwrap();
            let file = dir.path().join(path);
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, text).unwrap();
            checked.refuse_unexpected_in(dir.path()).is_err()
        };
        // The exception itself, and a text without a name.
        assert!(!refused("a.json", r#"["Copper Wharf"]"#));
        assert!(!refused("a.md", "x/pages/a.md\n"));
        for (why, path, text) in [
            (
                "a public slug that is only the first word of the name",
                "a.md",
                "see x/pages ledger\n",
            ),
            (
                "an address part in the name's own letter case: no slug",
                "a.md",
                "see x/Copper-Wharf\n",
            ),
            (
                "the tag was reported for the title, not for the private slug",
                "a.md",
                "see urn:x:copper-wharf\n",
            ),
            ("a file name", "Quiet Lantern.md", "x\n"),
            ("a folder name", "Quiet Lantern/a.md", "x\n"),
        ] {
            assert!(refused(path, text), "{why}: {path} {text}");
        }
    }

    /// The last scan is worth what it reads. A private name is put into every
    /// text of a real bundle, whose public pages are called what addresses are
    /// made of: the scan must find it in every one.
    #[test]
    #[cfg(feature = "whelk-el")]
    fn the_last_scan_reads_nearly_every_text_it_is_given() {
        let repo = tempfile::tempdir().unwrap();
        let write = |rel: &str, text: &str| {
            let path = repo.path().join(rel);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        };
        let vocabulary = "version: 1\nnamespace: \"urn:ngm:class:\"\ntypes:\n  Class: { owl: \"owl:Class\", required: [resource] }\nrelations:\n  is-a: { owl: \"rdfs:subClassOf\" }\n";
        write("ontology/vocabulary.yaml", vocabulary);
        for title in [
            "Api",
            "Class",
            "Copperwharf",
            "Data",
            "Domain",
            "Github",
            "Http",
            "Https",
            "Nostr",
            "Ontology",
            "Page",
            "Pages",
            "Publish",
            "W3",
            "Working",
        ] {
            let slug = title.to_lowercase();
            let parent = if title == "Class" {
                ""
            } else {
                "is-a: ['[[Class]]']\n"
            };
            let page = format!(
                "---\ntype: Class\ntitle: {title}\naliases: ['\u{706f}\u{53f0} {title}', '\u{706f}\u{53f0}']\npublic: true\nstatus: stable\nresource: urn:ngm:class:{slug}\n{parent}tags: [copper wharf]\n---\nSee [[Data]] and https://github.example/data/api.\n"
            );
            write(&format!("knowledge/{title}.md"), &page);
        }
        for title in ["Quiet Lantern", "Copper Wharf"] {
            let page = format!("---\ntype: Class\ntitle: {title}\npublic: false\nstatus: stable\nresource: urn:ngm:class:{}\n---\nx\n", crate::input::slug::slugify(title));
            write(&format!("knowledge/{title}.md"), &page);
        }
        let vocab = Vocabulary::from_yaml_str(vocabulary).unwrap();
        let out = repo.path().join("www");
        let options = crate::build::Options {
            vault_root: repo.path().join("knowledge"),
            out: out.clone(),
            repo_root: repo.path().to_path_buf(),
            with_markdown_mirror: true,
            with_working_publish: false,
            redact_private_links: None,
            private_names_local_preview: false,
            publish_out: None,
            generated_at: None,
            source: None,
            stale_after: None,
            scope: crate::build::Scope::Public,
            certificate_out: None,
        };
        crate::build::run(
            &options,
            &crate::profile::test_estate(),
            &vocab,
            &crate::whelk::WhelkEl,
        )
        .unwrap();

        let k = Vault::load(repo.path().join("knowledge"), VaultKind::Knowledge).unwrap();
        let links = PrivateLinks::new_with(&[&k], Some(&vocab));
        let checked = check(&[&k], links, Some(&vocab), &AllowedNames::default(), true).unwrap();
        assert!(
            !checked.recased.is_empty(),
            "the fixture has an excused name"
        );
        let texts = written_texts(&out).unwrap();
        let mut blind = Vec::new();
        for (path, text, kind) in &texts {
            for name in ["Quiet Lantern", "Copper Wharf"] {
                let found = checked.unexpected(&format!("{text} The {name}."), *kind, |_| {});
                let found = found
                    .iter()
                    .any(|n| checked.names.matcher.names()[*n].name == name);
                if !found {
                    blind.push((path, text, name));
                }
            }
        }
        assert!(
            texts.len() > 200,
            "{} texts are no real bundle",
            texts.len()
        );
        assert!(
            blind.is_empty(),
            "the last scan is blind to {} of {}: {blind:?}",
            blind.len(),
            texts.len() * 2
        );
    }

    #[test]
    fn a_public_pages_title_tags_and_prose_are_read_after_references_are_removed() {
        let k = vault(
            VaultKind::Knowledge,
            &[
                (
                    "Open",
                    "---\ntype: Class\npublic: true\ntitle: Harbour default soundcheck\ntags: [soundcheck]\nis-a: ['[[soundcheck]]']\n---\nThe soundcheck, see [[soundcheck]].\nAnd AI.\n",
                ),
                ("soundcheck", "---\ntype: Class\npublic: false\n---\nx\n"),
                ("AI", "---\ntype: Class\npublic: false\n---\nx\n"),
            ],
        );
        let links = PrivateLinks::new(&[&k]);
        let matcher = Matcher::new(links.private_names()).unwrap();
        let found: Vec<(usize, String, Found)> = mentions(&k, &links, None, &matcher, true)
            .into_iter()
            .map(|m| (m.line, m.name, m.found))
            .collect();
        assert_eq!(
            found,
            [
                (4, "soundcheck".to_owned(), Found::Name),
                (5, "soundcheck".to_owned(), Found::Name),
                (8, "soundcheck".to_owned(), Found::Name),
                (9, "AI".to_owned(), Found::CommonWord),
            ]
        );
    }

    #[test]
    fn the_warning_names_the_page_and_line_but_never_the_private_name() {
        let mention = |name: &str| Mention {
            page: "Open".into(),
            path: "Open.md".into(),
            line: 3,
            name: name.into(),
            found: Found::Name,
            private_pages: vec!["working/Secret".into()],
            key: None,
            value: None,
        };
        let mut r = crate::check::validate::Report::default();
        report(&mut r, &[mention("Secret Plan"), mention("Other Secret")]);
        assert_eq!(r.issues.len(), 1);
        let text = r.issues[0].to_string();
        assert!(text.contains("PRIVATE_NAME_IN_PUBLIC_TEXT") && text.contains("line 3"));
        assert!(text.contains("holds 2 name"), "{text}");
        assert!(!text.contains("Secret"), "{text}");
    }

    #[test]
    fn turtle_escapes_are_decoded() {
        assert_eq!(
            unescape_turtle(r#""Qu\u0069et\nx \"y\"""#),
            "\"Quiet\nx \"y\"\""
        );
    }
}
