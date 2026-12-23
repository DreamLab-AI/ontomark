//! The last scan and a private name that lies across the edge of a public slug.
//!
//! The scan excuses a public page's slug in an address. It must not excuse a
//! name that is partly in the slug and partly beside it. [`expected`] decides
//! that a second time, slowly and with none of the scan's code: it lists every
//! place of the name and every place of a slug, and asks whether each of the
//! first lies inside one of the second.

use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::tests::vault;
use super::*;
use crate::input::page::VaultKind;

const TITLES: [&str; 7] = [
    "Wharf Pier Old Wharf",
    "Wharf Old Pier Wharf",
    "Wharf0 Old Wharf",
    "Old Wharf Pier Old Wharf",
    "Pier Wharf",
    "Pier",
    "Old Wharf0 Wharf",
];

/// Names of one, two, three and four words, and with a `/` or a `:` in them.
const NAMES: [&str; 10] = [
    "wharf",
    "pier",
    "wharf pier",
    "pier wharf",
    "old wharf pier",
    "wharf pier old wharf",
    "wharf/pier",
    "wharf/ pier",
    "wharf :0",
    "wharf0 wharf",
];

/// Public pages whose slugs hold and touch the words of the private `names`.
fn wharves(names: &[&str]) -> Checked {
    site(names, &TITLES, &[])
}

/// Public pages with these `titles`, the first with the `tags`, beside private
/// pages with these `names`.
fn site(names: &[&str], titles: &[&str], tags: &[&str]) -> Checked {
    let pages: Vec<(&str, String)> = titles
        .iter()
        .enumerate()
        .map(|(i, title)| {
            let tags = if i == 0 { tags } else { &[] };
            let tags: Vec<String> = tags.iter().map(|t| format!("'{t}'")).collect();
            let tags = tags.join(", ");
            let page = format!("---\ntype: Class\npublic: true\ntags: [{tags}]\n---\nx\n");
            (*title, page)
        })
        .collect();
    let pages: Vec<(&str, &str)> = pages.iter().map(|(t, p)| (*t, p.as_str())).collect();
    let k = vault(VaultKind::Knowledge, &pages);
    let private: Vec<Page> = names
        .iter()
        .enumerate()
        .map(|(i, name)| {
            // Only the title has the name: a file name cannot hold a `/`.
            let text =
                format!("---\ntype: Note\ntitle: '{name}'\nslug: n{i}\npublic: false\n---\nx\n");
            Page::parse(
                format!("/w/n{i}.md"),
                format!("n{i}.md"),
                format!("n{i}"),
                &text,
            )
            .unwrap()
        })
        .collect();
    let w = Vault {
        pages: private,
        ..vault(VaultKind::Working, &[])
    };
    let links = PrivateLinks::new(&[&k, &w]);
    check(&[&k], links, None, &AllowedNames::default(), true).unwrap()
}

fn finds(checked: &Checked, name: &str, text: &str, kind: Kind) -> bool {
    let names = checked.names.matcher.names();
    checked
        .unexpected(text, kind, |_| {})
        .iter()
        .any(|n| names[*n].name == name)
}

