//! The placing step alone, apart from the scan: in the texts made here, each place
//! that it reports is that of the slug it is for, or it reports none. The first
//! known limit of ADR-OM-014's note of 27 December 2026 is a class of other texts.

use std::cell::Cell;

use html5ever::data::NAMED_ENTITIES;
use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::*;

const ALL: [Kind; 3] = [Kind::Plain, Kind::Value, Kind::Markdown];

/// Each reading of `text`: the one for slugs, then those for names.
fn texts_of(text: &str, kind: Kind) -> Vec<Folded> {
    let read = readings(text, 1, kind);
    std::iter::once(read.slugs).chain(read.names).collect()
}

/// What [`slugs_in`] reports for each reading of `text`.
fn placed(text: &str, kind: Kind, places: &[Range<usize>]) -> Vec<Option<Vec<Range<usize>>>> {
    let texts = texts_of(text, kind);
    let originals: Vec<Original> = texts
        .iter()
        .enumerate()
        .map(|(i, folded)| Original::new(i, folded))
        .collect();
    let originals: Vec<&Original> = originals.iter().collect();
    slugs_in(text, kind, places, &originals, &|| {})
}

/// What the original has at each reported place, by reading.
fn shown(text: &str, kind: Kind, slugs: &[&str]) -> Vec<Option<Vec<String>>> {
    let mut places = Vec::new();
    let mut from = 0;
    for slug in slugs {
        let at = from + text[from..].find(slug).unwrap();
        places.push(at..at + slug.len());
        from = at + slug.len();
    }
    let texts = texts_of(text, kind);
    let found = placed(text, kind, &places);
    texts
        .iter()
        .zip(found)
        .map(|(folded, at)| Some(at?.into_iter().map(|at| folded.text[at].into()).collect()))
        .collect()
}

fn all(slugs: &[&str]) -> Option<Vec<String>> {
    Some(slugs.iter().map(|s| (*s).to_owned()).collect())
}

/// One copy marks every slug of a text. A start mark is never an end mark, and
/// they come in turn, so a mark of one slug is not taken for another's.
#[test]
fn slugs_that_touch_or_hold_each_other_keep_their_own_places() {
    // The same slug twice, and with nothing that is read in between.
    let text = "/old-pier-old /old-pier-old\u{200b}/old-pier-old";
    let found = shown(text, Kind::Plain, &["old-pier-old"; 3]);
    assert_eq!(found[0], all(&["old-pier-old"; 3]));
    assert_eq!(found[1], all(&["old pier old"; 3]));
    // Two slugs that touch.
    let text = "x#old-wharf\u{200b}wharf-pier.md";
    let found = shown(text, Kind::Plain, &["old-wharf", "wharf-pier"]);
    assert_eq!(found[0], all(&["old-wharf", "wharf-pier"]));
    // One slug begins, ends or stands inside another; and two share a part.
    for slugs in [
        ["old-wharf", "old-wharf-pier", "zinc-old-wharf"],
        ["old-wharf-pier", "wharf", "old-wharf"],
        ["zinc-old-wharf-pier", "old-wharf", "wharf-pier-zinc"],
        ["wharf-pier", "pier-wharf", "wharf-pier-wharf"],
    ] {
        let text = format!("/{} /{}\u{200b}{}.md", slugs[0], slugs[1], slugs[2]);
        for found in shown(&text, Kind::Markdown, &slugs) {
            let found = found.unwrap().into_iter().map(|s| s.replace(' ', "-"));
            assert_eq!(found.collect::<Vec<_>>(), slugs, "{text:?}");
        }
    }
}

