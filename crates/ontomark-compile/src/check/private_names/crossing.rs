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

const TITLES: [&str; 15] = [
    "Wharf Pier Old Wharf",
    "Wharf Old Pier Wharf",
    "Wharf0 Old Wharf",
    "Old Wharf Pier Old Wharf",
    "Pier Wharf",
    "Pier",
    "Old Wharf0 Wharf",
    "Zinc Café Old Cafe",
    "Cafe Café Zinc Café",
    "Old 港 Wharf Pier 港",
    "港 Wharf Pier Old",
    // Each begins as a code does that something in front of it opens.
    "3a Wharf Pier",
    "3 Pier Wharf",
    "58 Wharf Pier Old",
    "Copy Wharf Pier",
];

/// Names of one, two, three and four words, and with a `/` or a `:` in them.
const NAMES: [&str; 14] = [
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
    "café old cafe",
    "cafe café",
    "café",
    "pier 港",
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

/// What stands behind a slug can hide the slug's own name from the scan. That
/// must not make up for a name across an edge, whether of another slug or of the
/// same one.
#[test]
fn a_slug_whose_own_name_is_hidden_hides_no_other() {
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
    // Punctuation in place of the slug would end the emphasis here.
    let text = "see wh**arf-pier-old-wharf-pier.md**";
    look("wharf pier", &["Arf Pier Old Wharf Pier"], text, &marked);
    let text = "see /wharf-pier-old-wharf <b>pier</b> and <i></old-wharf-pier>";
    let titles = ["Wharf Pier Old Wharf", "Old Wharf Pier"];
    look("wharf pier", &titles, text, &marked);
    // The accent makes one letter with the end of the slug.
    for accent in ["\u{301}", "%CC%81", "\u{200b}\u{301}"] {
        let text = format!("see /zinc-café-old-cafe{accent} old cafe");
        look("café old cafe", &["Zinc Café Old Cafe"], &text, &plain);
        // Here that letter is the first of the name.
        let text = format!("see /é-old-cafe-e{accent} old cafe");
        look("é old cafe", &["É Old Cafe E"], &text, &plain);
    }
    // Only next to a letter is the hyphen read as a space.
    let text = "see pier-\u{200b}wharf-old-pier-wharf.md";
    look("pier wharf", &["Wharf Old Pier Wharf"], text, &plain);
    assert!(missed.is_empty(), "missed:\n{}", missed.join("\n"));
}

/// Before a slug, a hyphen and a character that is not seen, read as a space.
fn hyphens(lines: usize) -> String {
    "Some words and /old-wharf-pier here and x-\u{200b}old-wharf-pier.md there.\n".repeat(lines)
}

/// An accent directly behind each slug.
fn accents(lines: usize) -> String {
    "Some words and /old-wharf-pier here and /old-wharf-pier\u{301} there.\n".repeat(lines)
}

/// Behind each slug, two marks that change places when they are read.
fn marks(lines: usize) -> String {
    "Some words and /old-wharf-pier here and /old-wharf-pier\u{301}\u{316} there.\n".repeat(lines)
}

/// A slug inside an end tag, which any other character in it would make text.
fn tags(lines: usize) -> String {
    "Some words and /old-wharf-pier here and <i></old-wharf-pier> there.\n".repeat(lines)
}

/// Alone such a page passes; with a name across an edge at its start, in its
/// middle or at its end it does not.
#[test]
fn a_name_is_found_among_many_slugs_that_change_the_reading() {
    let alone = site(&["wharf pier"], &["Old Wharf Pier"], &[]);
    let titles = ["Old Wharf Pier", "Wharf Pier Old Wharf"];
    let checked = site(&["wharf pier"], &titles, &[]);
    for page in [hyphens, accents, marks, tags] {
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert!(!finds(&alone, "wharf pier", &page(20), kind), "{kind:?}");
            for line in [0, 10, 20] {
                let (before, after) = (page(line), page(20 - line));
                let text = format!("{before}See /wharf-pier-old-wharf pier.\n{after}");
                assert!(
                    finds(&checked, "wharf pier", &text, kind),
                    "{line} {kind:?}"
                );
            }
        }
    }
}

/// A name directly beside a slug, with nothing in between that is read, is
/// hidden by what the scan leaves of the slug only where the slug hides it.
#[test]
fn a_name_directly_beside_a_slug_is_found() {
    let mut wrong = Vec::new();
    for (title, text, found) in [
        (
            "Zinc 港 Wharf Pier 港",
            "see /zinc-港-wharf-pier-港**wharf** pier",
            true,
        ),
        (
            "Zinc 港 Wharf Pier 港",
            "see /zinc-港-wharf-pier-港\u{200b}wharf pier",
            true,
        ),
        (
            "港 Wharf Pier Zinc",
            "see wharf pier\u{200b}港-wharf-pier-zinc.md",
            true,
        ),
        (
            "港 Wharf Pier Zinc",
            "see wharf **pier**港-wharf-pier-zinc.md",
            true,
        ),
        (
            "Old Wharf Pier Old",
            "see /old-wharf-pier-old-**wharf** pier",
            true,
        ),
        (
            "Old Wharf Pier Old",
            "see /old-wharf-pier-old-\u{200b}wharf pier",
            true,
        ),
        (
            "Old Wharf Pier Old",
            "see wharf **pier**-old-wharf-pier-old.md",
            true,
        ),
        // Here the name is a part of a longer word.
        (
            "Old Wharf Pier Old",
            "see /old-wharf-pier-old**wharf** pier",
            false,
        ),
        (
            "Old Wharf Pier Old",
            "see /old-wharf-pier-old\u{200b}wharf pier",
            false,
        ),
        (
            "Old Wharf Pier Old",
            "see wharf **pier**old-wharf-pier-old.md",
            false,
        ),
        // An accent goes with the letter it stands on.
        (
            "Old Wharf Pier É",
            "see /old-wharf-pier-é**wharf** pier",
            false,
        ),
        (
            "Old Wharf Pier E\u{301}",
            "see /old-wharf-pier-e\u{301}**wharf** pier",
            false,
        ),
        // Written in another way than the title, it is no address of the page.
        (
            "Old Wharf Pier E\u{301}",
            "see /old-wharf-pier-é and x",
            true,
        ),
        // Nothing but the slug.
        (
            "Zinc 港 Wharf Pier 港",
            "see /zinc-港-wharf-pier-港**x** pier",
            false,
        ),
        (
            "Old Wharf Pier Old",
            "see /old-wharf-pier-old-**x** pier",
            false,
        ),
    ] {
        let checked = site(&["wharf pier"], &[title], &[]);
        for kind in [Kind::Value, Kind::Markdown] {
            if finds(&checked, "wharf pier", text, kind) != found {
                wrong.push(format!("{text:?} {kind:?}, want {found}"));
            }
        }
    }
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.join("\n"));
}

