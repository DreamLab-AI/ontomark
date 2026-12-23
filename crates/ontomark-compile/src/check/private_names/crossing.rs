//! The last scan and a private name that lies across the edge of a public slug.
//!
//! The scan excuses a public page's slug in an address. It must not excuse a
//! name that is partly in the slug and partly beside it. [`expected`] decides
//! that a second time, slowly and with none of the scan's code: it lists every
//! place of the name and every place of a slug, and asks whether each of the
//! first lies inside one of the second.

use std::cell::Cell;
use std::ops::Range;

use proptest::prelude::*;
use proptest::test_runner::TestRunner;

use super::tests::vault;
use super::*;
use crate::input::page::VaultKind;

const TITLES: [&str; 6] = [
    "Wharf Pier Old Wharf",
    "Wharf Old Pier Wharf",
    "Wharf0 Old Wharf",
    "Old Wharf Pier Old Wharf",
    "Pier Wharf",
    "Pier",
];

/// Names of one, two, three and four words, and with a `/` or a `:` in them.
const NAMES: [&str; 9] = [
    "wharf",
    "pier",
    "wharf pier",
    "pier wharf",
    "old wharf pier",
    "wharf pier old wharf",
    "wharf/pier",
    "wharf/ pier",
    "wharf :0",
];

/// Public pages whose slugs hold and touch the words of the private `names`.
fn wharves(names: &[&str]) -> Checked {
    let titles = [
        "Wharf Pier Old Wharf",
        "Wharf Old Pier Wharf",
        "Wharf0 Old Wharf",
        "Old Wharf Pier Old Wharf",
        "Pier Wharf",
        "Pier",
    ];
    let page = |public: bool| format!("---\ntype: Class\npublic: {public}\n---\nx\n");
    let k = vault(
        VaultKind::Knowledge,
        &titles
            .map(|t| (t, page(true)))
            .each_ref()
            .map(|(t, p)| (*t, p.as_str())),
    );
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
        .unexpected(text, kind)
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

/// Whether the scan must report `name` in `text`, and whether it is only there
/// across the edge of a slug.
fn expected(name: &str, text: &str) -> (bool, bool) {
    let text: Vec<char> = text.chars().collect();
    let slugs = slugs_in(name, &text);
    let mut outside = places_of(name, &text);
    outside.retain(|p| !slugs.iter().any(|s| s.start <= p.start && p.end <= s.end));
    let touches = |p: &Range<usize>| slugs.iter().any(|s| s.start < p.end && p.start < s.end);
    (
        !outside.is_empty(),
        !outside.is_empty() && outside.iter().all(touches),
    )
}

/// The words of the names, what stands between words, and whole slugs.
fn text() -> impl Strategy<Value = String> {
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
    prop::collection::vec(piece, 1..8).prop_map(|pieces| pieces.concat())
}

/// Over the same few thousand cases every time, or, for
/// `scripts/redactor-search.sh`, over new ones.
#[test]
fn the_scan_and_a_slow_count_agree_on_names_beside_slugs() {
    let checked = NAMES.map(|name| (name, wharves(&[name])));
    let mut config = crate::build::redact::conservation::config();
    config.cases = config.cases.max(5_000);
    let cases = config.cases as usize;
    let (refused, crossing) = (Cell::new(0_usize), Cell::new(0_usize));
    TestRunner::new(config)
        .run(&(0..NAMES.len(), text()), |(i, text)| {
            let (name, checked) = &checked[i];
            let (refuse, only_across) = expected(name, &text);
            refused.set(refused.get() + usize::from(refuse));
            crossing.set(crossing.get() + usize::from(only_across));
            prop_assert_eq!(
                finds(checked, name, &text, Kind::Plain),
                refuse,
                "{} in {:?}",
                name,
                text
            );
            Ok(())
        })
        .unwrap();
    let (refused, crossing) = (refused.get(), crossing.get());
    println!("{cases} cases, {refused} to refuse, {crossing} only across an edge");
    assert!(
        crossing * 200 >= cases,
        "too few cases of the kind this is for"
    );
    assert!(refused * 10 <= cases * 9, "too few cases to let through");
}