/// Two slugs with the same letters are told apart by what else they have, in
/// whatever order they come.
#[test]
fn slugs_with_the_same_letters_have_places_in_any_order() {
    for slugs in [
        ["old-pier", "old_pier", "old.pier"],
        ["old.pier", "old_pier", "old-pier"],
        ["old-é", "old-e", "old_é"],
        ["old-e", "old-é", "old_e"],
    ] {
        let text = format!("/{} /{} /{} x", slugs[0], slugs[1], slugs[2]);
        let found = shown(&text, Kind::Plain, &slugs).swap_remove(0).unwrap();
        // Where an accent could be another slug's or not, that letter is left out.
        let whole = |(found, slug): (&String, &&str)| {
            found == slug || (slug.ends_with('é') && *found == slug.replace('é', ""))
        };
        assert!(
            found.len() == 3 && found.iter().zip(&slugs).all(whole),
            "{found:?}"
        );
    }
    // The accent is from outside, though another slug has one there.
    let found = shown(
        "/old-é /old-e\u{200b}\u{301} x",
        Kind::Plain,
        &["old-é", "old-e"],
    );
    assert_eq!(found[0], all(&["old-", "old-"]));
}

/// The marks are for the first and the last letter or digit. What a slug has
/// outside them is not in its place, and a slug without two of them has none.
#[test]
fn the_edges_of_a_slug_have_marks_or_it_has_no_place() {
    let first = |text: &str, slug: &str| shown(text, Kind::Plain, &[slug]).swap_remove(0);
    for (text, slug, place) in [
        ("/2024-10-31 x", "2024-10-31", all(&["2024-10-31"])),
        // Each letter is itself a mark.
        ("/j-old-q x", "j-old-q", all(&["j-old-q"])),
        ("/q-old-j x", "q-old-j", all(&["q-old-j"])),
        ("/1-old-3 x", "1-old-3", all(&["1-old-3"])),
        (
            "/\u{f8}-old-\u{142} x",
            "\u{f8}-old-\u{142}",
            all(&["\u{f8}-old-\u{142}"]),
        ),
        ("/-old-pier_ x", "-old-pier_", all(&["old-pier"])),
        ("/_old.pier- x", "_old.pier-", all(&["old.pier"])),
        ("/ab x", "ab", all(&["ab"])),
        // One letter, none, and one that is read as more than letters.
        ("/a x", "a", all(&[])),
        ("/-_- x", "-_-", all(&[])),
        ("/\u{bd}-old x", "\u{bd}-old", all(&[])),
        ("/old-\u{bd} x", "old-\u{bd}", all(&[])),
        // Other scripts, and letters that are read as several.
        ("/港-old-港x", "港-old-港", all(&["港-old-港"])),
        ("/가-old-각x", "가-old-각", all(&["가-old-각"])),
        ("/ﬁ-old-ﬁ x", "ﬁ-old-ﬁ", all(&["fi-old-fi"])),
        ("/ａ-old-ｂ x", "ａ-old-ｂ", all(&["a-old-b"])),
        // Points are letters to an address, and stand on the letter before.
        (
            "/ש\u{5b8}-ש\u{5b8} x",
            "ש\u{5b8}-ש\u{5b8}",
            all(&["ש\u{5b8}-ש\u{5b8}"]),
        ),
        // An accent from outside: of the last letter alone, or among its own.
        ("/old-pier\u{301} x", "old-pier", all(&["old-pie"])),
        ("/old-pier\u{316} x", "old-pier", all(&["old-pier"])),
        ("/old-é\u{316} x", "old-é", all(&["old-é"])),
        ("/old-é\u{301} x", "old-é", all(&["old-é"])),
        ("/old-e\u{316}\u{301} x", "old-e\u{316}", all(&["old-"])),
        ("/é-old-é x", "é-old-é", all(&["é-old-é"])),
    ] {
        assert_eq!(first(text, slug), place, "{text:?}");
    }
    // A letter that begins outside is not in the slug.
    let text = "/\u{1100}\u{200b}\u{1161}-old";
    let place = text.find('\u{1161}').unwrap()..text.len();
    let found = placed(text, Kind::Plain, std::slice::from_ref(&place)).swap_remove(0);
    let read = &texts_of(text, Kind::Plain)[0].text;
    let found: Vec<&str> = found.unwrap().into_iter().map(|at| &read[at]).collect();
    assert_eq!(read, "/가-old");
    assert_eq!(found, ["-old"], "only what follows that letter");
}

