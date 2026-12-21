//! `PRIVATE_NAME_IN_PUBLIC_TEXT`: tell an author that a public page's free
//! text names a page that is not public.
//!
//! The build never rewrites free text (`build::redact`): a private page's name
//! written as plain words in a public page is the author's prose and is
//! published as written. Masking it was tried and withdrawn (ADR-OM-014, 21
//! December 2026): a mask reveals the name by its shape and position, rewrites
//! public titles and tags, and never catches every spelling. What the author
//! needs instead is to be told, so they can decide; this module finds each
//! place.
//!
//! # What counts
//!
//! A *name* is a private page's exact `title` or one of its `aliases`
//! ([`PrivateLinks::private_names`]): at least [`MIN_NAME_LEN`] characters,
//! never a slug or a page id, never a journal's date, never a vocabulary word,
//! and never a name a public page also carries (a public page's own name is
//! public by right). It matches case-sensitively as a whole word (the
//! characters either side are not letters, digits or `_`). Text is read after
//! the build's own reference rule has run, so a link to a private page, which
//! the build removes anyway, does not count; every other free-text string of
//! the page does, its own title, aliases and tags included.
//!
//! # Why the warning never prints the name
//!
//! A warning is output that can be published: `validate` runs in CI, the CI
//! logs of a public repository are public, and the build writes the count per
//! code into `api/validation-report.json`. Printing the private name there
//! would publish it, which is the very thing the warning exists to prevent. So
//! the message carries the public page, the line and a count only. The names
//! are available locally, and only on request, through
//! `ontomark validate --show-private-names` ([`mentions`]).

use std::collections::{BTreeMap, HashSet};

use serde::Serialize;

use crate::build::redact::{PrivateLinks, Tally};
use crate::input::page::{Page, Vault};
use crate::input::vocabulary::Vocabulary;

/// The warning's code.
pub const CODE: &str = "PRIVATE_NAME_IN_PUBLIC_TEXT";

/// The shortest name checked, in characters: a shorter private title (`AI`,
/// `Q3`) is an ordinary word far more often than it is a reference.
pub const MIN_NAME_LEN: usize = 4;

/// One private name found in a public page's free text. Carries the name, so
/// it is for local output only: see the module documentation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Mention {
    /// The public page's id.
    pub page: String,
    /// The public page's vault-relative path.
    pub path: String,
    /// The 1-based line of the source file.
    pub line: usize,
    /// The private name, exactly as found.
    pub name: String,
}

/// The names to look for, compiled once.
#[derive(Debug)]
pub struct Matcher {
    pattern: Option<regex::Regex>,
}

impl Matcher {
    /// A matcher over `names`.
    ///
    /// # Errors
    /// The alternation did not compile (a corpus with an extraordinary number
    /// of private names).
    pub fn new(names: &HashSet<String>) -> Result<Self, regex::Error> {
        let mut sorted: Vec<&String> = names.iter().filter(|n| !n.is_empty()).collect();
        // Longest first, so a name is never matched by a shorter prefix of it.
        sorted.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        if sorted.is_empty() {
            return Ok(Self { pattern: None });
        }
        let alternation: Vec<String> = sorted.iter().map(|n| regex::escape(n)).collect();
        let pattern = regex::RegexBuilder::new(&alternation.join("|"))
            .size_limit(64 << 20)
            .build()?;
        Ok(Self {
            pattern: Some(pattern),
        })
    }

    /// Every name occurring in `text` as a whole word.
    #[must_use]
    pub fn find(&self, text: &str) -> Vec<String> {
        let Some(re) = &self.pattern else {
            return Vec::new();
        };
        let word = |c: char| c.is_alphanumeric() || c == '_';
        let mut found = Vec::new();
        let mut pos = 0;
        while pos <= text.len() {
            let Some(m) = re.find_at(text, pos) else {
                break;
            };
            let before = text[..m.start()]
                .chars()
                .next_back()
                .is_none_or(|c| !word(c));
            let after = text[m.end()..].chars().next().is_none_or(|c| !word(c));
            if before && after {
                found.push(m.as_str().to_owned());
                pos = m.end();
            } else {
                // Not a whole word here: step one character so a name starting
                // later is still found.
                pos = m.start() + text[m.start()..].chars().next().map_or(1, char::len_utf8);
            }
        }
        found
    }
}

/// Every private name in the free text of every public page of `vault`, read
/// after the build's reference rule (`links`) has removed the references.
#[must_use]
pub fn mentions(
    vault: &Vault,
    links: &PrivateLinks,
    vocab: Option<&Vocabulary>,
    matcher: &Matcher,
) -> Vec<Mention> {
    let mut out = Vec::new();
    for page in &vault.pages {
        if !crate::check::v3::state::is_published_in(page, vault.kind, vocab) {
            continue;
        }
        page_mentions(page, vault, links, matcher, &mut out);
    }
    out
}