/// A code in front of a slug takes its first characters. What is left of the slug
/// must not make another code of it, one that is a letter or a digit.
#[test]
fn a_name_in_front_of_a_code_that_a_slug_ends_is_found() {
    let mut wrong = Vec::new();
    let plain = [Kind::Plain, Kind::Value, Kind::Markdown];
    let mut look = |titles: &[&str], text: &str, kinds: &[Kind], want: bool| {
        let checked = site(&["wharf pier"], titles, &[]);
        for kind in kinds.iter().copied() {
            if finds(&checked, "wharf pier", text, kind) != want {
                wrong.push(format!("{text:?} {kind:?}, want {want}"));
            }
        }
    };
    // Two digits, one, or none, as `%3a`, `%3-` and `%x`.
    let pairs = ["3a", "3d", "5b", "5c", "7b", "2d", "20", "3", "4", "a", "x"];
    // With and without what makes a code of `&#` and of `&`.
    let references = [
        "58", "x3a", "45", "x2d", "x", "x3", "5", "0", "copy", "nbsp", "amp", "co",
    ];
    for (open, starts) in [("%", &pairs[..]), ("&#", &references), ("&", &references)] {
        for start in starts {
            let title = format!("{start} Wharf Pier Zinc");
            let slug = format!("{start}-wharf-pier-zinc");
            look(
                &[&title],
                &format!("see wharf pier{open}{slug}.md"),
                &plain,
                true,
            );
            // Only HTML reads a code without its `;`, and only there is this a name.
            let text = format!("<p>wharf <b>pier</b>{open}{slug}.md</p>");
            look(&[&title], &text, &plain[1..], true);
            // Nothing but the slug.
            look(&[&title], &format!("see x{open}{slug}.md"), &plain, false);
            look(
                &[&title],
                &format!("<p>x{open}{slug}.md</p>"),
                &plain,
                false,
            );
        }
    }
    // A `0` and the last letter would make a white space of `&#x`, and the name
    // behind it is a part of a longer word.
    let text = "<p>&#x-wharf-pier-c<b>wharf</b> pier</p>";
    look(&["X Wharf Pier C"], text, &plain[1..], false);
    // A code behind a slug begins behind it.
    for (code, want) in [("%3a", true), ("%2d", true), ("%20", true), ("%61", false)] {
        let titles = ["Old Wharf Pier 3"];
        let text = format!("see /old-wharf-pier-3{code}wharf pier");
        let checked = site(&["wharf pier"], &titles, &[]);
        if finds(&checked, "wharf pier", &text, Kind::Plain) != want {
            wrong.push(format!("{text:?}, want {want}"));
        }
    }
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.join("\n"));
}

/// A slug that is all code excuses its own name, and none beside it.
#[test]
fn a_slug_that_is_all_code_is_excused_alone() {
    let checked = site(&["xfacade"], &["Xfacade"], &[]);
    for kind in [Kind::Value, Kind::Markdown] {
        assert!(!finds(&checked, "xfacade", "see &#xfacade; x", kind));
        assert!(finds(
            &checked,
            "xfacade",
            "see **xfa**cade&#xfacade; x",
            kind
        ));
        assert!(finds(
            &checked,
            "xfacade",
            "see &#xfacade;**xfa**cade x",
            kind
        ));
    }
}

/// `<x@old_pier.md>` is text: no mail address has a `_`. Without it the text would
/// be a link, whose own text would go on where the name in front ends.
#[test]
fn a_slug_that_makes_text_of_an_address_still_does() {
    let mut missed = Vec::new();
    let long_title = format!("Wharf Pier{}", " Old".repeat(16));
    for (title, slug) in [
        ("Old_Wharf Pier", "old_wharf-pier"),
        ("Old 港 Wharf Pier", "old-港-wharf-pier"),
        // A part of an address has at most 63 characters.
        (&long_title, &long_title.to_lowercase().replace(' ', "-")),
    ] {
        let checked = site(&["wharf pier"], &[title], &[]);
        for text in [
            format!("see wharf **pier**</{slug}>s"),
            format!("see wharf **pier**<x@{slug}.md>s"),
        ] {
            for kind in [Kind::Value, Kind::Markdown] {
                if !finds(&checked, "wharf pier", &text, kind) {
                    missed.push(format!("{text:?} {kind:?}"));
                }
            }
        }
    }
    assert!(missed.is_empty(), "missed:\n{}", missed.join("\n"));
}