/// Taking a slug out also breaks a name that lies across its edge, so such a
/// name is looked for before.
#[test]
fn a_name_across_the_edge_of_a_public_slug_is_found() {
    let mut missed = Vec::new();
    for (why, name, text) in [
        ("the end", "wharf :0", "see /wharf0-old-wharf :0"),
        (
            "the end, and inside too",
            "wharf pier",
            "see /wharf-pier-old-wharf pier",
        ),
        (
            "the start",
            "pier wharf",
            "see pier wharf-old-pier-wharf.md",
        ),
        (
            "a coded space",
            "wharf pier",
            "see /wharf-pier-old-wharf%20pier",
        ),
        ("emphasis", "wharf pier", "see /wharf-pier-old-wharf *pier*"),
        (
            "emphasis, and inside a link's address",
            "wharf pier",
            "[x](/wharf-pier-old-wharf) /wharf-pier-old-wharf *pier*",
        ),
        (
            "a line break",
            "wharf pier",
            "see /wharf-pier-old-wharf\npier",
        ),
        (
            "a wikilink",
            "wharf pier",
            "see [[wharf-pier-old-wharf.md]] /wharf-pier-old-wharf [[pier]]",
        ),
        (
            "three words",
            "old wharf pier",
            "see /old-wharf-pier-old-wharf pier",
        ),
        (
            "a name with a slash",
            "wharf/pier",
            "see /wharf-pier-old-wharf/pier",
        ),
        (
            "a slash that a separator could spell",
            "wharf/ pier",
            "see /wharf-pier-old-wharf/ pier and /wharf-pier-old-wharf pier",
        ),
    ] {
        let checked = wharves(&[name]);
        for kind in [Kind::Value, Kind::Markdown] {
            if !finds(&checked, name, text, kind) {
                missed.push(format!("{why}: {text:?} {kind:?}"));
            }
        }
    }
    assert!(missed.is_empty(), "missed:\n{}", missed.join("\n"));
    // The slug alone, in the same places.
    for name in [
        "wharf pier",
        "pier",
        "pier wharf",
        "wharf/pier",
        "old wharf",
    ] {
        let checked = wharves(&[name]);
        for text in [
            "see /wharf-pier-old-wharf and x",
            "[x](/wharf-pier-old-wharf.md) /wharf-pier-old-wharf *x*",
            "see /wharf-pier-old-wharf%20x\n/wharf-pier-old-wharf\nx",
            "wharf-pier-old-wharf.md",
            "<a href=\"/pier-wharf\">x</a> [[pier-wharf.md]]",
            "wharf-old-pier-wharf",
        ] {
            for kind in [Kind::Value, Kind::Markdown] {
                assert!(
                    !finds(&checked, name, text, kind),
                    "{name}: {text:?} {kind:?}"
                );
            }
        }
    }
}

/// What stands behind a slug can hide the slug's own match from the scan. A
/// separator there brings it back, which must not make up for a name across an
/// edge, whether of another slug or of the same one.
#[test]
fn a_match_that_a_separator_brings_back_hides_no_name() {
    let mut missed = Vec::new();
    let mut look = |name: &str, titles: &[&str], text: &str, kinds: &[Kind]| {
        let checked = site(&[name], titles, &[]);
        for kind in kinds {
            if !finds(&checked, name, text, *kind) {
                missed.push(format!("{text:?} {kind:?}"));
            }
        }
    };
    let plain = [Kind::Plain, Kind::Value, Kind::Markdown];
    let marked = [Kind::Value, Kind::Markdown];
    for (tail, kinds) in [
        ("\u{200b}s", &plain[..]),
        ("\u{301}", &plain),
        ("%73", &plain),
        ("%C3%A9", &plain),
        ("**s**", &marked),
        ("<b>s</b>", &marked),
        ("[s](x)", &marked),
    ] {
        let titles = ["Wharf Pier Old Wharf", "Old Wharf Pier"];
        let text = format!("see /wharf-pier-old-wharf pier and /old-wharf-pier{tail}");
        look("wharf pier", &titles, &text, kinds);
        let text = format!("see /old-wharf-pier{tail} and /wharf-pier-old-wharf pier");
        look("wharf pier", &titles, &text, kinds);
        if tail.contains('s') {
            // `wharfs wharf` is in the slug and, with the `s`, across its end.
            let text = format!("see /old-wharfs-wharf{tail} wharf");
            look("wharfs wharf", &["Old Wharfs Wharf"], &text, kinds);
        }
    }
    // A separator that is punctuation would end the emphasis here.
    let text = "see wh**arf-pier-old-wharf-pier.md**";
    look("wharf pier", &["Arf Pier Old Wharf Pier"], text, &marked);
    let text = "see /wharf-pier-old-wharf <b>pier</b> and <i></old-wharf-pier>";
    let titles = ["Wharf Pier Old Wharf", "Old Wharf Pier"];
    look("wharf pier", &titles, text, &marked);
    // A separator here also keeps the hyphen from being read as a space.
    let text = "see pier-\u{200b}wharf-old-pier-wharf.md";
    look("pier wharf", &["Wharf Old Pier Wharf"], text, &plain);
    assert!(missed.is_empty(), "missed:\n{}", missed.join("\n"));
}

