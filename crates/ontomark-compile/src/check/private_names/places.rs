//! Where the slugs of public pages lie in a text as it is read, for the last
//! scan of the written files.
//!
//! The scan excuses a private name inside such a slug, and only there. It knows
//! where a slug stands in the text as written, and looks for names in what the
//! text reads as: decoded, rendered, folded. To learn where the slug lies
//! there, it reads a **marked copy** of the text, in which the slug's first and
//! last letter are swapped for others of the same kind and all else is as it
//! was. Where the copy reads differently from the original, there the slug is
//! taken to begin or end.
//!
//! The copy answers that one question. [`Marked`] keeps its text to this module,
//! and all that leaves it are places in the original, so a name can only be
//! looked for in the original. A copy that reads differently in any other way
//! [says nothing](Marked::slugs_in), and a slug without a place excuses nothing.
//! See the first known limit of ADR-OM-014's note of 27 December 2026 for the one
//! known class of texts where a place can be wrong.

use std::collections::HashMap;
use std::ops::Range;

use unicode_normalization::char::canonical_combining_class;
use unicode_normalization::UnicodeNormalization;

use crate::check::published_text::{fold, html_text, readings, word_char, Folded, Kind, Readings};

/// What a letter is swapped for, by kind: an ASCII letter, an ASCII digit and
/// any other letter. The second of a pair is for a letter that is the first.
type Marks = [[char; 2]; 3];

/// The marks of a slug's first letter. Neither letter is a hexadecimal digit, and
/// no HTML name that is read without its `;` has one of them first or behind
/// another such name, so neither makes a code of what is in front of the slug, nor
/// goes on with one.
const START: Marks = [['j', 'k'], ['1', '2'], ['\u{f8}', '\u{111}']];

/// The marks of a slug's last letter, none of them in [`START`].
const END: Marks = [['q', 'w'], ['3', '4'], ['\u{142}', '\u{127}']];

fn is_accent(c: char) -> bool {
    canonical_combining_class(c) != 0
}

fn is_mark(marks: &Marks, c: char) -> bool {
    marks.iter().flatten().any(|m| *m == c)
}

/// `c` with its first letter, or its last one, swapped for one of `marks`. Its
/// accents stay, and it is as many characters as before when it is decomposed.
/// `None` for what is no letter or digit, or not only that, as `½`.
fn swapped(c: char, marks: &Marks, last: bool) -> Option<String> {
    let other = |[one, two]: [char; 2], c: char| if c == one { two } else { one };
    if c.is_ascii() {
        let kind = usize::from(c.is_ascii_digit());
        return c
            .is_ascii_alphanumeric()
            .then(|| other(marks[kind], c).to_string());
    }
    let mut parts: Vec<char> = c.nfkd().collect();
    let is_letter = |c: &char| !is_accent(*c);
    let at = if last {
        parts.iter().rposition(is_letter)?
    } else {
        0
    };
    let whole = c.is_alphanumeric() && parts.iter().all(|c| word_char(*c));
    if !whole || !parts[at].is_alphanumeric() || is_accent(parts[at]) {
        return None;
    }
    parts[at] = other(marks[2], parts[at]);
    Some(parts.into_iter().collect())
}

/// Codes that a character in front of a slug can begin and the slug end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Code {
    /// `%`, as in `%3a-old-pier`.
    Percent,
    /// `&` or `&#`, as in `&#58-old-pier` and `&copy-old-pier`.
    Reference,
}

/// The code that what is in front of the slug at `place` begins, and how many
/// bytes of the slug it takes. No code begins inside a slug, which has no
/// character that could.
fn code(text: &str, place: &Range<usize>) -> Option<(Code, usize)> {
    let (before, slug) = (&text[..place.start], &text[place.clone()]);
    if before.ends_with('%') {
        let pair = slug.as_bytes().get(..2)?;
        let hex = pair.iter().all(u8::is_ascii_hexdigit);
        return hex.then_some((Code::Percent, 2));
    }
    let open = ["&#", "&"]
        .into_iter()
        .find(|open| before.ends_with(open))?;
    let source = format!("{open}{slug}");
    let read = html_text(&source);
    // One character, and the rest of the slug as it was.
    let rest = &read[read.chars().next()?.len_utf8()..];
    (read != source && slug.ends_with(rest)).then(|| (Code::Reference, slug.len() - rest.len()))
}

/// A slug, or what a code leaves of it, as it is read from its first letter to
/// its last.
#[derive(Debug, PartialEq, Eq)]
struct Spelling {
    /// The accents of the last letter.
    accents: Vec<char>,
    /// What stands between its words.
    between: Vec<char>,
}

/// One copy of a text with slugs marked in it, as it reads.
///
/// The text of the copy is for this module alone: it has letters that the
/// original does not have, and can spell a name that is not there.
struct Marked {
    read: Readings,
    /// By the letters, digits and accents of each slug, up to its last letter: the
    /// ways in which slugs with these are spelled.
    slugs: HashMap<String, Vec<Spelling>>,
}