fn page_mentions(
    page: &Page,
    vault: &Vault,
    links: &PrivateLinks,
    matcher: &Matcher,
    out: &mut Vec<Mention>,
) {
    let clean = links.clean_page(vault.kind, page, &mut Tally::default());
    let path = page.rel_path.to_string_lossy().replace('\\', "/");
    let mention = |line: usize, name: String| Mention {
        page: page.id.clone(),
        path: path.clone(),
        line,
        name,
    };
    // Frontmatter: each top-level key's free-text strings, reported at the
    // key's line in the source.
    let key_lines = frontmatter_key_lines(&page.source);
    for (key, value) in &clean.frontmatter.map {
        let Some(key) = key.as_str() else { continue };
        if IDENTIFIER_KEYS.contains(&key) {
            continue;
        }
        let mut texts = Vec::new();
        strings(value, &mut texts);
        let line = key_lines.get(key).copied().unwrap_or(1);
        for text in texts.into_iter().filter(|t| !is_identifier(t)) {
            for name in matcher.find(&without_links(text)) {
                out.push(mention(line, name));
            }
        }
    }
    // Body: the cleaning keeps every line, so line `i` of the cleaned body is
    // line `i` of the source body.
    for (i, line) in clean.body.lines().enumerate() {
        for name in matcher.find(&without_links(line)) {
            out.push(mention(page.body_line + i, name));
        }
    }
    // The file name is the page's title when it has none of its own; a title
    // in the frontmatter was read above.
    if page.frontmatter.text("title").is_none() {
        for name in matcher.find(&page.title()) {
            out.push(mention(1, name));
        }
    }
}

/// Keys whose values are identifiers, not text.
const IDENTIFIER_KEYS: &[&str] = &["resource", "page_resource", "slug"];

/// A single IRI (`scheme:` and no white space) is an identifier, not text.
fn is_identifier(text: &str) -> bool {
    let t = text.trim();
    !t.contains(char::is_whitespace)
        && t.split_once(':').is_some_and(|(scheme, rest)| {
            !rest.is_empty()
                && scheme.len() >= 2
                && scheme
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
        })
}

/// `text` with every remaining wikilink blanked: after cleaning, each one is a
/// link to a public page (or to nothing), not free text.
fn without_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]") else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push(' ');
        rest = &rest[open + close + 2..];
    }
    out.push_str(rest);
    out
}

fn strings<'a>(value: &'a serde_norway::Value, out: &mut Vec<&'a str>) {
    use serde_norway::Value as Yaml;
    match value {
        Yaml::String(s) => out.push(s),
        Yaml::Sequence(items) => items.iter().for_each(|v| strings(v, out)),
        Yaml::Mapping(map) => map.values().for_each(|v| strings(v, out)),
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

/// The warnings for `mentions`, one per public page and line: the page, the
/// line and a count, never the name (see the module documentation).
pub(crate) fn report(report: &mut crate::check::validate::Report, mentions: &[Mention]) {
    let mut per_line: BTreeMap<(&str, usize), usize> = BTreeMap::new();
    for m in mentions {
        *per_line.entry((m.page.as_str(), m.line)).or_default() += 1;
    }
    for ((page, line), count) in per_line {
        report.push(
            page,
            crate::check::validate::Severity::Warning,
            CODE,
            format!(
                "line {line}: public text names {count} private page title(s) or alias(es) as \
                 plain words. They are published as written; the names are withheld here \
                 because this output can be public. List them on a local checkout with \
                 `ontomark validate --show-private-names`"
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::page::VaultKind;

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

    #[test]
    fn whole_words_case_sensitive_and_never_inside_a_longer_word() {
        let names: HashSet<String> = ["Tidewell", "Quantum Tidewell", "soundcheck"]
            .map(str::to_owned)
            .into();
        let m = Matcher::new(&names).unwrap();
        assert_eq!(
            m.find("A Quantum Tidewell, a Tidewell; Tidewells, tidewell, TIDEWELL, Tidewell_x, soundcheck-ready."),
            ["Quantum Tidewell", "Tidewell", "soundcheck"]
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
        let matcher = Matcher::new(&links.private_names(MIN_NAME_LEN)).unwrap();
        let found: Vec<(usize, String)> = mentions(&k, &links, None, &matcher)
            .into_iter()
            .map(|m| (m.line, m.name))
            .collect();
        assert_eq!(
            found,
            [
                (4, "soundcheck".to_owned()),
                (5, "soundcheck".to_owned()),
                (8, "soundcheck".to_owned()),
            ]
        );
    }

    #[test]
    fn the_warning_names_the_page_and_line_but_never_the_private_name() {
        let mut r = crate::check::validate::Report::default();
        report(
            &mut r,
            &[
                Mention {
                    page: "Open".into(),
                    path: "Open.md".into(),
                    line: 3,
                    name: "Secret Plan".into(),
                },
                Mention {
                    page: "Open".into(),
                    path: "Open.md".into(),
                    line: 3,
                    name: "Other Secret".into(),
                },
            ],
        );
        assert_eq!(r.issues.len(), 1);
        let text = r.issues[0].to_string();
        assert!(text.contains("PRIVATE_NAME_IN_PUBLIC_TEXT") && text.contains("line 3"));
        assert!(text.contains("names 2 private"), "{text}");
        assert!(!text.contains("Secret"), "{text}");
    }
}
