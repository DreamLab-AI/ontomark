//! The estate's publication rule under **two YAML readings**.
//!
//! [`crate::visibility`] is one rule over [`Field`]s, but a [`Field`] comes
//! from a YAML reader, and the compiler reads each page twice: with this
//! crate's lossless reader and with `serde_norway` (a `libyaml` port), and
//! publishes only when **both** readings say public
//! (`ontomark-compile`, `check::v3::state::decide_public`). A page the two
//! readers read differently (a control character that `libyaml` refuses, an
//! anchor or tag this crate refuses, a duplicate key) therefore never
//! publishes there.
//!
//! The functions here give the model and the WASM engine the same agreement,
//! from the page's source text, so they can no longer be wider than the
//! compiler. The second reading is the page's frontmatter block parsed as one
//! YAML document; a block that does not parse as a mapping reads every
//! publication field as [`Field::Other`], so the page is not public.
//!
//! Needs the `second-reading` feature (it adds `serde_norway`, a pure-Rust
//! dependency that builds for `wasm32-unknown-unknown`).
//!
//! ```
//! use ontomark_parse::{agreement, visibility::HELD_BACK_DIRS, Document};
//!
//! let page = |fields: &str| Document::parse(format!("---\n{fields}---\n"));
//! let public = |doc: &Document| agreement::is_public(doc, "public", Some("visibility"), false, false);
//! assert!(public(&page("public: true\n")));
//! // This crate reads `public: true` here; `serde_norway` refuses the block.
//! assert!(!public(&page("public: true\nnote: \u{7f}\n")));
//! assert!(!agreement::is_published(
//!     "misc/Note.md", HELD_BACK_DIRS, &page("public: true\n"), "public", None, false, false,
//! ));
//! ```

use crate::visibility::{self, Field};
use crate::Document;

/// A publication field read by `serde_norway`, owning its text.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Owned {
    Absent,
    Bool(bool),
    Text(String),
    Other,
}

impl Owned {
    fn field(&self) -> Field<'_> {
        match self {
            Self::Absent => Field::Absent,
            Self::Bool(b) => Field::Bool(*b),
            Self::Text(s) => Field::Text(s),
            Self::Other => Field::Other,
        }
    }
}

/// `serde_norway`'s reading of one key of the page's frontmatter block.
fn norway_field(parsed: Option<&serde_norway::Value>, key: &str) -> Owned {
    let Some(value) = parsed else {
        return Owned::Absent;
    };
    // A block that is not a mapping, or does not parse, holds no readable
    // field: fail closed.
    let Some(map) = value.as_mapping() else {
        return Owned::Other;
    };
    match map.get(key) {
        None => Owned::Absent,
        Some(serde_norway::Value::Bool(b)) => Owned::Bool(*b),
        Some(serde_norway::Value::String(s)) => Owned::Text(s.clone()),
        Some(_) => Owned::Other,
    }
}

/// The page's frontmatter as `serde_norway` reads it: `None` for a page with
/// no frontmatter block, `Some(Null)` for an empty one and for one that does
/// not parse (which then reads as [`Owned::Other`]).
fn norway_block(doc: &Document) -> Option<serde_norway::Value> {
    let fm = doc.frontmatter()?;
    let text = fm.content.slice(doc.source());
    if text.trim().is_empty() {
        return Some(serde_norway::Value::Mapping(serde_norway::Mapping::new()));
    }
    Some(serde_norway::from_str(text).unwrap_or(serde_norway::Value::Null))
}

/// A `"true"`/`"false"` text read as a boolean, for a profile whose pages
/// were written by a tool that quotes booleans (`lenient_booleans`). Any
/// other field is unchanged.
#[must_use]
pub fn lenient(field: Field<'_>) -> Field<'_> {
    match field {
        Field::Text(s) => match s.trim().to_ascii_lowercase().as_str() {
            "true" => Field::Bool(true),
            "false" => Field::Bool(false),
            _ => Field::Other,
        },
        other => other,
    }
}

/// [`visibility::is_public`] for the page's `public_key` and `visibility_key`
/// fields, read by this crate **and** by `serde_norway`: public only when both
/// readings say public. `lenient_booleans` reads the text `true`/`false` as a
/// boolean in `public_key`; `needs_visibility` makes `visibility: public` the
/// publishing field (a version 3 working page).
#[must_use]
pub fn is_public(
    doc: &Document,
    public_key: &str,
    visibility_key: Option<&str>,
    lenient_booleans: bool,
    needs_visibility: bool,
) -> bool {
    let adjust = |f| if lenient_booleans { lenient(f) } else { f };
    let visibility_of = |key: &str| visibility::field(doc.value(key));
    let first = visibility::is_public(
        adjust(visibility::field(doc.value(public_key))),
        visibility_key.map_or(Field::Absent, visibility_of),
        needs_visibility,
    );
    if !first {
        return false;
    }
    let block = norway_block(doc);
    let public = norway_field(block.as_ref(), public_key);
    let visibility = visibility_key.map_or(Owned::Absent, |k| norway_field(block.as_ref(), k));
    visibility::is_public(adjust(public.field()), visibility.field(), needs_visibility)
}

/// [`visibility::is_published`] under both readings: [`visibility::publishable_path`]
/// for `path` (relative to its vault's root) and [`is_public`].
#[must_use]
pub fn is_published<S: AsRef<str>>(
    path: &str,
    held_back: &[S],
    doc: &Document,
    public_key: &str,
    visibility_key: Option<&str>,
    lenient_booleans: bool,
    needs_visibility: bool,
) -> bool {
    visibility::publishable_path(path, held_back)
        && is_public(
            doc,
            public_key,
            visibility_key,
            lenient_booleans,
            needs_visibility,
        )
}