/// Each of these is read as it is because of its length, or because of one
/// character that is no ASCII letter. The name in front is found all the same.
#[test]
fn a_slug_that_makes_or_breaks_markup_hides_no_name() {
    let mut wrong = Vec::new();
    let long = "Long ".repeat(8);
    let scheme = format!(
        "<{}-wharf-pier-zinc.md:x>s",
        "long-".repeat(8).trim_end_matches('-')
    );
    for (title, tail) in [
        // A link's scheme has at most 32 characters.
        (format!("{long}Wharf Pier Zinc"), scheme.as_str()),
        (
            "Old 港 Wharf Pier Zinc".into(),
            "<b old-港-wharf-pier-zinc.md>s",
        ),
        (
            "Old 港 Wharf Pier Zinc".into(),
            "<old-港-wharf-pier-zinc.md@x.org>s",
        ),
        // A part of a mail address ends in no hyphen, and is not empty.
        ("Old Wharf Pier Zinc".into(), "<x@old-.wharf-pier-zinc.md>s"),
        ("Old Wharf Pier Zinc".into(), "<x@old.-wharf-pier-zinc.md>s"),
        ("Old Wharf Pier Zinc".into(), "<x@old..wharf-pier-zinc.md>s"),
    ] {
        let checked = site(&["wharf pier"], &[&title], &[]);
        for kind in [Kind::Value, Kind::Markdown] {
            for (front, want) in [("wharf **pier**", true), ("x **y**", false)] {
                let text = format!("see {front}{tail} z");
                if finds(&checked, "wharf pier", &text, kind) != want {
                    wrong.push(format!("{text:?} {kind:?}"));
                }
            }
        }
    }
    // The `_` beside the hyphen in the slug ends the emphasis.
    let checked = site(&["wharf pier"], &["Old Wharf Pier Zinc"], &[]);
    for kind in [Kind::Value, Kind::Markdown] {
        let text = "wharf _pier/old_-wharf-pier-zinc x";
        if !finds(&checked, "wharf pier", text, kind) {
            wrong.push(format!("{text:?} {kind:?}"));
        }
    }
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.join("\n"));
}

/// A name inside one of several slugs is let through, and one that lies in two of
/// them, or in one and beside it, is not.
#[test]
fn several_slugs_in_one_text_excuse_only_what_is_inside_one() {
    let titles = [
        "Old Wharf Pier",
        "Wharf Pier",
        "Old Wharf Pier Zinc",
        "Zinc Old Wharf",
        "Pier Old",
    ];
    let mut wrong = Vec::new();
    for (name, text, want) in [
        ("wharf pier", "/old-wharf-pier /old-wharf-pier x", false),
        (
            "wharf pier",
            "/old-wharf-pier\u{200b}/old-wharf-pier",
            false,
        ),
        (
            "wharf pier",
            "/old-wharf-pier /old-wharf-pier wharf pier",
            true,
        ),
        (
            "wharf pier",
            "/wharf-pier /old-wharf-pier /old-wharf-pier-zinc",
            false,
        ),
        (
            "wharf pier",
            "/old-wharf-pier-zinc x/zinc-old-wharf pier",
            true,
        ),
        (
            "pier old",
            "/old-wharf-pier-\u{200b}old-wharf-pier.md",
            true,
        ),
        ("pier old", "/old-wharf-pier /pier-old", false),
        // Across two slugs, each of which holds the name.
        (
            "old wharf",
            "/old-wharf-pier /pier-old%20wharf-pier.md",
            true,
        ),
        ("old wharf", "/old-wharf-pier /zinc-old-wharf", false),
    ] {
        let checked = site(&[name], &titles, &[]);
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            if finds(&checked, name, text, kind) != want {
                wrong.push(format!("{name}: {text:?} {kind:?}, want {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.join("\n"));
}

/// The scan swaps the first and last letter of a slug in a copy of the text. A
/// name that only the copy has is not found, and one that the copy has lost is.
#[test]
fn a_name_is_never_looked_for_in_the_marked_copy() {
    let titles = ["Old Wharf Zinc", "Jld Pier Zinc", "Wharf Old Pier Wharf"];
    let mut wrong = Vec::new();
    for (name, text, want) in [
        // The copy has `jld-wharf-zinq` and `kld-pier-zinq`.
        ("jld wharf", "see /old-wharf-zinc x", false),
        ("wharf zinq", "see /old-wharf-zinc x", false),
        ("kld pier", "see /jld-pier-zinc x", false),
        // In the copy the first `old` is another word.
        ("old wharf", "see /old-wharf-zinc x", false),
        ("old wharf", "see /old-wharf-zinc old wharf", true),
        ("old wharf", "old wharf /old-wharf-zinc x", true),
        ("wharf zinc", "see /old-wharf-zinc wharf-zinc", true),
        ("wharf zinc", "see **wharf** zinc/old-wharf-zinc x", true),
        // Across the edge, where the copy has `pier-wharq` and `jharf-old`.
        ("wharf x", "see /wharf-old-pier-wharf x", true),
        ("x wharf", "see x wharf-old-pier-wharf.md", true),
        ("wharq x", "see /wharf-old-pier-wharf x", false),
        ("x jharf", "see x wharf-old-pier-wharf.md", false),
    ] {
        let checked = site(&[name], &titles, &[]);
        for kind in [Kind::Value, Kind::Markdown] {
            if finds(&checked, name, text, kind) != want {
                wrong.push(format!("{name}: {text:?} {kind:?}, want {want}"));
            }
        }
    }
    assert!(wrong.is_empty(), "wrong:\n{}", wrong.join("\n"));
}

/// `[oak-wharf-pier.md]` is a link only where that label is defined. What is left
/// of two slugs must not be one label.
#[test]
fn two_slugs_do_not_become_one_label() {
    let titles = ["Old Wharf Pier", "Oak Wharf Pier"];
    let checked = site(&["wharf pier"], &titles, &[]);
    for (label, want) in [("oak-wharf-pier", true), ("old-wharf-pier", false)] {
        let text = format!("x [{label}.md]s y\n\n[old-wharf-pier.md]: u\n");
        assert!(
            !finds(&checked, "wharf pier", &text, Kind::Markdown),
            "{text:?}"
        );
        // Behind a link its text goes on, and hides the name.
        let text = format!("wharf **pier**[{label}.md] y\n\n[old-wharf-pier.md]: u\n");
        assert_eq!(
            finds(&checked, "wharf pier", &text, Kind::Markdown),
            want,
            "{text:?}"
        );
    }
}

/// The accent of a letter that begins behind a separator is behind it too.
#[test]
fn a_slug_that_begins_with_an_accented_letter_passes() {
    let checked = site(&["é wharf"], &["É Wharf Zinc"], &[]);
    for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
        assert!(!finds(&checked, "é wharf", "see /é-wharf-zinc x", kind));
    }
}

/// End tags that are also a public slug: with another name each breaks the text,
/// so the marked copy does not read as the original does.
fn elements(lines: usize) -> String {
    "Some words and /strong here and <b>x</strong> there.\n".repeat(lines)
}

/// The warning says where and how much, quotes nothing, and changes no result.
#[test]
fn a_slow_page_warns_and_is_judged_as_any_other() {
    let titles = ["Old Wharf Pier", "Wharf Pier Old Wharf", "Strong"];
    let checked = site(&["wharf pier", "strong"], &titles, &[]);
    let scan = |file: &str, text: &str| {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join(file), text).unwrap();
        let warnings = std::sync::Mutex::new(Vec::new());
        let passed = checked.scan_files(dir.path(), |w| warnings.lock().unwrap().push(w));
        (passed.is_ok(), warnings.into_inner().unwrap())
    };
    let slow = elements(120);
    // Only the rendered text shows this one, and there the tags are read.
    let beside = format!("{slow}See **stro**ng.\n");
    let warning = |file: &str| {
        format!(
            "the last scan for private names is slow in {file}: it has read one text there \
             {SLOW_READINGS} times so far"
        )
    };
    // These need one reading each, however many slugs there are.
    for page in [hyphens, accents, marks, tags] {
        assert_eq!(scan("page.md", &page(200)), (true, vec![]));
    }
    assert_eq!(scan("page.md", &slow), (true, vec![warning("page.md")]));
    assert_eq!(scan("page.md", &beside), (false, vec![warning("page.md")]));
    // Such a path is no page's own, and the file is refused for it.
    let hidden = "(a file whose path holds a private name)";
    assert_eq!(scan("wharf pier.md", &slow), (false, vec![warning(hidden)]));
}

/// Only a slug that is the whole text has no edge, not one that begins it; and
/// a name in the form of a slug, which has a reading of its own, crosses too.
#[test]
fn a_name_that_ends_in_marks_is_found_across_the_edge() {
    for (name, title, text) in [
        ("wharf.md", "Wharfmd Wharf", "wharfmd-wharf.md"),
        ("wharf-pier/", "Wharf Pier", "see /wharf-pier/ x"),
    ] {
        let checked = site(&[name], &[title], &[]);
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert!(finds(&checked, name, text, kind), "{text:?} {kind:?}");
        }
    }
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
    // The scan's own character, where it could not be told from a separator.
    let name = "pier wharf\u{e000}";
    let checked = site(&[name], &["Old Pier Wharf"], &[]);
    for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
        let text = "see /old-pier-wharf\u{e000} x";
        assert!(finds(&checked, name, text, kind), "{kind:?}");
    }
    for name in ["wharf/?;pier", "wharf\u{e000}pier"] {
        let checked = wharves(&[name]);
        let text = format!("see /wharf-pier-old-{name}");
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert!(finds(&checked, name, &text, kind), "{text:?} {kind:?}");
        }
    }
}

