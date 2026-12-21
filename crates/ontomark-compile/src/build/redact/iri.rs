//! Finding a private page's IRI anywhere in a string.
//!
//! An IRI is a reference whatever it is written in: a sentence, a link
//! destination, an HTML attribute or a query parameter of another URL. The
//! matcher looks for every private IRI as a **substring**, not only where a
//! token starts, and in three spellings:
//!
//! * as written, with the scheme and the authority (for `http`, `https` and
//!   any `scheme://authority/…` IRI) or the namespace identifier (for `urn:`)
//!   compared without regard to ASCII case, because RFC 3986 §6.2.2.1 and
//!   RFC 8141 §3.1 make those parts case-insensitive; the rest is compared
//!   exactly, as it is case-sensitive;
//! * percent-decoded, so `urn%3Ax%3AY` and `?ref=urn%3Ax%3AY` are found;
//! * an IRI followed by `#`, `/` or `?` is one minted under it and is also a
//!   match, unless that longer IRI is itself a public page's.
//!
//! A match is not taken when the private IRI is only the start of a longer
//! name (`urn:x:Foo` inside `urn:x:FooBar` or `urn:x:Foo-bar`).
//!
//! One pattern is a prefix, not an IRI: a working page's IRI
//! (`urn:visionflow:page:…`) that is not a public page's is private whether
//! or not a current page holds it (a deleted or renamed private
//! page leaves its IRI behind in the pages that cited it).
//!
//! What is removed is the IRI and nothing before it: from the first character
//! of the match, over every character an IRI may hold (the ASCII characters
//! RFC 3987 allows, and letters and digits beyond ASCII), to the first one it
//! may not. Trailing `. , ; : ! ? ' *
//! _ ~` are punctuation of the sentence and stay, and a `)` that closes no `(`
//! of the IRI ends it. A word glued to the end of an IRI by a character an IRI
//! may hold (`…:Hidden/word`, `…:Hidden#word`) cannot be told from the IRI and
//! goes with it: where the text is ambiguous, the longer reading is removed.

use std::collections::HashSet;
use std::ops::Range;

use aho_corasick::{AhoCorasick, AhoCorasickBuilder, MatchKind};

/// One private IRI as the automaton searches for it.
#[derive(Debug, Clone)]
struct Pattern {
    /// The IRI's bytes as searched for.
    bytes: Vec<u8>,
    /// How many leading bytes compare without regard to ASCII case.
    insensitive: usize,
    /// A prefix: any longer IRI that starts with it and is not public is a
    /// match ([`PAGE_URN`](crate::check::v3::temporal::PAGE_URN)).
    prefix: bool,
}

/// Every private IRI, searchable at once.
#[derive(Debug, Clone, Default)]
pub(crate) struct IriMatcher {
    automaton: Option<AhoCorasick>,
    patterns: Vec<Pattern>,
    /// Public IRIs: a longer IRI that is a public page's own is never a
    /// private one minted under a shorter private IRI.
    public: HashSet<String>,
}

impl IriMatcher {
    /// A matcher for `private`, never matching an IRI in `public`.
    pub(crate) fn new(private: &HashSet<String>, public: &HashSet<String>) -> Self {
        let mut seen: HashSet<Vec<u8>> = HashSet::new();
        let mut patterns = Vec::new();
        let mut sorted: Vec<&String> = private.iter().collect();
        sorted.sort();
        for iri in sorted {
            let iri = iri.trim();
            if iri.is_empty() {
                continue;
            }
            let decoded = percent_decode_bytes(iri.as_bytes());
            for form in [iri.as_bytes().to_vec(), decoded] {
                if seen.insert(form.to_ascii_lowercase()) {
                    let insensitive = insensitive_prefix(&form);
                    patterns.push(Pattern {
                        bytes: form,
                        insensitive,
                        prefix: false,
                    });
                }
            }
        }
        // Percent-encoded spellings are found by the decoded pass below.
        let page_urn = crate::check::v3::temporal::PAGE_URN.as_bytes().to_vec();
        patterns.push(Pattern {
            insensitive: page_urn.len(),
            bytes: page_urn,
            prefix: true,
        });
        let automaton = (!patterns.is_empty()).then(|| {
            AhoCorasickBuilder::new()
                .ascii_case_insensitive(true)
                .match_kind(MatchKind::Standard)
                .build(patterns.iter().map(|p| p.bytes.as_slice()))
                .expect("an automaton over literal IRIs always builds")
        });
        Self {
            automaton,
            patterns,
            public: public.iter().map(|s| s.trim().to_owned()).collect(),
        }
    }