impl Marked {
    /// Mark the slugs at `places` in `text`. The first letter of one is the first
    /// that a code of a kind in `decoded` leaves.
    fn new(text: &str, kind: Kind, places: &[Range<usize>], decoded: Option<Code>) -> Self {
        let (copy, slugs) = Self::copy(text, places, decoded);
        Self {
            read: readings(&copy, 1, kind),
            slugs,
        }
    }

    /// The copy as it is written, and the slugs that are marked in it.
    fn copy(
        text: &str,
        places: &[Range<usize>],
        decoded: Option<Code>,
    ) -> (String, HashMap<String, Vec<Spelling>>) {
        let mut copy = String::with_capacity(text.len() + places.len());
        let mut slugs: HashMap<String, Vec<Spelling>> = HashMap::new();
        let mut done = 0;
        for place in places {
            let code = code(text, place);
            let (from, start) = match code {
                Some((kind, len)) if Some(kind) == decoded => (place.start + len, START),
                // It must not make another code, as another digit would.
                Some(_) => (place.start, [START[0]; 3]),
                None => (place.start, START),
            };
            let slug = &text[from..place.end];
            let Some((spelled, spelling)) = spelling(slug) else {
                continue;
            };
            let first = slug.char_indices().find(|(_, c)| word_char(*c));
            let last = slug
                .char_indices()
                .rfind(|(_, c)| word_char(*c) && !is_accent(*c));
            let (Some((a, first)), Some((b, last))) = (first, last) else {
                continue;
            };
            // Of one letter alone, only one end could be marked.
            let (true, Some(new_first), Some(new_last)) = (
                a < b,
                swapped(first, &start, false),
                swapped(last, &END, true),
            ) else {
                continue;
            };
            copy.push_str(&text[done..from + a]);
            copy.push_str(&new_first);
            copy.push_str(&text[from + a + first.len_utf8()..from + b]);
            copy.push_str(&new_last);
            done = from + b + last.len_utf8();
            let same = slugs.entry(spelled).or_default();
            if !same.contains(&spelling) {
                same.push(spelling);
            }
        }
        copy.push_str(&text[done..]);
        (copy, slugs)
    }

    /// Where the marked slugs lie in one reading of the original, in order and
    /// apart. `None` when the copy does not line up with it.
    ///
    /// The two line up when, decomposed, they have the same characters in the
    /// same places, but for a start mark and an end mark in turn, each for a
    /// letter. What the original has from the one to the other must then spell a
    /// slug that was marked; if it does not, that slug has no place. A last letter
    /// that has an accent from outside is not in the place.
    fn slugs_in(&self, original: &Original) -> Option<Vec<Range<usize>>> {
        let read = match original.reading.checked_sub(1) {
            None => &self.read.slugs,
            // One that shows the same as the one before it is left out.
            Some(i) => self.read.names.get(i).or(self.read.names.last())?,
        };
        let mut copy = read.text.nfd();
        let mut marked: Vec<Range<usize>> = Vec::new();
        let mut start = None;
        for (i, part) in original.parts.iter().enumerate() {
            let c = copy.next()?;
            if c == part.c {
                continue;
            }
            let marks = if start.is_none() { &START } else { &END };
            if !is_mark(marks, c) || !part.c.is_alphanumeric() || is_accent(part.c) {
                return None;
            }
            match start.take() {
                None => start = Some(i),
                Some(start) => marked.push(start..i + 1),
            }
        }
        if start.is_some() || copy.next().is_some() {
            return None;
        }
        let places = marked.into_iter();
        Some(places.filter_map(|at| self.place(original, at)).collect())
    }

    /// The place in the original of the slug whose first letter and last letter
    /// are the first and the last of the parts `at`.
    fn place(&self, original: &Original, at: Range<usize>) -> Option<Range<usize>> {
        let (slug, behind) = original.parts[at.start..].split_at(at.len());
        let letters = slug.iter().map(|p| p.c).filter(|c| word_char(*c));
        let spellings = self.slugs.get(&letters.collect::<String>())?;
        let (first, last) = (&slug[0], &slug[slug.len() - 1]);
        // A character that is only partly of the slug is not in it.
        let start = if first.begins {
            first.at.start
        } else {
            first.at.end
        };
        // Where it could be one of two slugs, the shorter place counts.
        let ends = spellings
            .iter()
            .filter(|s| {
                let between = |c: char| word_char(c) || c == ' ' || s.between.contains(&c);
                slug.iter().all(|p| between(p.c))
            })
            .filter_map(|s| end(last, behind, &s.accents));
        let end = ends.min()?;
        (start < end).then_some(start..end)
    }
}