/// A copy that reads differently in more than its marks places nothing.
#[test]
fn a_copy_that_does_not_line_up_places_nothing() {
    let rendered = |text: &str, slugs: &[&str]| shown(text, Kind::Markdown, slugs).swap_remove(2);
    // With another name the end tag breaks the text.
    assert_eq!(rendered("x <b>y</strong> /strong", &["strong"; 2]), None);
    // A label that another spelling of it defines.
    let text = "x [old-pier.md] y\n\n[OLD-pier.md]: u";
    assert_eq!(rendered(text, &["old-pier"]), None);
    // Two slugs whose copies are the same text: here the second is no label.
    let text = "x [old-pier.md] [ald-pier.md] y\n\n[old-pier.md]: u";
    assert_eq!(rendered(text, &["old-pier", "ald-pier", "old-pier"]), None);
}

/// The marked copy as it is written: each letter for one of its own kind, and all
/// else as it was.
#[test]
fn a_mark_is_of_the_kind_of_the_letter_it_stands_for() {
    for (slug, copy) in [
        ("old_-pier.zinc", "jld_-pier.zinq"),
        ("3-old-4", "1-old-3"),
        ("1-old-3", "2-old-4"),
        ("j-old-q", "k-old-w"),
        ("港-old-港", "\u{f8}-old-\u{142}"),
        ("é-old-é", "\u{f8}\u{301}-old-\u{142}\u{301}"),
        ("-old-9_", "-jld-3_"),
    ] {
        let text = format!("x/{slug} y");
        let place = 2..2 + slug.len();
        let (read, _) = Marked::copy(&text, std::slice::from_ref(&place), None);
        assert_eq!(read, format!("x/{copy} y"));
    }
}

/// A link's anchor is shown twice by the site, and both are the slug.
#[test]
fn a_slug_that_is_shown_twice_has_two_places() {
    let found = shown("<p>[[&#58/old-pier]]", Kind::Value, &["old-pier"]);
    assert_eq!(found[3], all(&["old pier", "old pier"]));
}

/// Copies made by hand, as no reading makes them so far. Each check stands alone
/// here, whatever the others would also refuse.
#[test]
fn a_copy_lines_up_only_with_marks_in_turn_and_a_slug_between_them() {
    let look = |original: &str, copy: &str, slug: &str| {
        let marked = Marked {
            read: readings(copy, 1, Kind::Plain),
            slugs: spelling(slug)
                .map(|(letters, s)| (letters, vec![s]))
                .into_iter()
                .collect(),
        };
        let texts = texts_of(original, Kind::Plain);
        let found = marked.slugs_in(&Original::new(0, &texts[0]))?;
        Some(
            found
                .into_iter()
                .map(|at| texts[0].text[at].to_owned())
                .collect::<Vec<_>>(),
        )
    };
    let none = all(&[]);
    assert_eq!(
        look("x old-pier y", "x jld-pieq y", "old-pier"),
        all(&["old-pier"])
    );
    // An end first, two starts, two ends, a start alone and an end alone.
    for copy in [
        "x qld-piej y",
        "x jld-piej y",
        "x qld-pieq y",
        "x jld-pier y",
        "x old-pieq y",
    ] {
        assert_eq!(look("x old-pier y", copy, "old-pier"), None, "{copy:?}");
    }
    // The end of the first of two slugs is no start of the second.
    let two = "old-pier-pier-old";
    assert_eq!(look(two, "jld-pieq-qier-olj", "old-pier"), None);
    // Any other difference, in either direction and at the end too.
    for copy in [
        "x jld-pieq z",
        "x jld-pieq ",
        "x jld-pieq yy",
        "x jed-pieq y",
        "jld-pieq y",
    ] {
        assert_eq!(look("x old-pier y", copy, "old-pier"), None, "{copy:?}");
    }
    // A mark for what is no letter: a space, and an accent.
    assert_eq!(look("x, old y", "xj old q", "old"), None);
    assert_eq!(look("o\u{316}ld y", "ojldqy", "ld"), None);
    // In line, but not the slug between the marks: other letters, and what the
    // slug does not have between its words.
    assert_eq!(look("x old-pear y", "x jld-peaq y", "old-pier"), none);
    assert_eq!(look("x old*pier y", "x jld*pieq y", "old-pier"), none);
    assert_eq!(look("x old_pier y", "x jld_pieq y", "old-pier"), none);
    // Every mark is one of its kind, and for one end only.
    for (start, end) in START.iter().zip(&END) {
        for c in start.iter().chain(end) {
            assert_ne!(is_mark(&START, *c), is_mark(&END, *c), "{c:?}");
            let kind = |c: &char| (c.is_ascii(), c.is_ascii_digit(), c.is_alphabetic());
            assert_eq!(kind(c), kind(&start[0]), "{c:?}");
            assert!(!c.is_ascii_hexdigit() || c.is_ascii_digit(), "{c:?}");
        }
    }
}