/// A page on which every separator changes the reading, so that the scan goes
/// down to single edges: an accent directly behind each slug.
fn accents(lines: usize) -> String {
    "Some words and /old-wharf-pier here and /old-wharf-pier\u{301} there.\n".repeat(lines)
}

/// Alone such a page passes; with a name across an edge at its start, in its
/// middle or at its end it does not.
#[test]
fn a_name_is_found_where_every_edge_is_tried_alone() {
    let checked = site(&["wharf pier"], &["Old Wharf Pier"], &[]);
    let text = accents(20);
    for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
        assert!(!finds(&checked, "wharf pier", &text, kind), "{kind:?}");
    }
    let titles = ["Old Wharf Pier", "Wharf Pier Old Wharf"];
    let checked = site(&["wharf pier"], &titles, &[]);
    for line in [0, 10, 20] {
        let (before, after) = (accents(line), accents(20 - line));
        let text = format!("{before}See /wharf-pier-old-wharf pier.\n{after}");
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert!(
                finds(&checked, "wharf pier", &text, kind),
                "{line} {kind:?}"
            );
        }
    }
}

/// The warning says where and how much, quotes nothing, and changes no result.
#[test]
fn a_slow_page_warns_and_is_judged_as_any_other() {
    let titles = ["Old Wharf Pier", "Wharf Pier Old Wharf"];
    let checked = site(&["wharf pier"], &titles, &[]);
    let scan = |file: &str, text: &str| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(file), text).unwrap();
        let warnings = std::sync::Mutex::new(Vec::new());
        let passed = checked.scan_files(dir.path(), |w| warnings.lock().unwrap().push(w));
        (passed.is_ok(), warnings.into_inner().unwrap())
    };
    let slow = accents(40);
    let crossing = format!("{slow}See /wharf-pier-old-wharf pier.\n");
    let warning = |file: &str| {
        format!(
            "the last scan for private names is slow in {file}: it has read one text there in \
             {SLOW_GROUPS} groups of edges so far"
        )
    };
    assert_eq!(scan("page.md", &accents(1)), (true, vec![]));
    assert_eq!(scan("page.md", &slow), (true, vec![warning("page.md")]));
    assert_eq!(
        scan("page.md", &crossing),
        (false, vec![warning("page.md")])
    );
    // Such a path is no page's own, and the file is refused for it.
    let hidden = "(a file whose path holds a private name)";
    assert_eq!(scan("wharf pier.md", &slow), (false, vec![warning(hidden)]));
}

/// Neither the marks in a name nor the character that the scan itself puts at
/// an edge lets the name through there.
#[test]
fn a_name_with_marks_in_it_is_let_through_only_as_a_whole_label() {
    for (name, public) in [
        ("What/why? a; b", "what/why? a; b"),
        ("What\u{e000}why", "what\u{e000}why"),
    ] {
        let checked = site(&[name], &["Guide"], &[public]);
        for kind in [Kind::Plain, Kind::Value] {
            assert!(!finds(&checked, name, name, kind), "{name:?} {kind:?}");
        }
    }
    for name in ["wharf/?;pier", "wharf\u{e000}pier"] {
        let checked = wharves(&[name]);
        let text = format!("see /wharf-pier-old-{name}");
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert!(finds(&checked, name, &text, kind), "{text:?} {kind:?}");
        }
    }
}

/// Another letter case is a warning, across an edge as anywhere.
#[test]
fn a_name_in_another_letter_case_across_an_edge_does_not_block() {
    let checked = wharves(&["wharf pier"]);
    for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
        let text = "see /wharf-pier-old-wharf Pier";
        assert!(!finds(&checked, "wharf pier", text, kind), "{kind:?}");
    }
}

