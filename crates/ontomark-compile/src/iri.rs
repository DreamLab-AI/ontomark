//! Author-supplied text as an IRI that can be written in RDF.
//!
//! A page's own identifiers (`resource`, `page_resource`, the IRI its `slug`
//! forms) are never encoded: [`identity_iri_error`] says why one is not an
//! IRI, `ontomark validate` reports it as `INVALID_IDENTITY_IRI`, and the build
//! refuses, because an identifier that silently changed would be a different
//! class.
//!
//! A page's `sources`, `statements` and `supersedes` carry URLs as authors
//! pasted them, and a pasted URL is often not a valid IRI: a listing such as
//! `https://papers.example.org/list?author[0]=17` has unescaped square
//! brackets, and SICI-form DOIs can carry `<` and `>`. Written between angle
//! brackets in Turtle such a value is outside the `IRIREF` production, and a
//! strict parser refuses the whole file. [`encode_iri`] is the one place a
//! value becomes an IRI, so every serialisation (Turtle, JSON-LD, the page API)
//! sees the same, valid, text.
//!
//! The rules, in order:
//!
//! 1. A value that is already a valid absolute IRI (RFC 3987, as judged by
//!    [`oxiri`]) is returned **byte for byte**. Nothing already valid, and
//!    nothing already percent-encoded, is touched.
//! 2. Otherwise each character the grammar forbids (space, `<`, `>`, `"`,
//!    `{`, `}`, `|`, `\`, `^`, `` ` ``, and `[` or `]` anywhere but an IPv6
//!    host) is percent-encoded by [`percent_encoding`], as UTF-8. A `%` that
//!    does not begin a two-digit escape is written `%25`. Existing escapes are
//!    left alone, so encoding is idempotent and never double-encodes.
//! 3. A space is encoded only in a hierarchical IRI (`scheme://…`). Anywhere
//!    else a space means the text is a title or a citation, not a URL, and it
//!    is refused ([`IriError::Whitespace`]).
//! 4. The result must parse as an absolute IRI, or the value is refused.
//!
//! ```
//! use ontomark_compile::iri::encode_iri;
//!
//! assert_eq!(
//!     encode_iri("https://papers.example.org/list?author[0]=17").unwrap(),
//!     "https://papers.example.org/list?author%5B0%5D=17",
//! );
//! // Already valid: unchanged, byte for byte.
//! assert_eq!(encode_iri("https://example.org/a%5B0%5D").unwrap(), "https://example.org/a%5B0%5D");
//! assert!(encode_iri("not an iri").is_err());
//! ```

use percent_encoding::{utf8_percent_encode, AsciiSet, CONTROLS};

/// Why a value cannot be an IRI.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IriError {
    /// There is no scheme (`scheme:` followed by something), so the text is
    /// not an absolute IRI.
    NoScheme,
    /// The text contains whitespace and is not a hierarchical (`scheme://`)
    /// IRI, so it is a title or citation rather than a URL.
    Whitespace,
    /// The text contains a control character, which has no escape in an IRI.
    Control,
    /// The text is still not a valid IRI after encoding; the message is the
    /// parser's reason.
    Invalid(String),
}

impl std::fmt::Display for IriError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoScheme => f.write_str("it has no scheme, so it is not an absolute IRI"),
            Self::Whitespace => f.write_str("it contains whitespace and is not a `scheme://` URL"),
            Self::Control => f.write_str("it contains a control character"),
            Self::Invalid(why) => write!(f, "it is not a valid IRI even when encoded ({why})"),
        }
    }
}

impl std::error::Error for IriError {}

/// The characters RFC 3987 does not allow in the path, query or fragment and
/// that Turtle's `IRIREF` forbids (plus `%`, handled separately, and the
/// space). `[` and `]` are in the set; the authority is kept out of it.
const ENCODE: &AsciiSet = &CONTROLS
    .add(b' ')
    .add(b'"')
    .add(b'<')
    .add(b'>')
    .add(b'\\')
    .add(b'^')
    .add(b'`')
    .add(b'{')
    .add(b'|')
    .add(b'}')
    .add(b'[')
    .add(b']');

/// The valid absolute IRI for `text`, encoding what the grammar forbids (see
/// the [module](self) for the rules). A valid IRI is returned unchanged;
/// surrounding whitespace is trimmed first.
///
/// # Errors
///
/// An [`IriError`] naming why the text cannot be made an IRI.
pub fn encode_iri(text: &str) -> Result<String, IriError> {
    let text = text.trim();
    let Some((scheme, rest)) = text.split_once(':') else {
        return Err(IriError::NoScheme);
    };
    if !rest.is_empty() && oxiri::Iri::parse(text).is_ok() {
        return Ok(text.to_owned());
    }
    let scheme_ok = scheme
        .chars()
        .next()
        .is_some_and(|c| c.is_ascii_alphabetic())
        && scheme
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
    if !scheme_ok || rest.is_empty() {
        return Err(IriError::NoScheme);
    }
    if text.chars().any(char::is_control) {
        return Err(IriError::Control);
    }
    let hierarchical = rest.starts_with("//");
    if !hierarchical && text.chars().any(char::is_whitespace) {
        return Err(IriError::Whitespace);
    }
    // Where the authority ends: brackets there delimit an IPv6 literal.
    let authority_end = if hierarchical {
        let after = &rest[2..];
        scheme.len() + 1 + 2 + after.find(['/', '?', '#']).unwrap_or(after.len())
    } else {
        0
    };
    let bytes = text.as_bytes();
    let mut out = String::with_capacity(text.len() + 8);
    for (i, c) in text.char_indices() {
        if c == '%' {
            let escape = bytes.get(i + 1).is_some_and(u8::is_ascii_hexdigit)
                && bytes.get(i + 2).is_some_and(u8::is_ascii_hexdigit);
            out.push_str(if escape { "%" } else { "%25" });
        } else if !c.is_ascii() || i < authority_end {
            // Non-ASCII is a legal `ucschar`; the authority is never encoded
            // (an IPv6 literal needs its brackets) and is judged below.
            out.push(c);
        } else {
            let mut buf = [0u8; 4];
            out.extend(utf8_percent_encode(c.encode_utf8(&mut buf), ENCODE));
        }
    }
    match oxiri::Iri::parse(out.as_str()) {
        Ok(_) => Ok(out),
        Err(e) => Err(IriError::Invalid(e.to_string())),
    }
}

/// Whether [`encode_iri`] can make `text` an IRI.
#[must_use]
pub fn is_encodable_iri(text: &str) -> bool {
    encode_iri(text).is_ok()
}

/// Why `text`, exactly as written, is not a valid absolute IRI, or `None`
/// when it is one. Nothing is trimmed or encoded: this is the check for an
/// identifier a page owns (`resource`, `page_resource`, the IRI its `slug`
/// forms), which must never silently change. A cited URL goes through
/// [`encode_iri`] instead.
#[must_use]
pub fn identity_iri_error(text: &str) -> Option<String> {
    if text.chars().any(char::is_whitespace) {
        return Some("it contains whitespace".to_owned());
    }
    match oxiri::Iri::parse(text) {
        Ok(_) => None,
        Err(e) => Some(e.to_string()),
    }
}

/// Whether `text` is written as a URL (`scheme://…`) and so is a claim to be
/// an IRI rather than a title or citation. A value like this that
/// [`encode_iri`] refuses is an error in the page, not free text.
#[must_use]
pub fn looks_like_url(text: &str) -> bool {
    text.trim().split_once(':').is_some_and(|(scheme, rest)| {
        rest.starts_with("//")
            && scheme
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}