/// Where a slug ends whose last letter is `last`, with `accents` of its own, and
/// has `behind` behind that letter. `None` when an accent of its own is not there.
fn end(last: &Part, behind: &[Part], accents: &[char]) -> Option<usize> {
    // The accents of one letter stand in an order of their own, and of two that
    // are the same the slug's comes first, as it is written.
    let mut run: Vec<&Part> = behind
        .iter()
        .take_while(|p| !p.begins || is_accent(p.c))
        .collect();
    let mut own = vec![last];
    for accent in accents {
        let i = run.iter().position(|p| p.c == *accent)?;
        own.push(run.remove(i));
    }
    // A character that is only partly of the slug is not in it.
    let shared = run.iter().any(|p| own.iter().any(|o| o.at == p.at));
    if shared {
        Some(last.at.start)
    } else {
        own.iter().map(|p| p.at.end).max()
    }
}

/// How `slug` is read, with its letters, digits and accents up to the last
/// letter. `None` for what has no letter.
fn spelling(slug: &str) -> Option<(String, Spelling)> {
    let read: Vec<char> = fold(slug, false).nfd().collect();
    let words: Vec<char> = read.iter().copied().filter(|c| word_char(*c)).collect();
    let last = words.iter().rposition(|c| !is_accent(*c))?;
    let spelling = Spelling {
        accents: words[last + 1..].to_vec(),
        between: read.into_iter().filter(|c| !word_char(*c)).collect(),
    };
    Some((words[..=last].iter().collect(), spelling))
}

/// One character of a decomposed text.
#[derive(Debug)]
struct Part {
    c: char,
    /// The place in the text of the character it is of.
    at: Range<usize>,
    /// It is the first of that character.
    begins: bool,
}

/// One reading of a text as it is, taken apart to be compared with that of a
/// marked copy.
pub(super) struct Original {
    /// Its place among the readings: the one for slugs, then those for names.
    reading: usize,
    parts: Vec<Part>,
}

impl Original {
    pub(super) fn new(reading: usize, folded: &Folded) -> Self {
        let text = &folded.text;
        let mut parts: Vec<Part> = Vec::with_capacity(text.len());
        // The accents of a letter stand in canonical order, as in `nfd`.
        let mut letter = 0;
        let order = |accents: &mut [Part]| {
            accents.sort_by_key(|p| canonical_combining_class(p.c));
        };
        for (at, c) in text.char_indices() {
            for (i, part) in std::iter::once(c).nfd().enumerate() {
                if !is_accent(part) {
                    order(&mut parts[letter..]);
                    letter = parts.len();
                }
                parts.push(Part {
                    c: part,
                    at: at..at + c.len_utf8(),
                    begins: i == 0,
                });
            }
        }
        order(&mut parts[letter..]);
        Self { reading, parts }
    }
}

/// One place for each slug of `found`, which has those of several copies, in
/// order and apart. Two copies can place one slug with and without what a code
/// takes of it, and the longer place is then right: that copy shows no code
/// there. Places that disagree in any other way are none.
fn agreed(mut found: Vec<Range<usize>>) -> Vec<Range<usize>> {
    found.sort_by_key(|at| (at.start, at.end));
    let mut out: Vec<(Range<usize>, bool)> = Vec::new();
    for at in found {
        match out.last_mut() {
            Some((last, agree)) if at.start < last.end => {
                *agree &= at.end == last.end;
                last.end = last.end.max(at.end);
            }
            _ => out.push((at, true)),
        }
    }
    let agreed = out.into_iter().filter(|(_, agree)| *agree);
    agreed.map(|(at, _)| at).collect()
}

/// Where the slugs at `places` in `text`, which are in order and apart, lie in
/// each of `originals`. `None` for one with which no copy lines up. `one_more` is
/// called for each copy.
pub(super) fn slugs_in(
    text: &str,
    kind: Kind,
    places: &[Range<usize>],
    originals: &[&Original],
    one_more: &dyn Fn(),
) -> Vec<Option<Vec<Range<usize>>>> {
    // Not every reading decodes a code, and none decodes both kinds. So there is
    // a copy for each kind that is there, and one for no kind.
    let codes: Vec<Code> = places
        .iter()
        .filter_map(|place| Some(code(text, place)?.0))
        .collect();
    let decoded = [Code::Percent, Code::Reference].into_iter();
    let decoded = decoded.filter(|kind| codes.contains(kind)).map(Some);
    let mut found = vec![None; originals.len()];
    for decoded in decoded.chain([None]) {
        one_more();
        let copy = Marked::new(text, kind, places, decoded);
        for (original, found) in originals.iter().zip(&mut found) {
            if let Some(slugs) = copy.slugs_in(original) {
                found.get_or_insert_with(Vec::new).extend(slugs);
            }
        }
    }
    found.into_iter().map(|at| at.map(agreed)).collect()
}

#[cfg(test)]
mod tests;
