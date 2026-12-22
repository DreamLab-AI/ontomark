//! `PRIVATE_NAME_IN_PUBLIC_TEXT`: tell an author that a public page's free
//! text names a page that is not public.
//!
//! The build never rewrites free text (`build::redact`): a private page's name
//! written as plain words in a public page is the author's prose and is
//! published as written. Masking it was tried and withdrawn (ADR-OM-014, 21
//! December 2026): a mask reveals the name by its shape and position, rewrites
//! public titles and tags, and never catches every spelling. What the author
//! needs instead is to be told, so they can decide; this module finds each
//! place. `validate` warns about each, and `gate` fails ([`check`]) unless the
//! corpus allows that exact name (`check::allowed_names`). `build` runs the
//! same check and writes nothing when it fails.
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
//! the page does: its own title, aliases and tags, the target and the shown
//! text of every link that is left, code, and its path, which is in its
//! published address.
//!
//! # What does not count
//!
//! The rule is a baseline, not a guarantee. It does not catch another letter
//! case, a plural or other inflection, another spelling (hyphens, accents
//! written as separate characters), a name broken across two lines, or a name
//! shorter than [`MIN_NAME_LEN`]. Another letter case is counted separately and
//! reported as [`OTHER_CASE`], a warning.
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
use crate::input::page::{Page, Vault, VaultKind};
use crate::input::vocabulary::Vocabulary;

/// The warning's code.
pub const CODE: &str = "PRIVATE_NAME_IN_PUBLIC_TEXT";

/// The code of the warning that counts private names in another letter case.
pub const OTHER_CASE: &str = "PRIVATE_NAME_OTHER_CASE";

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
        Self::compile(names, false)
    }

    fn compile(names: &HashSet<String>, any_case: bool) -> Result<Self, regex::Error> {
        let mut sorted: Vec<&String> = names.iter().filter(|n| !n.is_empty()).collect();
        // Longest first, so a name is never matched by a shorter prefix of it.
        sorted.sort_by(|a, b| b.len().cmp(&a.len()).then_with(|| a.cmp(b)));
        if sorted.is_empty() {
            return Ok(Self { pattern: None });
        }
        let alternation: Vec<String> = sorted.iter().map(|n| regex::escape(n)).collect();
        let pattern = regex::RegexBuilder::new(&alternation.join("|"))
            .size_limit(64 << 20)
            .case_insensitive(any_case)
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
    let path = page.rel_path.to_string_lossy().replace('\\', "/");
    for (line, text) in public_texts(page, vault, links) {
        for name in matcher.find(&text) {
            out.push(Mention {
                page: page.id.clone(),
                path: path.clone(),
                line,
                name,
            });
        }
    }
}

/// Every piece of free text a public page publishes, with its source line,
/// after the build's reference rule has run.
fn public_texts(page: &Page, vault: &Vault, links: &PrivateLinks) -> Vec<(usize, String)> {
    let clean = links.clean_page(vault.kind, page, &mut Tally::default());
    let mut out = Vec::new();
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
        out.extend(
            texts
                .into_iter()
                .filter(|t| !is_identifier(t))
                .map(|t| (line, open_links(t))),
        );
    }
    // Body: the cleaning keeps every line, so line `i` of the cleaned body is
    // line `i` of the source body.
    out.extend(
        clean
            .body
            .lines()
            .enumerate()
            .map(|(i, line)| (page.body_line + i, open_links(line))),
    );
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
    out.extend(parts.into_iter().map(|p| (1, p)));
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

