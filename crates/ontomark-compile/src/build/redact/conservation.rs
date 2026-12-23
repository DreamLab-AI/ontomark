//! A property of the whole redactor: whatever is written around a reference
//! to a private page is published as written, byte for byte, and the
//! reference is gone. Bodies are generated from pieces of prose and Markdown
//! glued together by punctuation as well as by spaces.

use std::ops::Range;

use proptest::prelude::*;
use proptest::test_runner::RngSeed;

use super::{iri, PrivateLinks, Tally};
use crate::input::page::{Page, Vault, VaultKind};

const PRIVATE_IRI: &str = "urn:ngm:class:secret-thing";

fn links() -> PrivateLinks {
    let page = |id: &str, text: &str| {
        Page::parse(format!("/v/{id}.md"), format!("{id}.md"), id, text).unwrap()
    };
    let vault = Vault {
        root: "/v".into(),
        kind: VaultKind::Knowledge,
        pages: vec![
            page("Open Page", "---\ntype: Class\npublic: true\n---\nx\n"),
            page(
                "Secret Thing",
                "---\ntype: Class\npublic: false\nresource: urn:ngm:class:secret-thing\n---\nx\n",
            ),
        ],
        journals: Vec::new(),
        skipped: Vec::new(),
    };
    PrivateLinks::new(&[&vault]).with_site_origins(&["https://notes.example.org".to_owned()])
}

/// One piece of a body: text that must survive, or a reference (with the
/// text it holds that must survive, its label).
#[derive(Debug, Clone)]
enum Piece {
    /// Prose or public markup, published as written.
    Text(String),
    /// A reference, as `before` + `label` + `after`: only `label` survives.
    Reference(String, String, String),
    /// A private IRI or own-origin URL in prose: it goes to where its
    /// grammar ends ([`iri::url_end`]), whatever is written after it.
    Iri(String),
}

/// A capitalised word, so a lower-cased copy of it is a loss.
fn word() -> impl Strategy<Value = String> {
    (0_u32..1000).prop_map(|n| format!("Word{n}"))
}

fn glue() -> impl Strategy<Value = String> {
    prop::sample::select(vec![
        " ",
        " ",
        " ",
        "\n",
        "\n\n",
        ",",
        ".",
        ";",
        ":",
        "-",
        "_",
        "*",
        "**",
        "~~",
        "(",
        ")",
        "/",
        "!",
        "?",
        "'",
        "\"",
        "&",
        "&amp;",
        "\\*",
        "$",
        "$$",
        "\n$$\n",
        "`",
        "``",
        "%%",
        "|",
        "\n- ",
        "\n> ",
        "\n# ",
        "\n```\n",
        "\n| a | b |\n|---|---|\n| ",
        "<",
        ">",
        "[",
        "]",
        "<b>",
        "</b>",
        "<Word",
        "=",
        "#",
        "\u{e9}",
        "\u{2014}",
        "\n> [!note] ",
        "\t",
        "[w](Open%20Page.md)",
        "[[Open Page]]",
    ])
    .prop_map(str::to_owned)
}

fn reference() -> impl Strategy<Value = Piece> {
    let r = |a: &'static str, c: &'static str| {
        word().prop_map(move |w| Piece::Reference(a.to_owned(), w, c.to_owned()))
    };
    let bare = |s: &'static str| Just(Piece::Reference(s.to_owned(), String::new(), String::new()));
    prop_oneof![
        3 => bare("[[Secret Thing]]"),
        1 => bare("[[Secret Thing#Part]]"),
        1 => bare("![[Secret Thing]]"),
        1 => bare("![alt](Secret%20Thing.md)"),
        2 => r("[[Secret Thing|", "]]"),
        2 => r("[", "](Secret%20Thing.md)"),
        1 => r("[", "](https://notes.example.org:443/notes/Secret-Thing)"),
        2 => r("<a href=\"Secret%20Thing.md\">", "</a>"),
        2 => Just(Piece::Iri(PRIVATE_IRI.to_owned())),
        1 => Just(Piece::Iri("urn%3Angm%3Aclass%3Asecret-thing".to_owned())),
        1 => Just(Piece::Iri("https://notes.example.org/notes/Secret-Thing".to_owned())),
    ]
}