/// Each place of `name` as whole words. A space in the name is white space in
/// the text, or, between two words, hyphens and underscores.
fn places_of(name: &str, text: &[char]) -> Vec<Range<usize>> {
    let name: Vec<char> = name.chars().collect();
    let word = |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric());
    let run =
        |from: usize, of: fn(char) -> bool| text[from..].iter().take_while(|c| of(**c)).count();
    let ends_at = |start: usize| {
        let mut at = start;
        for (i, c) in name.iter().enumerate() {
            if *c == ' ' {
                let spaces = run(at, char::is_whitespace);
                let joined = run(at, |c| c == '-' || c == '_');
                let between = word(name.get(i.wrapping_sub(1))) && word(name.get(i + 1));
                at += match (spaces, joined) {
                    (0, n) if between && n > 0 => n,
                    (0, _) => return None,
                    (n, _) => n,
                };
            } else if text.get(at) == Some(c) {
                at += 1;
            } else {
                return None;
            }
        }
        Some(at)
    };
    (0..text.len())
        .filter(|i| *i == 0 || !word(text.get(i - 1)))
        .filter_map(|i| ends_at(i).map(|end| i..end))
        .filter(|place| !word(text.get(place.end)))
        .collect()
}

/// Each place where `text` has the slug of a public page as part of an address,
/// or is one.
fn slugs_in(name: &str, text: &[char]) -> Vec<Range<usize>> {
    // A value is compared by its letters and digits, whatever stands between.
    let letters = |s: &str| -> String {
        let s = s.to_lowercase();
        s.chars().filter(|c| c.is_alphanumeric()).collect()
    };
    // The build may join a title that has the name in another letter case as it
    // likes. It has not where a public page has that very name.
    let recased = |part: &str| {
        !TITLES.iter().any(|t| t.to_lowercase() == name)
            && TITLES.iter().any(|t| {
                format!(" {} ", t.to_lowercase()).contains(&format!(" {name} "))
                    && letters(t) == letters(part)
            })
    };
    let slug = |part: &str| {
        TITLES
            .iter()
            .any(|t| t.to_lowercase().replace(' ', "-") == part)
            || (!part.contains(char::is_whitespace) && recased(part))
    };
    let whole: String = text.iter().collect();
    let bare = whole.strip_suffix(".md").unwrap_or(&whole);
    if !whole.contains('\n') && (slug(bare) || recased(bare)) {
        return std::iter::once(0..bare.len()).collect();
    }
    let in_part = |c: char| c.is_alphanumeric() || "-_.".contains(c);
    let mut out = Vec::new();
    for start in 0..text.len() {
        if !in_part(text[start]) || (start > 0 && in_part(text[start - 1])) {
            continue;
        }
        let part: String = text[start..].iter().take_while(|c| in_part(**c)).collect();
        let part = part.trim_end_matches('.');
        let file = part.strip_suffix(".md");
        let in_address = match start.checked_sub(1).map(|i| text[i]) {
            Some('/') => true,
            // After a space, a file name too.
            Some('#' | ':') => start > 1 && !text[start - 2].is_whitespace(),
            _ => file.is_some(),
        };
        let part = file.unwrap_or(part);
        if in_address && slug(part) {
            out.push(start..start + part.len());
        }
    }
    out
}

/// One piece of a text: how the source writes it, and what is left of it when
/// its `%XX` is decoded and when its markup is gone. The generator knows both,
/// so the slow check needs no parser.
#[derive(Debug, Clone)]
struct Piece {
    source: String,
    decoded: String,
    shown: String,
}

impl Piece {
    fn new(source: &str, decoded: &str, shown: &str) -> Self {
        let [source, decoded, shown] = [source, decoded, shown].map(str::to_owned);
        Self {
            source,
            decoded,
            shown,
        }
    }

    fn plain(text: &str) -> Self {
        Self::new(text, text, text)
    }

    fn markup(source: &str) -> Self {
        Self::new(source, source, "")
    }
}

/// What the scan must do with a name in a text.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expected {
    LetThrough,
    /// `across`: it is there only across the edge of a slug.
    Refuse {
        across: bool,
    },
    /// The known limit of ADR-OM-014: the `0` that the scan leaves for a slug
    /// that ends in a hyphen joins the word behind it.
    Either,
}