/// Two copies place one slug with and without what a code takes of it. They can
/// disagree in no other way; if they did, the slug would have no place.
#[test]
fn places_that_disagree_are_none() {
    let same = |found: &[Range<usize>], want: &[Range<usize>]| {
        assert_eq!(agreed(found.to_vec()), want, "{found:?}");
    };
    same(&[3..9, 0..9, 12..15], &[0..9, 12..15]);
    same(&[0..9, 0..9], &[Range { start: 0, end: 9 }]);
    same(&[0..9, 9..12], &[0..9, 9..12]);
    same(&[0..9, 3..12, 20..22], &[Range { start: 20, end: 22 }]);
    same(&[0..9, 0..7], &[]);
    // The first two agree and the third is with neither.
    same(&[0..9, 2..9, 5..12], &[]);
}

/// Every name of an HTML character reference, those without a `;` included, at
/// the start of a slug and as the whole of it, behind `&`; and every number.
#[test]
fn no_mark_makes_a_reference_or_changes_one() {
    let names: Vec<&str> = NAMED_ENTITIES
        .entries()
        .filter(|(_, code)| code.0 != 0)
        .map(|(name, _)| *name)
        .collect();
    assert!(names.contains(&"copy") && names.contains(&"jmath;") && names.len() > 2_000);
    let mut starts: Vec<(&str, String)> = names
        .iter()
        .map(|name| ("&", name.trim_end_matches(';').to_owned()))
        .collect();
    // Another name with a mark for its first letter, its last or both.
    for name in &names {
        let name = name.trim_end_matches(';');
        let (first, last) = (&name[..1], &name[name.len() - 1..]);
        if "jk".contains(first) || "qw".contains(last) {
            for (a, b) in [("a", "a"), ("j", "a"), ("a", "q"), ("z", "z")] {
                let inner = name.get(1..name.len() - 1).unwrap_or("");
                starts.push(("&", format!("{a}{inner}{b}")));
                starts.push(("&", format!("{a}{inner}{last}")));
                starts.push(("&", format!("{first}{inner}{b}")));
            }
        }
    }
    for number in [
        "0", "5", "58", "120", "x", "x3", "x3a", "xfacade", "1114112",
    ] {
        starts.push(("&#", number.to_owned()));
    }
    let mut decoded = 0;
    for (open, start) in &starts {
        for rest in ["", "-wharf", "wharf", "jo", "q", "1a", "f0", ";", ";b"] {
            let (slug, behind) = match rest.strip_prefix(';') {
                Some(behind) => (start.clone(), format!(";{behind}")),
                None => (format!("{start}{rest}"), ".md".to_owned()),
            };
            let source = format!("{open}{slug}{behind}");
            let place = open.len()..open.len() + slug.len();
            let places = std::slice::from_ref(&place);
            // With the mark on the first letter nothing is a reference.
            let (copy, marked) = Marked::copy(&source, places, None);
            if marked.is_empty() {
                assert!(slug.len() < 2, "{source:?}");
                continue;
            }
            assert_eq!(html_text(&copy), copy, "{source:?}");
            // Behind a reference it is the same one, and only the marks differ.
            if let Some((kind, len)) = code(&source, &place) {
                let (copy, marked) = Marked::copy(&source, places, Some(kind));
                if marked.is_empty() {
                    assert!(slug.len() - len < 2, "{source:?}");
                    continue;
                }
                let (was, is) = (html_text(&source), html_text(&copy));
                if !was.ends_with(&source[open.len() + len..]) {
                    // The `;` ends a longer name, which the mark is inside of.
                    assert!(behind.starts_with(';'), "{source:?}");
                    assert_ne!(was.chars().count(), is.chars().count(), "{source:?}");
                    continue;
                }
                decoded += 1;
                assert_eq!(was.chars().next(), is.chars().next(), "{source:?}");
                let changed = was.chars().zip(is.chars()).filter(|(a, b)| a != b);
                assert_eq!(changed.count(), 2, "{source:?} {copy:?}");
                assert_eq!(was.len(), is.len(), "{source:?}");
            }
        }
    }
    assert!(decoded > 300, "{decoded}");
}