/// `text` with the punctuation of every wikilink blanked, so its target and
/// its shown text are read as two texts. The links that are left after
/// cleaning point at public pages or at nothing, and both parts are published.
fn open_links(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(open) = rest.find("[[") {
        let Some(close) = rest[open..].find("]]") else {
            break;
        };
        out.push_str(&rest[..open]);
        out.push('\n');
        out.push_str(&rest[open + 2..open + close].replace('|', "\n"));
        out.push('\n');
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

/// The check as `gate` and `build` run it: over the public text of `checked`,
/// with the allow list of the corpus at `repo_root`, and with every vault the
/// layout places there read for its private names, whatever was selected.
///
/// # Errors
/// An allow list or a vault that is there and cannot be read.
pub fn check_corpus(
    repo_root: &std::path::Path,
    profile: &crate::profile::Profile,
    vocab: &Vocabulary,
    checked: &[&Vault],
) -> anyhow::Result<(BTreeMap<&'static str, NameCheck>, BlockedNames)> {
    let allowed = crate::check::allowed_names::AllowedNames::discover(repo_root)?;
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
    Ok(check(checked, &all, Some(vocab), &allowed)?)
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

/// Mentions in a letter case that is no private name's own.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
pub struct OtherCase {
    /// Mentions.
    pub mentions: usize,
    /// Distinct names, letter case ignored.
    pub names: usize,
    /// Public pages with one.
    pub pages: usize,
}

/// One vault's result. It holds counts only, so it can be printed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct NameCheck {
    /// The unlisted names in this vault's public text. Not empty: the gate
    /// fails.
    pub blocked_names: Vec<NameCount>,
    /// The public pages that hold them, most mentions first.
    pub blocked_pages: Vec<PageCount>,
    /// Distinct allowed names in this vault's public text.
    pub allowed_names: usize,
    /// Their mentions.
    pub allowed_mentions: usize,
    /// Entries of the allow list, by number, that name no private page's title
    /// or alias as this check reads them.
    pub unused_entries: Vec<usize>,
    /// Mentions in another letter case, their names and their pages: a warning.
    pub other_case: OtherCase,
}

/// The names behind the numbers of a [`NameCheck`]. For a local terminal only.
#[derive(Debug, Clone, Default)]
pub struct BlockedNames {
    /// Every mention of an unlisted name, by vault role.
    pub mentions: BTreeMap<&'static str, Vec<Mention>>,
    /// Each unlisted name's number.
    pub index: BTreeMap<String, usize>,
}

/// Look for private names in the public text of `checked`. `all` is every
/// vault of the corpus: a name is private or public by all of them.
///
/// # Errors
/// The names did not compile into one pattern.
pub fn check(
    checked: &[&Vault],
    all: &[&Vault],
    vocab: Option<&Vocabulary>,
    allowed: &crate::check::allowed_names::AllowedNames,
) -> Result<(BTreeMap<&'static str, NameCheck>, BlockedNames), regex::Error> {
    let links = PrivateLinks::new_with(all, vocab);
    let names = links.private_names(MIN_NAME_LEN);
    let matcher = Matcher::new(&names)?;
    let any_case = Matcher::compile(&names, true)?;
    let listed: HashSet<&str> = allowed.allowed.iter().map(|e| e.name.as_str()).collect();
    let unused: Vec<usize> = (1..)
        .zip(&allowed.allowed)
        .filter(|(_, e)| !names.contains(&e.name))
        .map(|(i, _)| i)
        .collect();

    let mut checks = BTreeMap::new();
    let mut blocked = BlockedNames::default();
    let mut totals: BTreeMap<String, usize> = BTreeMap::new();
    for vault in checked {
        let role = vault.kind.role_name();
        let (permitted, unlisted): (Vec<Mention>, Vec<Mention>) =
            mentions(vault, &links, vocab, &matcher)
                .into_iter()
                .partition(|m| listed.contains(m.name.as_str()));
        for m in &unlisted {
            *totals.entry(m.name.clone()).or_default() += 1;
        }
        checks.insert(
            role,
            NameCheck {
                allowed_names: permitted
                    .iter()
                    .map(|m| m.name.as_str())
                    .collect::<HashSet<_>>()
                    .len(),
                allowed_mentions: permitted.len(),
                unused_entries: unused.clone(),
                other_case: other_case(vault, &links, vocab, &names, &any_case),
                ..NameCheck::default()
            },
        );
        blocked.mentions.insert(role, unlisted);
    }
    let mut order: Vec<(String, usize)> = totals.into_iter().collect();
    order.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    blocked.index = order
        .into_iter()
        .enumerate()
        .map(|(i, (name, _))| (name, i + 1))
        .collect();
    for (role, found) in &blocked.mentions {
        let Some(result) = checks.get_mut(role) else {
            continue;
        };
        let mut by_name: BTreeMap<usize, (usize, HashSet<&str>)> = BTreeMap::new();
        let mut by_page: BTreeMap<&str, usize> = BTreeMap::new();
        for m in found {
            let entry = by_name.entry(blocked.index[&m.name]).or_default();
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
                path: any_case.find(path).is_empty().then(|| path.to_owned()),
                mentions,
            })
            .collect();
    }
    Ok((checks, blocked))
}

/// Mentions of `names` in a letter case that is no name's own, with the number
/// of names and of public pages.
fn other_case(
    vault: &Vault,
    links: &PrivateLinks,
    vocab: Option<&Vocabulary>,
    names: &HashSet<String>,
    any_case: &Matcher,
) -> OtherCase {
    let found: Vec<Mention> = mentions(vault, links, vocab, any_case)
        .into_iter()
        .filter(|m| !names.contains(&m.name))
        .collect();
    let distinct: HashSet<String> = found.iter().map(|m| m.name.to_lowercase()).collect();
    let pages: HashSet<&str> = found.iter().map(|m| m.path.as_str()).collect();
    OtherCase {
        mentions: found.len(),
        names: distinct.len(),
        pages: pages.len(),
    }
}

/// The most pages one verdict line lists; the JSON verdict lists all.
const PAGES_SHOWN: usize = 20;

impl NameCheck {
    /// `true` when no unlisted name was found.
    #[must_use]
    pub fn passed(&self) -> bool {
        self.blocked_names.is_empty()
    }

    /// The verdict's text: counts and public paths, never a name.
    #[must_use]
    pub fn detail(&self) -> String {
        use crate::check::allowed_names::ALLOWED_FILE;
        let mut parts = Vec::new();
        if self.passed() {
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
                "warning: entry {} of {ALLOWED_FILE} is no private page's exact title or alias",
                entries.join(", ")
            ));
        }
        if let Some(text) = other_case_text(self.other_case) {
            parts.push(format!("warning: {OTHER_CASE}: {text}"));
        }
        parts.join("; ")
    }
}

fn other_case_text(found: OtherCase) -> Option<String> {
    let OtherCase {
        mentions,
        names,
        pages,
    } = found;
    (mentions > 0).then(|| {
        format!(
            "{mentions} mention(s) of {names} name(s) on {pages} page(s) are written in another \
             letter case and do not block"
        )
    })
}

/// `validate`'s warning for names in another letter case: one for the vault,
/// with counts only.
pub(crate) fn report_other_case(
    report: &mut crate::check::validate::Report,
    vault: &Vault,
    links: &PrivateLinks,
    vocab: &Vocabulary,
) -> Result<(), regex::Error> {
    let names = links.private_names(MIN_NAME_LEN);
    let any_case = Matcher::compile(&names, true)?;
    if let Some(text) = other_case_text(other_case(vault, links, Some(vocab), &names, &any_case)) {
        report.push(
            "",
            crate::check::validate::Severity::Warning,
            OTHER_CASE,
            text,
        );
    }
    Ok(())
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
                 plain words. They are published as written, and `ontomark gate` fails unless the \
                 corpus allows them; the names are withheld here because this output can be \
                 public. List them at a local terminal with \
                 `ontomark validate --show-private-names`"
            ),
        );
    }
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