fn body() -> impl Strategy<Value = Vec<Piece>> {
    prop::collection::vec(
        prop_oneof![
            4 => word().prop_map(Piece::Text),
            5 => glue().prop_map(Piece::Text),
            3 => reference(),
        ],
        1..12,
    )
}

/// Where the IRI at `at` ends, as written or as any reader sees it. The site
/// deletes every `%%…%%` comment before it reads, and then a backslash escape
/// is the character it stands for. So in `iri\*word` and `iri%%x%%word` the word
/// is glued to the IRI and cannot be told from it, and in `iri\*%%x%%word` too.
fn iri_end(text: &str, at: &Range<usize>) -> usize {
    let url = text[at.clone()].starts_with("https");
    let comment = regex::Regex::new(r"%%[\s\S]*?%%").unwrap();
    let from_iri = &text[at.start..];
    let comments: Vec<Range<usize>> = comment.find_iter(from_iri).map(|m| m.range()).collect();
    let mut furthest = 0;
    for (deleted, unescaped) in [(false, false), (false, true), (true, false), (true, true)] {
        // Each character of this reading, and where its source ends.
        let mut read: Vec<(char, usize)> = from_iri
            .char_indices()
            .filter(|(i, _)| !deleted || !comments.iter().any(|c| c.contains(i)))
            .map(|(i, c)| (c, i + c.len_utf8()))
            .collect();
        if unescaped {
            let mut i = 0;
            while i + 1 < read.len() {
                if read[i].0 == '\\' && read[i + 1].0.is_ascii_punctuation() {
                    read.remove(i);
                }
                i += 1;
            }
        }
        let seen: String = read.iter().map(|(c, _)| c).collect();
        let end = iri::url_end(&seen, 0, at.len(), url);
        let last = seen[..end].chars().count() - 1;
        furthest = furthest.max(at.start + read[last].1);
    }
    furthest
}

/// Where the link address that opens with the `(` at `open` ends: CommonMark
/// lets it hold brackets, and parentheses in pairs, and no white space.
fn address_end(text: &str, open: usize) -> Option<usize> {
    let mut depth = 0_usize;
    for (i, c) in text[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' if depth == 1 => return Some(open + i + 1),
            ')' => depth -= 1,
            c if c.is_whitespace() => return None,
            _ => {}
        }
    }
    None
}

/// Where the `!` stands that makes a link written after `text` an embed, which
/// is removed whole. The site deletes the comments between the two before it
/// reads, so they are part of the embed.
fn embed_mark(text: &str) -> Option<usize> {
    let comments = regex::Regex::new(r"%%[\s\S]*?%%").unwrap();
    let mut end = text.len();
    for c in comments.find_iter(text).collect::<Vec<_>>().iter().rev() {
        if c.end() != end {
            break;
        }
        end = c.start();
    }
    text[..end].ends_with('!').then(|| end - 1)
}