/// A whole text that is a public value, or a file named after one, has only its
/// extension beside it, whatever the value has at its ends.
#[test]
fn a_whole_text_with_an_extension_excuses_all_but_the_extension() {
    for (name, title, text, want) in [
        ("wharf pier", "Old Wharf Pier", "old-wharf-pier.md", false),
        ("wharf pier", "2d Wharf Pier", "%2D /wharf-pier.md", false),
        (
            "wharf pier",
            "Old Wharf Pier",
            "?old-**wharf** pier!.json",
            false,
        ),
        ("pier.md", "Old Pier.md Pier", "old-pier-md-pier.md", true),
        // Here more than the extension stands behind it.
        (
            "wharf pier",
            "Old Wharf Pier",
            "old-wharf-pier.md [x](y)",
            false,
        ),
        (
            "wharf pier",
            "Old Wharf Pier",
            "x/old-wharf-pier.md wharf pier",
            true,
        ),
    ] {
        let checked = site(&[name], &[title], &[]);
        for kind in [Kind::Plain, Kind::Value, Kind::Markdown] {
            assert_eq!(finds(&checked, name, text, kind), want, "{text:?} {kind:?}");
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
    // An accent that makes no letter with the one before it belongs to it still.
    let word =
        |c: Option<&char>| c.is_some_and(|c| c.is_alphanumeric() || [ACCENT, BELOW].contains(c));
    // This script has no spaces, so its letters end no word and begin none.
    let hides = |inside: Option<&char>, beside: Option<&char>| {
        word(beside) && inside != Some(&'港') && beside != Some(&'港')
    };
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
        .filter(|i| *i == 0 || !hides(text.get(*i), text.get(i - 1)))
        .filter_map(|i| ends_at(i).map(|end| i..end))
        .filter(|place| !hides(text.get(place.end - 1), text.get(place.end)))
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
    // A slug keeps no letter but a to z.
    let slug_of = |title: &str| {
        let title = title.to_lowercase();
        let words = title.split(|c: char| !(c.is_ascii_lowercase() || c.is_ascii_digit()));
        words
            .filter(|w| !w.is_empty())
            .collect::<Vec<_>>()
            .join("-")
    };
    let slug = |part: &str| {
        TITLES.iter().any(|t| slug_of(t) == part)
            || (!part.contains(char::is_whitespace) && recased(part))
    };
    let whole: String = text.iter().collect();
    let bare = whole.strip_suffix(".md").unwrap_or(&whole);
    if !whole.contains('\n') && (slug(bare) || recased(bare)) {
        return std::iter::once(0..bare.chars().count()).collect();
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
            out.push(start..start + part.chars().count());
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

/// The combining acute accent.
const ACCENT: char = '\u{301}';

/// The combining grave accent below, which is read in front of [`ACCENT`].
const BELOW: char = '\u{316}';

/// The letters of the generator's words that make one with [`ACCENT`].
fn accented(c: char) -> Option<char> {
    match c {
        'e' => Some('é'),
        'r' => Some('ŕ'),
        _ => None,
    }
}

/// What the scan must do with a name in a text.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Expected {
    LetThrough,
    /// `across`: it is there only across the edge of a slug.
    /// `beside`: only outside the slugs, with one directly beside it that ends or
    /// begins with a hyphen or an unspaced letter.
    Refuse {
        across: bool,
        beside: bool,
    },
}

/// The places in the source of the characters that the rendered text shows.
fn pieces_read(pieces: &[Piece]) -> Vec<usize> {
    let mut start = 0;
    let mut out = Vec::new();
    for piece in pieces {
        let end = start + piece.source.chars().count();
        if !piece.shown.is_empty() {
            out.extend(start..end);
        }
        start = end;
    }
    out
}

fn expected(name: &str, pieces: &[Piece], kind: Kind) -> Expected {
    // Each reading's characters, with the first and last place in the source of
    // each: a letter and an accent behind it are read as one.
    type Reading = Vec<(char, (usize, usize))>;
    let mut source = Vec::new();
    let (mut decoded, mut shown): (Reading, Reading) = (Vec::new(), Vec::new());
    for piece in pieces {
        let start = source.len();
        source.extend(piece.source.chars());
        for (reading, text) in [(&mut decoded, &piece.decoded), (&mut shown, &piece.shown)] {
            for (i, c) in text.chars().enumerate() {
                let own = *text == piece.source;
                let at = start + if own { i } else { 0 };
                if let (Some((last, place)), ACCENT) = (reading.last_mut(), c) {
                    if let Some(letter) = accented(*last) {
                        *last = letter;
                        place.1 = at;
                        continue;
                    }
                }
                reading.push((c, (at, at)));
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
            let at: Vec<usize> = reading[place]
                .iter()
                .flat_map(|(_, at)| [at.0, at.1])
                .collect();
            if !slugs.iter().any(|s| at.iter().all(|i| s.contains(i))) {
                outside.push(at);
            }
        }
    }
    let across = |at: &Vec<usize>| slugs.iter().any(|s| at.iter().any(|i| s.contains(i)));
    // Only what is not read stands in between.
    let read = pieces_read(pieces);
    let touches = |at: &Vec<usize>| {
        let (from, to) = (at[0], at[at.len() - 1] + 1);
        let bare = |c: char| c == '-' || c == '港';
        slugs.iter().any(|s| {
            (s.end <= from
                && bare(source[s.end - 1])
                && !read.iter().any(|i| (s.end..from).contains(i)))
                || (to <= s.start
                    && bare(source[s.start])
                    && !read.iter().any(|i| (to..s.start).contains(i)))
        })
    };
    if outside.is_empty() {
        Expected::LetThrough
    } else {
        Expected::Refuse {
            across: outside.iter().all(across),
            beside: outside.iter().all(|at| !across(at) && touches(at)),
        }
    }
}

/// The words of the names, what stands between words, and whole slugs.
fn plain() -> impl Strategy<Value = Vec<Piece>> {
    let word = prop::sample::select(vec!["wharf", "pier", "old", "wharf0", "0", "x", "港"]);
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
    let word = prop::sample::select(vec!["wharf", "pier", "old", "wharf0", "0", "s", "港"]);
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

/// A name directly beside a slug, on either side, with nothing in between but
/// what is not read, and which of [`NAMES`] it is. The slug's edge is a letter, a
/// hyphen or an unspaced letter.
fn directly_beside() -> impl Strategy<Value = (usize, Vec<Piece>)> {
    let name = prop::sample::select(vec![0_usize, 1, 2, 2, 3, 4]);
    let slug = prop::sample::select(TITLES.map(|t| t.to_lowercase().replace(' ', "-")).to_vec());
    let hyphen = prop::sample::select(vec!["", "", "-"]);
    let unseen = prop::sample::select(vec![
        Piece::new("\u{200b}", "", ""),
        Piece::markup("<b></b>"),
        Piece::markup("<!-- x -->"),
    ]);
    let word = prop::sample::select(vec!["", " ", " pier", "s", "-", "港"]);
    (name, slug, hyphen, unseen, word, any::<bool>()).prop_map(
        |(i, slug, hyphen, unseen, word, after)| {
            let name = NAMES[i];
            let pieces = if after {
                let slug = Piece::plain(&format!("/{slug}{hyphen}"));
                [slug, unseen, Piece::plain(name), Piece::plain(word)]
            } else {
                let slug = Piece::plain(&format!("{hyphen}{slug}.md"));
                [Piece::plain(word), Piece::plain(name), unseen, slug]
            };
            let pieces = std::iter::once(Piece::plain("x ")).chain(pieces);
            (i, pieces.collect())
        },
    )
}

/// A name in front of a code that takes the first characters of a slug, and which
/// of [`NAMES`] it is. HTML reads a code without its `;`, and Markdown does not.
fn coded_slug() -> impl Strategy<Value = (usize, Vec<Piece>)> {
    let name = prop::sample::select(vec![0_usize, 1, 2, 2, 2, 3, 4]);
    let code = prop::sample::select(vec![
        ("%3a", ":", "%3a", "-wharf-pier"),
        ("%3", "%3", "%3", "-pier-wharf"),
        ("&#58", "&#58", ":", "-wharf-pier-old"),
        ("&#3", "&#3", "\u{3}", "-pier-wharf"),
        ("&copy", "&copy", "©", "-wharf-pier"),
    ]);
    let after = prop::sample::select(vec!["", " ", " pier", " wharf pier"]);
    (name, code, after, any::<bool>(), any::<bool>()).prop_map(
        |(i, (code, decoded, shown, rest), after, html, split)| {
            let mut pieces = vec![if html {
                Piece::markup("<p>")
            } else {
                Piece::plain("x ")
            }];
            match NAMES[i].split_once(' ') {
                Some((first, rest)) if split => pieces.extend([
                    Piece::plain(&format!("{first} ")),
                    Piece::markup("<b>"),
                    Piece::plain(rest),
                    Piece::markup("</b>"),
                ]),
                _ => pieces.push(Piece::plain(NAMES[i])),
            }
            pieces.extend([
                Piece::new(code, decoded, if html { shown } else { code }),
                Piece::plain(&format!("{rest}.md{after}")),
            ]);
            (i, pieces)
        },
    )
}

/// Words and slugs with accents, written as one character or as two, and an
/// accent directly behind every other slug.
fn with_accents() -> impl Strategy<Value = Vec<Piece>> {
    let word = prop::sample::select(vec!["café", "cafe", "cafe", "old", "zinc", "pier"]);
    let slug = prop::sample::select(TITLES.map(|t| t.to_lowercase().replace(' ', "-")).to_vec());
    let accent = prop::sample::select(vec![
        None,
        None,
        None,
        Some(Piece::plain("\u{301}")),
        Some(Piece::plain("\u{301}")),
        Some(Piece::new("%CC%81", "\u{301}", "%CC%81")),
        Some(Piece::plain("\u{301}\u{316}")),
    ]);
    let mark = prop::sample::select(vec![" ", " ", " ", " ", "-", "/", ", ", " and "]);
    let piece = prop_oneof![
        3 => (word, accent.clone()).prop_map(|(w, a)| (w.to_owned(), a)),
        3 => mark.prop_map(|m| (m.to_owned(), None)),
        3 => (slug.clone(), accent.clone()).prop_map(|(s, a)| (format!("/{s}"), a)),
        // The name goes on behind the slug.
        1 => slug.prop_map(|s| (format!("/{s}"), Some(Piece::plain("\u{301} old cafe")))),
    ];
    prop::collection::vec(piece, 2..9).prop_map(|pieces| {
        let pieces = pieces
            .into_iter()
            .flat_map(|(text, accent)| [Some(Piece::plain(&text)), accent]);
        std::iter::once(Piece::plain("x "))
            .chain(pieces.flatten())
            .collect()
    })
}

/// Over the same few thousand cases every time, or, for
/// `scripts/redactor-search.sh`, over new ones.
#[test]
fn the_scan_and_a_slow_count_agree_on_names_beside_slugs() {
    let checked = NAMES.map(|name| (name, wharves(&[name])));
    let mut config = crate::build::redact::conservation::config();
    config.cases = config.cases.max(15_000);
    let cases = config.cases as usize;
    let kinds = prop::sample::select(vec![Kind::Plain, Kind::Value, Kind::Markdown]);
    let any = 0..NAMES.len();
    let has_accent = (0..NAMES.len())
        .filter(|i| !NAMES[*i].is_ascii())
        .collect::<Vec<_>>();
    let accented = prop_oneof![prop::sample::select(has_accent), any.clone()];
    let texts = prop_oneof![
        3 => (any.clone(), plain()).prop_map(|(i, pieces)| (Kind::Plain, (i, pieces))),
        3 => (kinds.clone(), (any.clone(), marked())),
        3 => (kinds.clone(), (accented, with_accents())),
        1 => (kinds.clone(), directly_beside()),
        1 => (kinds, coded_slug()),
    ];
    let [refused, crossing, accents, beside] = [(); 4].map(|()| Cell::new(0_usize));
    let one_more = |count: &Cell<usize>| count.set(count.get() + 1);
    TestRunner::new(config)
        .run(&texts, |(kind, (i, pieces))| {
            let (name, checked) = &checked[i];
            let text: String = pieces.iter().map(|p| p.source.as_str()).collect();
            let refuse = match expected(name, &pieces, kind) {
                Expected::LetThrough => false,
                Expected::Refuse {
                    across,
                    beside: near,
                } => {
                    one_more(&refused);
                    if near {
                        one_more(&beside);
                    }
                    if across {
                        one_more(&crossing);
                        if text.contains(ACCENT) || text.contains("%CC%81") {
                            one_more(&accents);
                        }
                    }
                    true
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
    let [refused, crossing, accents, beside] =
        [refused, crossing, accents, beside].map(|c| c.get());
    println!(
        "{cases} cases, {refused} to refuse, {crossing} only across an edge, \
         {accents} of them with an accent, {beside} only directly beside a slug"
    );
    assert!(
        crossing * 250 >= cases,
        "too few cases of the kind this is for"
    );
    assert!(accents * 400 >= cases, "too few of them with an accent");
    assert!(refused * 10 <= cases * 9, "too few cases to let through");
    assert!(beside * 200 >= cases, "too few with a name beside a slug");
}

/// What can stand around a slug, each with a place for the slug and one for what
/// is in front of it and behind it. A label is defined below.
const AROUND: [&str; 86] = [
    "{A}/{S}{B}",
    "{A}{S}.md{B}",
    // Codes that the slug goes on with, or that follow it.
    "{A}%{S}.md{B}",
    "{A}%c3%{S}.md{B}",
    "{A}%0{S}.md{B}",
    "{A}&{S}.md{B}",
    "{A}&{S}.md;{B}",
    "{A}&#{S}.md{B}",
    "{A}/x&#{S};{B}",
    "{A}/{S}%3a{B}",
    "{A}/{S}%2d{B}",
    "{A}/{S}%41{B}",
    "{A}/{S}%cc%81{B}",
    "{A}/{S}&#58{B}",
    "{A}/{S}&#58;{B}",
    "{A}/{S}&#x3a{B}",
    "{A}/{S}&#x41;{B}",
    "{A}/{S}&copy{B}",
    "{A}/{S}&copy;{B}",
    "{A}/{S}&shy;{B}",
    "{A}/{S}&#x200b;{B}",
    "{A}/{S};{B}",
    // Tags, addresses and comments.
    "{A}</{S}>{B}",
    "{A}</{S}.md>{B}",
    "{A}<{S}.md>{B}",
    "{A}<{S}.md:x>{B}",
    "{A}<{S}.md:>{B}",
    "{A}<y:{S}>{B}",
    "{A}<y:/{S}>{B}",
    "{A}<{S}.md@x.org>{B}",
    "{A}<x@{S}.md>{B}",
    "{A}<x@y.org/{S}>{B}",
    "{A}<b {S}.md>{B}",
    "{A}<b {S}.md=1>{B}",
    "{A}<b x=/{S}>{B}",
    "{A}<b x=\"/{S}\">{B}",
    "{A}<b x='/{S}'>{B}",
    "{A}<b x=\"/{S}\" y>{B}",
    "{A}<b/{S}.md>{B}",
    "{A}<br /{S}>{B}",
    "{A}<a href=/{S}>{B}</a>",
    "{A}<!--{S}.md-->{B}",
    "{A}<!-- /{S} -->{B}",
    "{A}<!-- /{S}-->{B}",
    "{A}<?{S}.md?>{B}",
    "{A}<!{S}.md>{B}",
    "{A}<!X{S}.md>{B}",
    "{A}<![CDATA[/{S}]]>{B}",
    // Links, labels and notes.
    "{A}[](/{S}){B}",
    "{A}[](</{S}>){B}",
    "{A}[](/{S} \"t\"){B}",
    "{A}[](/x \"/{S}\"){B}",
    "{A}![](/{S}){B}",
    "{A}[z](/{S}){B}",
    "{A}[{S}.md]{B}\n\n[{S}.md]: u",
    "{A}[z][{S}.md]{B}\n\n[{S}.md]: u",
    "{A}[z][{S}.md]{B}\n\n[old-wharf-pier.md]: u",
    "{A}[z][{S}.md]{B}\n\n[Old-Wharf-Pier-Zinc.md]: u",
    "{A}[^{S}.md]{B}\n\n[^{S}.md]: u",
    "{A}[^{S}.md]{B}",
    "{A}[[{S}.md]]{B}",
    "{A}[[/{S}|z]]{B}",
    "{A}[[x#{S}]]{B}",
    "{A}![[{S}.md]]{B}",
    // Code, emphasis, and marks that the site alone reads.
    "{A}`/{S}`{B}",
    "{A}``/{S}`{B}",
    "{A}$/{S}${B}",
    "{A}%%/{S}%%{B}",
    "{A}=={S}.md=={B}",
    "{A}~~{S}.md~~{B}",
    "{A}*{S}.md*{B}",
    "{A}**/{S}**{B}",
    "{A}_{S}.md_{B}",
    "{A}__{S}.md__{B}",
    "{A}\\{S}.md{B}",
    "{A}\\/{S}{B}",
    // Characters that are not seen, and others.
    "{A}\u{200b}{S}.md{B}",
    "{A}\u{200b}/{S}\u{200b}{B}",
    "{A}/{S}\u{301}{B}",
    "{A}x:{S}{B}",
    "{A}x#{S}{B}",
    "{A}({S}.md){B}",
    "{A}|/{S}|{B}",
    // A second slug with the same letters at its ends.
    "{A}/{S}/old-wharf-pier{B}",
    "{A}old-wharf-pier.md\u{200b}/{S}{B}",
    "{A}[{S}.md][ald-wharf-pier-zinc.md]{B}\n\n[{S}.md]: u",
];

/// Slugs that hold `wharf pier`, with `wharf` away from the first letter and from
/// what a code takes.
const HOLDERS: [&str; 48] = [
    "old-wharf-pier-zinc",
    "old_wharf-pier-zinc",
    "old-_wharf-pier-zinc",
    "old_-wharf-pier-zinc",
    "old--wharf-pier-zinc",
    "old-.wharf-pier-zinc",
    "old.-wharf-pier-zinc",
    "old..wharf-pier-zinc",
    "old.wharf-pier-zinc",
    "old-港-wharf-pier-zinc",
    "old-é-wharf-pier-zinc",
    "港-wharf-pier-zinc",
    "é-wharf-pier-é",
    "가-wharf-pier-각",
    "old-wharf-pier-港",
    "old-wharf-pier-zinc-",
    "-old-wharf-pier-zinc",
    "_old-wharf-pier-zinc",
    "old-wharf-pier-zinc_",
    "long-long-long-long-long-long-long-long-wharf-pier-zinc",
    "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx-wharf-pier-zinc",
    "9-wharf-pier-9",
    "3a-wharf-pier-zinc",
    "3-wharf-pier-zinc",
    "2d-wharf-pier-zinc",
    "20-wharf-pier-zinc",
    "41-wharf-pier-zinc",
    "c3-wharf-pier-zinc",
    "a9-wharf-pier-zinc",
    "58-wharf-pier-zinc",
    "x3a-wharf-pier-zinc",
    "x-wharf-pier-c",
    "x3-wharf-pier-a",
    "copy-wharf-pier-zinc",
    "copyright-wharf-pier-zinc",
    "amp-wharf-pier-zinc",
    "nbsp-wharf-pier-zinc",
    "notin-wharf-pier-zinc",
    "lt-wharf-pier-zinc",
    "shy-wharf-pier-zinc",
    "0-wharf-pier-0",
    "58.wharf-pier-zinc",
    "copy_wharf-pier-zinc",
    "3a_wharf-pier-zinc",
    "j-wharf-pier-q",
    "old-wharf-pier-zinc-3",
    "old-wharf-pier",
    "old-wharf-pier-x",
];

/// What stands in front of a slug and behind it: a name with or without markup in
/// it, half of one, what the slug can open or close, and a second copy of the
/// slug's words, `{W}`, that is no slug.
const BESIDE: [(&str, &str); 26] = [
    ("wharf **pier**", "s"),
    ("wharf <b>pier</b>", "s"),
    ("wharf pier", "s"),
    ("wharf **pier**", " x"),
    ("wharf pier", " x"),
    ("x", "**wharf** pier"),
    ("x", "<b>wharf</b> pier"),
    ("x", "wharf pier"),
    ("x ", "**wharf** pier"),
    ("x", "\u{200b}wharf pier"),
    ("wharf _pier ", " x"),
    ("wharf _pier", " x"),
    ("x _wharf pier ", " x"),
    ("x ", " wharf_ pier"),
    ("x ", " wharf pier_ y"),
    ("wharf <!--pier ", " x"),
    ("wharf `pier ", " x"),
    ("x ", " x"),
    ("x wharf", "pier"),
    ("x {W}", " x"),
    ("x ", "{W} x"),
    ("x [{W}", "](/x) x"),
    ("x <!-- {W}", " --> x"),
    ("x <b y=\"{W}", "\"> x"),
    ("x [{W}", "] x"),
    ("x `{W}", "` {W}"),
];

/// Over texts with a slug in each of these places. What is wanted comes from the
/// same text with the name inside the slug spoilt: a name that is still found
/// stands outside it, and is refused.
#[test]
fn a_name_that_is_there_without_the_slugs_own_is_refused() {
    let names = ["wharf pier", "old wharf pier", "wharf pier zinc"];
    let sites: Vec<Vec<Checked>> = HOLDERS
        .iter()
        .map(|slug| {
            let words = slug.split(['-', '_', '.']).filter(|w| !w.is_empty());
            let title: Vec<String> = words
                .map(|w| {
                    let first = w.chars().next().unwrap();
                    format!("{}{}", first.to_uppercase(), &w[first.len_utf8()..])
                })
                .collect();
            let title = title.join(" ");
            let titles = [title.as_str(), "Old Wharf Pier", "Ald Wharf Pier Zinc"];
            names
                .iter()
                .map(|name| site(&[name], &titles, &[]))
                .collect()
        })
        .collect();
    let mut config = crate::build::redact::conservation::config();
    config.cases = config.cases.max(15_000);
    let cases = config.cases;
    let kinds = prop::sample::select(vec![Kind::Plain, Kind::Value, Kind::Markdown]);
    let lines = prop::sample::select(vec!["see {T} y", "<p>see {T} y</p>", "{T}", "- a {T}\n- b"]);
    let texts = (
        (kinds, 0..names.len(), 0..HOLDERS.len()),
        (0..AROUND.len(), 0..AROUND.len(), any::<bool>()),
        (0..BESIDE.len(), lines),
    );
    let [refused, excused, over] = [(); 3].map(|()| Cell::new(0_usize));
    let one_more = |count: &Cell<usize>| count.set(count.get() + 1);
    TestRunner::new(config)
        .run(
            &texts,
            |((kind, name, slug), (around, second, two), (beside, line))| {
                let checked = &sites[slug][name];
                let (name, slug) = (names[name], HOLDERS[slug]);
                let (front, behind) = BESIDE[beside];
                let put = |around: &str| {
                    let (around, below) = around.split_once("\n\n").unwrap_or((around, ""));
                    let text = line.replace("{T}", around);
                    if below.is_empty() {
                        text
                    } else {
                        format!("{text}\n\n{below}")
                    }
                };
                // In half of the texts what follows the slug has a second one.
                let inner = AROUND[second].split("\n\n").next().unwrap();
                let inner = inner.replace("{A}", "").replace("{B}", behind);
                let text = put(AROUND[around])
                    .replace("{A}", front)
                    .replace("{B}", if two { &inner } else { behind });
                let text = text.replace("{W}", &slug.replace(['-', '_'], " "));
                // A second copy of the words has the name; its slug is spoilt alone.
                let spoilt = |t: &str| t.replace("wharf", "qharf");
                let mut without = text.replace("{S}", &spoilt(slug));
                for other in [
                    "old-wharf-pier.md",
                    "/old-wharf-pier",
                    "[ald-wharf-pier-zinc",
                ] {
                    without = without.replace(other, &spoilt(other));
                }
                let without = without.replace("[Old-Wharf-", "[Old-Qharf-");
                let text = text.replace("{S}", slug);
                let want = finds(checked, name, &without, kind);
                let found = finds(checked, name, &text, kind);
                prop_assert!(found || !want, "missed: {} in {:?} {:?}", name, text, kind);
                one_more(match (want, found) {
                    (true, _) => &refused,
                    (_, false) => &excused,
                    (_, true) => &over,
                });
                Ok(())
            },
        )
        .unwrap();
    let [refused, excused, over] = [refused, excused, over].map(|c| c.get());
    println!(
        "{cases} cases: {refused} refused, {excused} let through, {over} refused with the name \
         in what is no address, or in a slug without a place"
    );
    assert!(refused > 2_000 && excused > 2_000);
}