fn expected(name: &str, pieces: &[Piece], kind: Kind) -> Expected {
    // Each reading's characters, with the place in the source of each.
    let (mut source, mut decoded, mut shown) = (Vec::new(), Vec::new(), Vec::new());
    for piece in pieces {
        let start = source.len();
        source.extend(piece.source.chars());
        for (reading, text) in [(&mut decoded, &piece.decoded), (&mut shown, &piece.shown)] {
            for (i, c) in text.chars().enumerate() {
                let own = *text == piece.source;
                reading.push((c, start + if own { i } else { 0 }));
            }
        }
    }
    if kind == Kind::Markdown {
        // As written, a line ends every name; as rendered, it is a space.
        for (c, _) in &mut decoded {
            if *c == '\n' {
                *c = '\0';
            }
        }
    }
    let slugs = slugs_in(name, &source);
    let mut outside = Vec::new();
    let readings = if kind == Kind::Plain {
        vec![decoded]
    } else {
        vec![decoded, shown]
    };
    for reading in readings {
        let text: Vec<char> = reading.iter().map(|(c, _)| *c).collect();
        for place in places_of(name, &text) {
            let at: Vec<usize> = reading[place].iter().map(|(_, at)| *at).collect();
            if !slugs.iter().any(|s| at.iter().all(|i| s.contains(i))) {
                outside.push(at);
            }
        }
    }
    let across = |at: &Vec<usize>| slugs.iter().any(|s| at.iter().any(|i| s.contains(i)));
    let joined = |at: &Vec<usize>| {
        slugs.iter().any(|s| {
            let from = source[s.end..at[0].max(s.end)].iter().collect::<String>();
            source[s.end - 1] == '-' && at[0] >= s.end && !from.contains(char::is_whitespace)
        })
    };
    if outside.is_empty() {
        Expected::LetThrough
    } else if outside.iter().all(joined) {
        Expected::Either
    } else {
        Expected::Refuse {
            across: outside.iter().all(across),
        }
    }
}

/// The words of the names, what stands between words, and whole slugs.
fn plain() -> impl Strategy<Value = Vec<Piece>> {
    let word = prop::sample::select(vec!["wharf", "pier", "old", "wharf0", "0", "x"]);
    let mark = prop::sample::select(vec![
        " ", " ", " ", "-", "_", "/", "/ ", ":", " :", "#", "?", ".", ". ", ".md ", "\n", "  ",
    ]);
    let slug = prop::sample::select(TITLES.map(|t| t.to_lowercase().replace(' ', "-")).to_vec());
    let address = (
        prop::sample::select(vec!["/", "x:", "x#", " ", ""]),
        slug.clone(),
    )
        .prop_map(|(mark, slug)| format!("{mark}{slug}"));
    // A word right beside a slug, on either side: what this is for.
    let close = prop::sample::select(vec![" ", " ", "-", "_", "/", "/ ", " :", "\n"]);
    let beside =
        (word.clone(), close, slug, any::<bool>()).prop_map(|(word, close, slug, after)| {
            if after {
                format!("/{slug}{close}{word}")
            } else {
                format!("{word}{close}{slug}.md ")
            }
        });
    let piece = prop_oneof![
        3 => word.prop_map(str::to_owned),
        3 => mark.prop_map(str::to_owned),
        1 => address,
        3 => beside,
    ];
    prop::collection::vec(piece, 1..8).prop_map(|pieces| vec![Piece::plain(&pieces.concat())])
}

