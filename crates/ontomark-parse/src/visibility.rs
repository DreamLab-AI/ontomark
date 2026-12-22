//! The estate's one publication rule: is this page published?
//!
//! Three readers decide whether a page is public: the compiler
//! (`ontomark-compile`, which builds the published site), the declarative
//! profile of `ontomark-model` (ingest and grounding) and the WASM engine
//! (`ontomark-wasm`, the Obsidian plugin). They read frontmatter with
//! different YAML parsers, but they all call [`is_published`], so they cannot
//! disagree about a page whose fields they read alike.
//! This module does no I/O and has no dependency: each caller turns its own
//! parsed values into a [`Field`] and passes the page's path.
//!
//! # The rule
//!
//! It **fails closed**: a page is public only if nothing says otherwise.
//!
//! * The page's path, relative to its vault's root, must be publishable
//!   ([`publishable_path`]): no component starts with `.` (`.obsidian/`,
//!   `.trash/`), the first folder is not one of [`EXCLUDED_DIRS`]
//!   (`templates`, `bases`, `assets`, `journals`: not pages), and no folder
//!   is a held-back one (for the estate, [`HELD_BACK_DIRS`]: `_misc` and
//!   `misc`, at any depth).
//! * `public`, when present, must be the YAML boolean `true`.
//! * `visibility`, when present, must be the string `public`.
//! * A working page under vocabulary 3 must *state* `visibility: public`;
//!   every other page must state `public: true`.
//!
//! A value carrying an explicit YAML tag (`!!str public`, `!!bool true`) is
//! [`Field::Other`], whatever the tag says: a publication field is written
//! plainly or it does not publish.
//!
//! ```
//! use ontomark_parse::visibility::{is_published, Field, HELD_BACK_DIRS};
//!
//! let knowledge = |path, public| is_published(path, HELD_BACK_DIRS, public, Field::Absent, false);
//! assert!(knowledge("Topic.md", Field::Bool(true)));
//! assert!(!knowledge("Topic.md", Field::Text("true")));
//! assert!(!knowledge("misc/Topic.md", Field::Bool(true)));
//! assert!(!knowledge("journals/2031-02-03.md", Field::Bool(true)));
//! // A version 3 working page must state `visibility: public`.
//! assert!(is_published("Note.md", HELD_BACK_DIRS, Field::Absent, Field::Text("public"), true));
//! assert!(!is_published("Note.md", HELD_BACK_DIRS, Field::Bool(true), Field::Absent, true));
//! ```

/// A publication field as a page's frontmatter states it, read by the
/// caller's YAML parser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Field<'a> {
    /// The key is not there.
    Absent,
    /// An untagged YAML boolean.
    Bool(bool),
    /// An untagged YAML string: plain, quoted or block.
    Text(&'a str),
    /// Anything else: null, a number, a sequence, a mapping, or any value
    /// with an explicit tag.
    Other,
}

/// Top-level vault folders that hold no pages: editor scaffolding
/// (`templates`, `bases`), binaries (`assets`) and the daily notes
/// (`journals`), which are never published.
pub const EXCLUDED_DIRS: &[&str] = &["templates", "bases", "assets", "journals"];

/// Folders whose pages are loaded but never published (owner decision of
/// 2 September 2026).
pub const UNPUBLISHED_DIRS: &[&str] = &["_misc"];

/// Folders the published site holds back as well (`misc/`, the scratch tray
/// after the migration renamed `_misc`).
pub const SITE_HELD_BACK_DIRS: &[&str] = &["misc"];

/// Every folder the estate holds back, at any depth: [`UNPUBLISHED_DIRS`]
/// and [`SITE_HELD_BACK_DIRS`].
pub const HELD_BACK_DIRS: &[&str] = &["_misc", "misc"];

/// `true` when `path` (relative to the vault root, `/`- or `\`-separated)
/// may hold a published page: no component starts with `.`, the first folder
/// is not one of [`EXCLUDED_DIRS`], and no folder is in `held_back`.
#[must_use]
pub fn publishable_path<S: AsRef<str>>(path: &str, held_back: &[S]) -> bool {
    let parts: Vec<&str> = path
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    if parts.iter().any(|p| p.starts_with('.')) {
        return false;
    }
    let Some((_, dirs)) = parts.split_last() else {
        return false;
    };
    if dirs.first().is_some_and(|d| EXCLUDED_DIRS.contains(d)) {
        return false;
    }
    !dirs
        .iter()
        .any(|d| held_back.iter().any(|h| h.as_ref() == *d))
}

/// `true` when the fields `public` and `visibility` publish a page. With
/// `needs_visibility` (a working page under vocabulary 3) the page must state
/// `visibility: public`; otherwise it must state `public: true`. Either
/// field, when present, must say public.
#[must_use]
pub fn is_public(public: Field<'_>, visibility: Field<'_>, needs_visibility: bool) -> bool {
    let flag_says_public = public == Field::Bool(true);
    if public != Field::Absent && !flag_says_public {
        return false;
    }
    let visibility_says_public = visibility == Field::Text("public");
    if visibility != Field::Absent && !visibility_says_public {
        return false;
    }
    if needs_visibility {
        visibility_says_public
    } else {
        flag_says_public
    }
}

/// The one rule: `true` when a page at `path` (relative to its vault root)
/// with these fields is published. [`publishable_path`] and [`is_public`].
#[must_use]
pub fn is_published<S: AsRef<str>>(
    path: &str,
    held_back: &[S],
    public: Field<'_>,
    visibility: Field<'_>,
    needs_visibility: bool,
) -> bool {
    publishable_path(path, held_back) && is_public(public, visibility, needs_visibility)
}

impl crate::Value {
    /// This value as a publication [`Field`]: a boolean, a string, or
    /// [`Field::Other`]. (This crate's parser refuses a tagged value.)
    #[must_use]
    pub fn as_field(&self) -> Field<'_> {
        match self {
            Self::Bool(b) => Field::Bool(*b),
            Self::String(s) => Field::Text(s),
            _ => Field::Other,
        }
    }
}

/// `value` as a publication [`Field`]; [`Field::Absent`] for `None`.
#[must_use]
pub fn field(value: Option<&crate::Value>) -> Field<'_> {
    value.map_or(Field::Absent, crate::Value::as_field)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths() {
        for (path, ok) in [
            ("Topic.md", true),
            ("sub/Topic.md", true),
            ("templates.md", true),
            ("templates/T.md", false),
            ("journals/2031-02-03.md", false),
            ("sub/journals/x.md", true),
            (".obsidian/x.md", false),
            ("sub/.trash/x.md", false),
            ("misc/x.md", false),
            ("a/_misc/x.md", false),
            ("miscellany/x.md", true),
            ("", false),
        ] {
            assert_eq!(publishable_path(path, HELD_BACK_DIRS), ok, "{path}");
        }
    }

    #[test]
    fn fields() {
        use Field::{Absent, Bool, Other, Text};
        assert!(is_public(Bool(true), Absent, false));
        assert!(is_public(Bool(true), Text("public"), false));
        assert!(!is_public(Bool(true), Text("private"), false));
        assert!(!is_public(Bool(true), Other, false));
        assert!(!is_public(Text("true"), Absent, false));
        assert!(!is_public(Absent, Text("public"), false));
        assert!(is_public(Absent, Text("public"), true));
        assert!(!is_public(Bool(false), Text("public"), true));
        assert!(!is_public(Bool(true), Absent, true));
        assert!(!is_public(Other, Text("public"), true));
    }
}
