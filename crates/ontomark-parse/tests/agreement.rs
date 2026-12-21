//! The two-reading agreement: a page publishes only when this
//! crate's YAML reading and `serde_norway`'s both say public, as the compiler
//! decides it.
#![cfg(feature = "second-reading")]

use ontomark_parse::agreement::{is_public, is_published};
use ontomark_parse::visibility::HELD_BACK_DIRS;
use ontomark_parse::Document;

fn page(fields: &str) -> Document {
    Document::parse(format!("---\n{fields}---\nBody.\n"))
}

#[test]
fn agreeing_readings_publish_as_the_single_rule_does() {
    assert!(is_public(
        &page("public: true\n"),
        "public",
        Some("visibility"),
        false,
        false
    ));
    assert!(!is_public(
        &page("public: true\nvisibility: private\n"),
        "public",
        Some("visibility"),
        false,
        false
    ));
    assert!(!is_public(
        &page("public: \"true\"\n"),
        "public",
        Some("visibility"),
        false,
        false
    ));
    // The version 3 working rule needs a stated `visibility: public`.
    assert!(!is_public(
        &page("public: true\n"),
        "public",
        Some("visibility"),
        false,
        true
    ));
    assert!(is_public(
        &page("visibility: public\n"),
        "public",
        Some("visibility"),
        false,
        true
    ));
}

/// A control character inside an unrelated value: this crate's reader keeps
/// the page and reads `public: true`; `serde_norway` refuses the whole block.
/// The compiler would never load such a page as public, so neither may the
/// shared helper.
#[test]
fn a_page_the_second_reading_refuses_is_not_public() {
    let doc = page("public: true\nnote: \u{7f}\n");
    assert_eq!(
        ontomark_parse::visibility::field(doc.value("public")),
        ontomark_parse::visibility::Field::Bool(true),
        "premise: this crate's reading says public"
    );
    assert!(!is_public(&doc, "public", Some("visibility"), false, false));
    assert!(!is_published(
        "Note.md",
        HELD_BACK_DIRS,
        &doc,
        "public",
        Some("visibility"),
        false,
        false
    ));
}

#[test]
fn lenient_booleans_read_both_ways() {
    let doc = page("public: \"true\"\n");
    assert!(is_public(&doc, "public", None, true, false));
    assert!(!is_public(&doc, "public", None, false, false));
}

#[test]
fn a_held_back_path_is_not_published() {
    let doc = page("public: true\n");
    assert!(is_published(
        "Note.md",
        HELD_BACK_DIRS,
        &doc,
        "public",
        None,
        false,
        false
    ));
    assert!(!is_published(
        "misc/Note.md",
        HELD_BACK_DIRS,
        &doc,
        "public",
        None,
        false,
        false
    ));
}