    /// `true` when `text` contains a private IRI in any spelling.
    pub(crate) fn contains(&self, text: &str) -> bool {
        !self.find(text).is_empty()
    }

    /// The byte ranges of `text` to replace: each private IRI found, from
    /// its first character to the end [`url_end`] gives it (so
    /// `https://x/?ref=urn:p` keeps `https://x/?ref=`). Sorted and disjoint.
    pub(crate) fn find(&self, text: &str) -> Vec<Range<usize>> {
        let Some(automaton) = &self.automaton else {
            return Vec::new();
        };
        let mut hits: Vec<Range<usize>> = Vec::new();
        // As written.
        for m in automaton.find_overlapping_iter(text.as_bytes()) {
            let p = &self.patterns[m.pattern().as_usize()];
            if self.accept(text.as_bytes(), m.start(), p) {
                hits.push(m.start()..m.end());
            }
        }
        // Percent-decoded, mapped back to where the encoded bytes are.
        if text.contains('%') {
            let (decoded, origin) = percent_decode_mapped(text.as_bytes());
            for m in automaton.find_overlapping_iter(&decoded) {
                let p = &self.patterns[m.pattern().as_usize()];
                if self.accept(&decoded, m.start(), p) {
                    hits.push(origin[m.start()]..origin[m.end()]);
                }
            }
        }
        let mut widened: Vec<Range<usize>> = hits.into_iter().map(|h| widen(text, h)).collect();
        widened.sort_by_key(|r| (r.start, std::cmp::Reverse(r.end)));
        let mut out: Vec<Range<usize>> = Vec::new();
        for r in widened {
            match out.last_mut() {
                Some(last) if r.start < last.end => last.end = last.end.max(r.end),
                _ => out.push(r),
            }
        }
        out
    }

    /// Is the candidate at `start` in `hay` a real occurrence of `p`?
    fn accept(&self, hay: &[u8], start: usize, p: &Pattern) -> bool {
        let end = start + p.bytes.len();
        if hay.len() < end || hay[start + p.insensitive..end] != p.bytes[p.insensitive..] {
            return false;
        }
        if p.prefix {
            // `urn:visionflow:page:` alone names no page; a name must follow.
            return continues_name(hay, end) && self.not_public(hay, start, end, p);
        }
        // Not just the start of a longer name.
        // Emphasis or strikethrough closing right after the IRI
        // (`_urn:x_`, `**urn:x**`) is not part of it.
        let mut after = end;
        while hay
            .get(after)
            .is_some_and(|b| matches!(b, b'_' | b'*' | b'~'))
        {
            after += 1;
        }
        if after > end && !continues_name(hay, after) {
            return self.not_public(hay, start, end, p);
        }
        if let Some(&next) = hay.get(end) {
            if continues_name(hay, end) {
                return false;
            }
            if matches!(next, b'.' | b':') && continues_name(hay, end + 1) {
                return false;
            }
        }
        self.not_public(hay, start, end, p)
    }

    /// An IRI minted under a private one that is itself public is public.
    fn not_public(&self, hay: &[u8], start: usize, end: usize, p: &Pattern) -> bool {
        let mut token_end = end;
        while token_end < hay.len() && is_token_byte(hay, token_end) {
            token_end += char_at(hay, token_end).map_or(1, char::len_utf8);
        }
        let candidate = String::from_utf8_lossy(&hay[start..token_end]);
        let candidate = candidate.trim_end_matches(['.', ',', ';', ':', '!', '?', ')']);
        if self.public.contains(candidate) {
            return false;
        }
        let rel = p.bytes.len();
        for (i, c) in candidate.char_indices() {
            if i > rel && matches!(c, '#' | '/' | '?') && self.public.contains(&candidate[..i]) {
                return false;
            }
        }
        true
    }
}

/// The character at byte `at` of `hay`, when it decodes.
fn char_at(hay: &[u8], at: usize) -> Option<char> {
    let tail = hay.get(at..)?;
    let n = tail.len().min(4);
    (1..=n)
        .find_map(|k| std::str::from_utf8(&tail[..k]).ok())
        .and_then(|s| s.chars().next())
}