/// Nor behind `%`.
#[test]
fn no_mark_makes_a_percent_code_or_changes_one() {
    let read = |text: &str| texts_of(text, Kind::Plain).swap_remove(0).text;
    for first in "0123456789abcdefghijkqwxyz".chars() {
        for second in "0123456789abcdefghijkqwxyz-_".chars() {
            for before in ["", "%c3", "%", "%4", "%2"] {
                let slug = format!("{first}{second}a-old");
                let source = format!("x{before}%{slug}");
                let place = source.len() - slug.len()..source.len();
                let hex = first.is_ascii_hexdigit() && second.is_ascii_hexdigit();
                let found = placed(&source, Kind::Plain, std::slice::from_ref(&place));
                let text = read(&source);
                let own = if hex { "a-old" } else { &slug };
                let at = text.len() - own.len()..text.len();
                assert_eq!(found[0].as_deref(), Some(&[at][..]), "{source:?}");
            }
        }
    }
}

/// The slugs of the random texts. Each has the word `wharf` once, away from
/// anything that a code in front takes.
const SLUGS: [&str; 22] = [
    "old-wharf-pier",
    "old-wharf",
    "zinc-old-wharf-pier",
    "wharf",
    "wharf-pier",
    "old_-wharf_pier",
    "-old--wharf.pier-",
    "港-wharf-pier-港",
    "é-wharf-é",
    "가-wharf-각",
    "ﬁ-wharf-ｂ",
    "ש\u{5b8}-wharf-ש\u{5b8}",
    "3a-wharf-3",
    "58-wharf-pier",
    "x3a-wharf-c",
    "copy-wharf-q",
    "notin-wharf-j",
    "j-wharf-q",
    "2024-wharf-10",
    "strong.wharf",
    "a.wharf-0",
    "an-old-wharf-of-more-than-sixty-three-letters-which-no-mail-address-can-have",
];