/// Words and slugs among emphasis, tags, links, entities, `%XX` and characters
/// that are not seen, each of which can hide a match or bring two words together.
fn marked() -> impl Strategy<Value = Vec<Piece>> {
    let word = prop::sample::select(vec!["wharf", "pier", "old", "wharf0", "0", "s"]);
    let slug = prop::sample::select(TITLES.map(|t| t.to_lowercase().replace(' ', "-")).to_vec());
    let mark = prop::sample::select(vec![
        " ", " ", " ", "-", ", ", "/", "/ ", " :", "?", ".md ", " and ",
    ]);
    let coded = prop::sample::select(vec![
        Piece::new("%20", " ", "%20"),
        Piece::new("%2D", "-", "%2D"),
        Piece::new("%30", "0", "%30"),
        Piece::new("%73", "s", "%73"),
        Piece::new("&nbsp;", "&nbsp;", " "),
        Piece::new("\u{200b}", "", ""),
        Piece::new("\u{200b}", "", ""),
    ]);
    let around = prop::sample::select(vec![
        ("*", "*"),
        ("**", "**"),
        ("<b>", "</b>"),
        ("<i>", "</i>"),
    ]);
    let piece = prop_oneof![
        4 => word.clone().prop_map(|w| vec![Piece::plain(w)]),
        4 => mark.prop_map(|m| vec![Piece::plain(m)]),
        4 => slug.clone().prop_map(|s| vec![Piece::plain(&format!("/{s}"))]),
        1 => slug.clone().prop_map(|s| vec![Piece::plain(&format!(" {s}.md"))]),
        3 => coded.prop_map(|c| vec![c]),
        // Here the slug's first letter decides whether this is emphasis.
        1 => (slug.clone(), around.clone()).prop_map(|(s, (open, close))| {
            let file = Piece::plain(&format!("{s}.md"));
            vec![Piece::markup(open), file, Piece::markup(close)]
        }),
        2 => (word.clone(), around).prop_map(|(w, (open, close))| {
            vec![Piece::markup(open), Piece::plain(w), Piece::markup(close)]
        }),
        1 => (word.clone(), slug).prop_map(|(w, s)| {
            let address = Piece::markup(&format!("](/{s})"));
            vec![Piece::markup("["), Piece::plain(w), address]
        }),
        // A word first, so that the line begins no block of its own.
        1 => word.prop_map(|w| vec![Piece::new("\n", "\n", " "), Piece::plain(w)]),
    ];
    prop::collection::vec(piece, 2..9).prop_map(|groups| {
        let mut out = vec![Piece::plain("x ")];
        for group in groups {
            // Two runs of `*` side by side would be one run.
            let star = |p: Option<&Piece>| p.is_some_and(|p| p.source.starts_with('*'));
            if star(out.last()) && star(group.first()) {
                out.push(Piece::plain(" "));
            }
            out.extend(group);
        }
        out
    })
}

/// Over the same few thousand cases every time, or, for
/// `scripts/redactor-search.sh`, over new ones.
#[test]
fn the_scan_and_a_slow_count_agree_on_names_beside_slugs() {
    let checked = NAMES.map(|name| (name, wharves(&[name])));
    let mut config = crate::build::redact::conservation::config();
    config.cases = config.cases.max(10_000);
    let cases = config.cases as usize;
    let kinds = prop::sample::select(vec![Kind::Plain, Kind::Value, Kind::Markdown]);
    let texts = prop_oneof![
        plain().prop_map(|pieces| (Kind::Plain, pieces)),
        (kinds, marked()),
    ];
    let [refused, crossing, either] = [(); 3].map(|()| Cell::new(0_usize));
    let one_more = |count: &Cell<usize>| count.set(count.get() + 1);
    TestRunner::new(config)
        .run(&(0..NAMES.len(), texts), |(i, (kind, pieces))| {
            let (name, checked) = &checked[i];
            let text: String = pieces.iter().map(|p| p.source.as_str()).collect();
            let refuse = match expected(name, &pieces, kind) {
                Expected::LetThrough => false,
                Expected::Refuse { across } => {
                    one_more(&refused);
                    if across {
                        one_more(&crossing);
                    }
                    true
                }
                Expected::Either => {
                    one_more(&either);
                    return Ok(());
                }
            };
            prop_assert_eq!(
                finds(checked, name, &text, kind),
                refuse,
                "{} in {:?} {:?}",
                name,
                text,
                kind
            );
            Ok(())
        })
        .unwrap();
    let [refused, crossing, either] = [refused, crossing, either].map(|c| c.get());
    println!(
        "{cases} cases, {refused} to refuse, {crossing} only across an edge, {either} not compared"
    );
    assert!(
        crossing * 200 >= cases,
        "too few cases of the kind this is for"
    );
    assert!(refused * 10 <= cases * 9, "too few cases to let through");
    assert!(either * 100 <= cases, "too many cases not compared");
}