/// Does the character at `at` continue a name? A private IRI followed by one
/// is a longer, different IRI. Punctuation such as an em dash does not.
fn continues_name(hay: &[u8], at: usize) -> bool {
    char_at(hay, at).is_some_and(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '~' | '%'))
}

/// A character that can sit inside an IRI written in prose: ASCII other
/// than whitespace and delimiters, or a letter or digit beyond ASCII.
fn is_token_char(c: char) -> bool {
    if c.is_ascii() {
        !(c.is_ascii_whitespace()
            || matches!(
                c,
                '<' | '>' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '{' | '}' | '|' | '\\'
            ))
    } else {
        c.is_alphanumeric()
    }
}

/// A byte that can sit inside an IRI (by [`is_token_char`]).
fn is_token_byte(hay: &[u8], at: usize) -> bool {
    char_at(hay, at).is_some_and(is_token_char)
}

/// `hit` bounded to the IRI it is: from where the private IRI starts (its
/// scheme; nothing before it is removed, so a word joined to it by
/// punctuation stays) to the last character that can belong to the IRI
/// ([`url_end`]), never less than the hit itself.
fn widen(text: &str, hit: Range<usize>) -> Range<usize> {
    let end = url_end(text, hit.start, hit.end, false).max(hit.end);
    hit.start..end
}

/// A character read as part of an IRI: the ASCII characters RFC 3987 allows
/// outside an IP literal (letters, digits, `-`, `.`, `_`, `~`, `%`, the
/// sub-delimiters `!$&'()*+,;=`, and `:`, `@`, `/`, `?` and `#`) and, beyond
/// ASCII, letters and digits. RFC 3987 also allows dashes and other symbols
/// there; in prose they are punctuation, so they end an IRI, except in a site
/// URL (`url`), whose path is a page's file name and may hold any of them.
fn is_iri_char(c: char, url: bool) -> bool {
    if c.is_ascii() {
        c.is_ascii_alphanumeric()
            || matches!(
                c,
                '-' | '.'
                    | '_'
                    | '~'
                    | '%'
                    | '!'
                    | '$'
                    | '&'
                    | '\''
                    | '('
                    | ')'
                    | '*'
                    | '+'
                    | ','
                    | ';'
                    | '='
                    | ':'
                    | '@'
                    | '/'
                    | '?'
                    | '#'
            )
    } else {
        c.is_alphanumeric()
            || (url && !(c.is_whitespace() || c.is_control() || super::is_format_char(c)))
    }
}

/// Where an IRI (or URL) that starts at `start` ends, reading on from
/// `from`: over every character that can belong to it ([`is_iri_char`],
/// and with `url` a `\`, which a browser reads as `/` in an `https` URL) up
/// to a `)` that closes no `(` of its own (the end of the link it is written
/// in), then without trailing sentence punctuation (`.` `,` `;` `:` `!` `?`
/// `'` `*` `_` `~`, the characters the site's Markdown leaves out of a link
/// it finds in text). Never before `from`.
pub(crate) fn url_end(text: &str, start: usize, from: usize, url: bool) -> usize {
    end_of(text, start, from, url, false)
}

/// [`url_end`] of a site URL, reading on over an unopened `)`: a page's file
/// name can hold one.
pub(crate) fn url_end_over_parens(text: &str, start: usize, from: usize) -> usize {
    end_of(text, start, from, true, true)
}

fn end_of(text: &str, start: usize, from: usize, url: bool, over_parens: bool) -> usize {
    let mut open = text[start..from].matches('(').count();
    open = open.saturating_sub(text[start..from].matches(')').count());
    let mut end = from;
    for (i, c) in text[from..].char_indices() {
        match c {
            '(' => open += 1,
            ')' if open > 0 => open -= 1,
            ')' if !over_parens => break,
            '\\' if url => {}
            _ if is_iri_char(c, url) => {}
            _ => break,
        }
        end = from + i + c.len_utf8();
    }
    let kept = text[from..end].trim_end_matches(|c: char| {
        matches!(
            c,
            '.' | ',' | ';' | ':' | '!' | '?' | '\'' | '*' | '_' | '~'
        ) || (over_parens && c == ')')
    });
    from + kept.len()
}