/// A piece of a text: a slug that has a place, the words of one beside it, or
/// what stands around them.
#[derive(Debug, Clone)]
enum Piece {
    Slug(&'static str),
    Words(String),
    Mark(&'static str),
}

fn pieces() -> impl Strategy<Value = Vec<Piece>> {
    let slug = prop::sample::select(SLUGS.to_vec());
    let mark = prop::sample::select(vec![
        " ", " ", "/", "/", "\n", ", ", "-", "_", "*", "**", "<b>", "</b>", "<p>", "</", "<", ">",
        "<x@", "@x.org>", ":x>", "%", "%c3%", "%20", "&", "&#", ";", "&#58", "&copy", "&shy;", "[",
        "]", "](/", ")", "[[", "|", "]]", "`", "<!-- ", " -->", "%%", "==", "\\", ".md", ".md",
        "\u{200b}", "\u{301}", "\u{316}", "#", ":", "s", "0", "港",
    ]);
    // A second copy of the words of a slug, which is none.
    let words = (
        slug.clone(),
        prop::sample::select(vec!["-", " ", "_", "**"]),
    );
    let words = words.prop_map(|(slug, between)| Piece::Words(slug.replace('-', between)));
    let piece = prop_oneof![
        3 => slug.prop_map(Piece::Slug),
        2 => words,
        6 => mark.prop_map(Piece::Mark),
    ];
    prop::collection::vec(piece, 1..12)
}

/// Over random texts, each place is where a slow search finds that slug and no
/// other. The search knows a slug by its `wharf`: it spoils that word in all
/// else, and what still has it is the slug.
#[test]
fn a_slug_is_placed_where_it_is_or_nowhere() {
    let mut config = crate::build::redact::conservation::config();
    config.cases = config.cases.max(5_000);
    let [placed_slugs, unplaced, silent] = [(); 3].map(|()| Cell::new(0_usize));
    let cases = config.cases as usize;
    let kinds = prop::sample::select(ALL.to_vec());
    TestRunner::new(config)
        .run(&(kinds, pieces()), |(kind, pieces)| {
            let mut text = String::new();
            let mut places: Vec<Range<usize>> = Vec::new();
            for piece in &pieces {
                let from = text.len();
                match piece {
                    Piece::Mark(mark) => text.push_str(mark),
                    Piece::Words(words) => text.push_str(words),
                    Piece::Slug(slug) => {
                        // As in the scan, no slug goes on where one ends.
                        let part = |c: char| c.is_alphanumeric() || "-_.".contains(c);
                        if text.ends_with(part) {
                            text.push('/');
                        }
                        let from = text.len();
                        text.push_str(slug);
                        places.push(from..text.len());
                        continue;
                    }
                }
                let part = |c: char| c.is_alphanumeric() || "-_".contains(c);
                if text[from..].starts_with(part) && places.last().is_some_and(|p| p.end == from) {
                    text.insert(from, '/');
                }
            }
            let texts = texts_of(&text, kind);
            // Where each reading shows the `wharf` of each slug. The site shows the
            // anchor of some links twice.
            let truth: Vec<Vec<Vec<usize>>> = places
                .iter()
                .map(|place| {
                    let own = &text[place.clone()];
                    let other = |t: &str| t.replace("wharf", "vharf");
                    let alone = format!(
                        "{}{own}{}",
                        other(&text[..place.start]),
                        other(&text[place.end..])
                    );
                    let alone = texts_of(&alone, kind);
                    (0..texts.len())
                        .map(|i| {
                            let text = alone.get(i).map_or("", |f| &f.text);
                            if text.len() != texts[i].text.len() {
                                return Vec::new();
                            }
                            text.match_indices("wharf").map(|(at, _)| at).collect()
                        })
                        .collect()
                })
                .collect();
            for (i, found) in placed(&text, kind, &places).into_iter().enumerate() {
                let Some(found) = found else {
                    silent.set(silent.get() + 1);
                    continue;
                };
                unplaced.set(unplaced.get() + places.len() - found.len());
                let mut seen = Vec::new();
                for at in found {
                    let shown = &texts[i].text[at.clone()];
                    let wharf = at.start + shown.find("wharf").unwrap_or(shown.len());
                    let slug = truth.iter().position(|t| t[i].contains(&wharf));
                    prop_assert!(slug.is_some(), "{:?} {:?}: {:?}", text, kind, shown);
                    let slug = slug.unwrap();
                    prop_assert!(!seen.contains(&wharf), "{:?} {:?} twice", text, kind);
                    seen.push(wharf);
                    // It has the letters of the slug, or of its end behind a code,
                    // and one letter less where an accent from outside changes it.
                    let letters = |t: &str| -> String {
                        fold(t, false).nfd().filter(|c| word_char(*c)).collect()
                    };
                    let (shown, own) = (letters(shown), letters(&text[places[slug].clone()]));
                    prop_assert!(own.contains(&shown), "{:?}: {:?}", text, shown);
                    let shorter = own.len() - shown.len();
                    prop_assert!(shorter <= 8, "{:?} {:?}: {:?}", text, kind, shown);
                    placed_slugs.set(placed_slugs.get() + 1);
                }
            }
            Ok(())
        })
        .unwrap();
    let [placed_slugs, unplaced, silent] = [placed_slugs, unplaced, silent].map(|c| c.get());
    println!(
        "{cases} texts, {placed_slugs} slugs placed, {unplaced} without a place in a reading that \
         lines up, {silent} readings that do not line up"
    );
    assert!(placed_slugs > 2 * cases, "too few places to judge");
}