/// The body, and the ranges of it that belong to its references.
fn render(pieces: &[Piece]) -> (String, Vec<Range<usize>>) {
    let mut text = String::new();
    let mut gone: Vec<Range<usize>> = Vec::new();
    let mut iris = Vec::new();
    let mut references: Vec<Range<usize>> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Text(t) => text.push_str(t),
            Piece::Reference(before, label, after) => {
                let at = text.len();
                let embed = embed_mark(&text).filter(|_| before.starts_with('['));
                text.push_str(before);
                if let Some(mark) = embed {
                    text.push_str(label);
                    text.push_str(after);
                    gone.push(mark..text.len());
                    continue;
                }
                if !before.is_empty() {
                    gone.push(at..text.len());
                }
                text.push_str(label);
                let at = text.len();
                text.push_str(after);
                if !after.is_empty() {
                    gone.push(at..text.len());
                }
                references.push(at - label.len() - before.len()..text.len());
            }
            Piece::Iri(i) => {
                iris.push(text.len()..text.len() + i.len());
                text.push_str(i);
            }
        }
    }
    for i in iris {
        let end = iri_end(&text, &i);
        gone.push(i.start..end);
    }
    // `<scheme:…>` is one autolink, removed whole when its address holds a
    // private one: what stands before the private IRI is part of the address.
    let autolink = regex::Regex::new(r"<[A-Za-z][A-Za-z0-9+.-]+:[^<>\s]*>").unwrap();
    gone.extend(
        autolink
            .find_iter(&text)
            .filter(|m| {
                gone.iter()
                    .any(|g| m.start() < g.start && g.start < m.end())
            })
            .map(|m| m.range())
            .collect::<Vec<_>>(),
    );
    // `](…)` closes a link whose address holds a private one: the address goes
    // with the link, words written against the private IRI inside it included.
    let addresses: Vec<Range<usize>> = text
        .match_indices("](")
        .filter_map(|(at, _)| Some(at..address_end(&text, at + 1)?))
        .filter(|m| gone.iter().any(|g| m.start < g.start && g.start < m.end))
        .collect();
    // `[[…|label]](…)` is one link to CommonMark, and its text is itself a
    // private reference: the link goes whole, label included.
    gone.extend(
        references
            .into_iter()
            .filter(|r| addresses.iter().any(|a| a.start + 1 == r.end)),
    );
    gone.extend(addresses);
    gone.sort_by_key(|r| r.start);
    (text, gone)
}

/// What the property asserts of one body.
fn conserved(pieces: &[Piece]) -> Result<(), String> {
    let links = links();
    let (text, gone) = render(pieces);
    // A page the redactor cannot make safe is refused, not published.
    let Ok(out) = links.redact_text(VaultKind::Knowledge, &text, &mut Tally::default()) else {
        return Ok(());
    };
    if links.holds_private_iri(&out) || out.contains("[[Secret Thing") {
        return Err(format!("a reference survives: {text:?} -> {out:?}"));
    }
    if let Some(lost) = first_lost(&words_outside(&text, &gone), &out) {
        return Err(format!("lost {lost:?}: {text:?} -> {out:?}"));
    }
    let again = links.redact_text(VaultKind::Knowledge, &out, &mut Tally::default());
    if again.as_deref() != Ok(out.as_str()) {
        return Err(format!("not settled: {text:?} -> {out:?} -> {again:?}"));
    }
    Ok(())
}

/// The body a hosted run generated on 22 December 2026: the two brackets and
/// the parentheses make one link, `Word0` is part of its address, and the
/// whole link is a reference.
#[test]
fn a_word_written_against_a_private_iri_in_a_link_address_goes_with_the_link() {
    let text = |s: &str| Piece::Text(s.to_owned());
    let pieces = [
        Piece::Reference("[[Secret Thing]]".into(), String::new(), String::new()),
        text("("),
        text("Word0"),
        Piece::Iri(PRIVATE_IRI.to_owned()),
        text(")"),
    ];
    assert_eq!(
        render(&pieces).0,
        "[[Secret Thing]](Word0urn:ngm:class:secret-thing)"
    );
    assert_eq!(conserved(&pieces), Ok(()));
}