/// How many leading bytes of `iri` are case-insensitive: the scheme, and the
/// authority of a hierarchical IRI or the namespace identifier of a URN.
fn insensitive_prefix(iri: &[u8]) -> usize {
    let Some(colon) = iri.iter().position(|b| *b == b':') else {
        return 0;
    };
    let scheme = &iri[..colon];
    let rest = &iri[colon + 1..];
    if scheme.eq_ignore_ascii_case(b"urn") {
        // urn:<NID>:<NSS>
        return rest
            .iter()
            .position(|b| *b == b':')
            .map_or(iri.len(), |i| colon + 1 + i + 1);
    }
    if let Some(after) = rest.strip_prefix(b"//") {
        let authority = after
            .iter()
            .position(|b| matches!(b, b'/' | b'?' | b'#'))
            .unwrap_or(after.len());
        return colon + 3 + authority;
    }
    colon + 1
}

/// Percent-decode bytes; an invalid escape is kept as written.
pub(crate) fn percent_decode_bytes(bytes: &[u8]) -> Vec<u8> {
    percent_decode_mapped(bytes).0
}

/// Percent-decode `bytes`, with `origin[i]` the position in `bytes` where
/// decoded byte `i` came from (and `origin[len]` = `bytes.len()`).
pub(crate) fn percent_decode_mapped(bytes: &[u8]) -> (Vec<u8>, Vec<usize>) {
    let mut out = Vec::with_capacity(bytes.len());
    let mut origin = Vec::with_capacity(bytes.len() + 1);
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 3 <= bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            let hex = |b: u8| (b as char).to_digit(16).unwrap_or(0);
            #[allow(clippy::cast_possible_truncation)] // two hex digits fit a byte
            out.push((hex(bytes[i + 1]) * 16 + hex(bytes[i + 2])) as u8);
            origin.push(i);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        origin.push(i);
        i += 1;
    }
    origin.push(bytes.len());
    (out, origin)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn matcher(private: &[&str], public: &[&str]) -> IriMatcher {
        IriMatcher::new(
            &private.iter().map(|s| (*s).to_owned()).collect(),
            &public.iter().map(|s| (*s).to_owned()).collect(),
        )
    }

    #[test]
    fn finds_an_iri_anywhere_and_only_the_iri() {
        let m = matcher(&["urn:ngm:class:Hidden"], &[]);
        for (text, found) in [
            ("see urn:ngm:class:Hidden.", "urn:ngm:class:Hidden"),
            ("**urn:ngm:class:Hidden**", "urn:ngm:class:Hidden"),
            ("_urn:ngm:class:Hidden_", "urn:ngm:class:Hidden"),
            ("id=urn:ngm:class:Hidden", "urn:ngm:class:Hidden"),
            (
                "https://example.org/?ref=urn:ngm:class:Hidden",
                "urn:ngm:class:Hidden",
            ),
            (
                "urn:ngm:class:Hidden\u{2014}and more",
                "urn:ngm:class:Hidden",
            ),
            ("URN:NGM:class:Hidden", "URN:NGM:class:Hidden"),
            ("urn:ngm:class:Hidden#part", "urn:ngm:class:Hidden#part"),
            (
                "x?u=urn%3Angm%3Aclass%3AHidden&y",
                "urn%3Angm%3Aclass%3AHidden&y",
            ),
        ] {
            let hits = m.find(text);
            assert_eq!(hits.len(), 1, "{text}");
            assert_eq!(&text[hits[0].clone()], found, "{text}");
        }
    }

    #[test]
    fn a_longer_name_and_a_case_changed_path_are_not_the_iri() {
        let m = matcher(
            &["urn:ngm:class:Hidden", "https://Example.org/ns/Page"],
            &[],
        );
        for text in [
            "urn:ngm:class:HiddenGem",
            "urn:ngm:class:Hidden-gem",
            "urn:ngm:class:Hidden.Other",
            "urn:ngm:class:hidden",
            "https://example.org/ns/page",
        ] {
            assert!(m.find(text).is_empty(), "{text}");
        }
        assert_eq!(m.find("HTTPS://EXAMPLE.ORG/ns/Page").len(), 1);
    }

    #[test]
    fn a_public_iri_minted_under_a_private_one_stays() {
        let m = matcher(&["urn:x:A"], &["urn:x:A/B"]);
        assert!(m.find("urn:x:A/B").is_empty());
        assert_eq!(m.find("urn:x:A/C").len(), 1);
    }
}