/// The site deletes the comment, and then reads `/Word0` as part of the IRI.
#[test]
fn a_word_the_site_glues_to_a_private_iri_by_deleting_a_comment_goes_with_it() {
    let text = |s: &str| Piece::Text(s.to_owned());
    let pieces = [
        Piece::Iri(PRIVATE_IRI.to_owned()),
        text("%%"),
        text("\n$$\n"),
        text("%%"),
        text("/"),
        text("Word0"),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

/// A private link in the text of a link to a private address.
#[test]
fn a_private_link_inside_a_private_link_goes_whole() {
    let pieces = [
        Piece::Reference(
            "[[Secret Thing|".to_owned(),
            "Word0".to_owned(),
            "]]".to_owned(),
        ),
        Piece::Text("(".to_owned()),
        Piece::Iri(PRIVATE_IRI.to_owned()),
        Piece::Text(")".to_owned()),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

/// `![[…]]` is an embed when a comment stands between the `!` and the link.
#[test]
fn a_link_a_deleted_comment_turns_into_an_embed_goes_whole() {
    let text = |s: &str| Piece::Text(s.to_owned());
    let label = "Word0".to_owned();
    let pieces = [
        text("!"),
        text("%%"),
        text("%%"),
        Piece::Reference("[[Secret Thing|".to_owned(), label, "]]".to_owned()),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

#[test]
fn a_word_glued_to_a_private_iri_by_an_escape_and_a_comment_goes_with_it() {
    let text = |t: &str| Piece::Text(t.to_owned());
    let pieces = [
        Piece::Iri(PRIVATE_IRI.to_owned()),
        text("\\*"),
        text("%%"),
        text("|"),
        text("%%"),
        text("Word0"),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

#[test]
fn a_comment_between_an_embed_mark_and_its_link_goes_with_the_embed() {
    let text = |t: &str| Piece::Text(t.to_owned());
    let pieces = [
        text("Word1 !"),
        text("%%"),
        text("Word0"),
        text("%%"),
        Piece::Reference(
            "[[Secret Thing|".to_owned(),
            "Word0".to_owned(),
            "]]".to_owned(),
        ),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

#[test]
fn a_private_link_in_the_address_of_another_goes_with_it() {
    let text = |t: &str| Piece::Text(t.to_owned());
    let pieces = [
        Piece::Reference("[[Secret Thing]]".into(), String::new(), String::new()),
        text("("),
        Piece::Reference(
            "[".to_owned(),
            "Word0".to_owned(),
            "](Secret%20Thing.md)".to_owned(),
        ),
        Piece::Iri(PRIVATE_IRI.to_owned()),
        text(")"),
    ];
    assert_eq!(conserved(&pieces), Ok(()));
}

/// The words of `text` outside `gone`, in order.
fn words_outside(text: &str, gone: &[Range<usize>]) -> Vec<String> {
    let re = regex::Regex::new(r"Word[0-9]*").unwrap();
    re.find_iter(text)
        .filter(|m| !gone.iter().any(|g| g.start < m.end() && m.start() < g.end))
        .map(|m| m.as_str().to_owned())
        .collect()
}

/// The first word of `want` that `have` does not hold in order.
fn first_lost(want: &[String], have: &str) -> Option<String> {
    let mut at = 0;
    for w in want {
        match have[at..].find(w.as_str()) {
            Some(i) => at += i + w.len(),
            None => return Some(w.clone()),
        }
    }
    None
}

/// Without `ONTOMARK_CONSERVATION_CASES`, the same 2,000 cases every time, so a
/// change is judged by what it changes. With it, that many new ones: the search
/// for a case nobody has thought of (`scripts/redactor-search.sh`, which a
/// workflow runs every week). `PROPTEST_RNG_SEED` picks the cases in both.
pub(crate) fn config() -> ProptestConfig {
    let search = std::env::var("ONTOMARK_CONSERVATION_CASES")
        .ok()
        .and_then(|n| n.parse().ok());
    let default = ProptestConfig::default();
    ProptestConfig {
        cases: search.unwrap_or(2_000),
        rng_seed: match (search, default.rng_seed) {
            (None, RngSeed::Random) => RngSeed::Fixed(20_261_222),
            (_, seed) => seed,
        },
        failure_persistence: None,
        ..default
    }
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn no_word_outside_a_reference_is_lost_and_no_reference_survives(pieces in body()) {
        prop_assert_eq!(conserved(&pieces), Ok(()));
    }
}
