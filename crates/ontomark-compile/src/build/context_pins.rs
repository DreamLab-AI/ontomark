//! The corpus's pins on its versioned JSON-LD contexts
//! (`ontology/contexts.sha256`).
//!
//! A versioned context URL (`context/v3.jsonld`, `ns/v3.jsonld`, …) must never
//! change its bytes once published. Those bytes depend on ontomark **and** on
//! the corpus's vocabulary (its relation and scalar keys), so ontomark's own
//! test (`crates/ontomark-cli/tests/context_v3_pin.rs`) can pin the producer
//! for one vocabulary but cannot see a corpus whose vocabulary changes. The
//! check that binds is the corpus's: a file it commits, in `sha256sum` format,
//! listing the digest each published context must keep:
//!
//! ```text
//! # ontology/contexts.sha256
//! c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  context/v3.jsonld
//! c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  ns/v3.jsonld
//! ```
//!
//! `ontomark build` compares every listed path with the bytes it is about to
//! write and refuses with `CONTEXT_PIN_MISMATCH`, writing nothing, when one
//! differs or is not written at all. A file that cannot be read as such a
//! list refuses too.
//!
//! # Opting in
//!
//! A corpus opts in by writing `context_pins: required` at the top level of
//! its `ontology/vocabulary.yaml`. From then on an absent pin file, or one
//! that pins nothing, refuses the build with `CONTEXT_PINS_MISSING`: deleting
//! the file no longer switches the check off. The file must
//! then list **exactly** the contexts the build writes: one it writes and
//! the file leaves out refuses with `CONTEXT_PINS_INCOMPLETE`, and one the
//! file lists that the build does not write refuses with
//! `CONTEXT_PIN_MISMATCH`, so a file pinning a single path
//! cannot leave the others unchecked.
//!
//! # What protects the marker and the file
//!
//! Nothing in the build can: a commit that deletes the marker, empties the
//! file and changes the vocabulary together passes, because the build reads
//! only what that commit leaves. Protecting the two files from unreviewed
//! change is a matter for the corpus repository's settings: a `CODEOWNERS`
//! entry for `ontology/vocabulary.yaml` and `ontology/contexts.sha256`, and a
//! branch protection rule on the default branch that requires a code owner's
//! review. ontomark cannot enforce either. The marker sits
//! in the vocabulary because the vocabulary is what moves the contexts' bytes,
//! so a change that removes the marker is a change to the very file a review
//! of a context change reads. Without the marker the file is compared when it
//! exists and nothing is required; the digests are still recorded in
//! `.generation.json`'s `artifacts`, for a consumer to compare against what it
//! already serves.

use std::fmt;
use std::path::Path;

use sha2::{Digest, Sha256};

/// Where a corpus keeps its pins, relative to the repository root.
pub const PIN_FILE: &str = "ontology/contexts.sha256";

/// Why the build refused over a context pin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextPinError {
    /// The pin file exists but a line is not `<64 hex>  <path>`.
    Malformed {
        /// The 1-based line number.
        line: usize,
    },
    /// The pin file could not be read.
    Unreadable(String),
    /// The corpus requires pins (`context_pins: required`) and the pin file
    /// is absent or pins nothing.
    Missing {
        /// `true` when the file exists but lists no pin.
        empty: bool,
    },
    /// The corpus requires pins and the pin file does not list every context
    /// the build writes: under `required` it must list exactly that set.
    Unpinned {
        /// The output paths written and not pinned, sorted.
        paths: Vec<String>,
    },
    /// A pinned context would be written with other bytes, or not at all.
    Mismatch {
        /// The output path, e.g. `context/v3.jsonld`.
        path: String,
        /// The pinned sha256.
        pinned: String,
        /// The sha256 of what the build would write, `None` when it writes
        /// nothing at that path.
        built: Option<String>,
    },
}

impl fmt::Display for ContextPinError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Malformed { line } => write!(
                f,
                "CONTEXT_PIN_MISMATCH: {PIN_FILE} line {line} is not `<sha256 hex>  <path>`; \
                 no bundle written"
            ),
            Self::Unreadable(why) => write!(
                f,
                "CONTEXT_PIN_MISMATCH: {PIN_FILE} cannot be read ({why}); no bundle written"
            ),
            Self::Missing { empty } => write!(
                f,
                "CONTEXT_PINS_MISSING: the vocabulary says `context_pins: required` but \
                 {PIN_FILE} {}; commit the sha256 of every published context \
                 (`sha256sum` format, paths as written under --out) or remove the marker \
                 in a reviewed change; no bundle written",
                if *empty { "pins nothing" } else { "is absent" }
            ),
            Self::Unpinned { paths } => write!(
                f,
                "CONTEXT_PINS_INCOMPLETE: the vocabulary says `context_pins: required` but \
                 {PIN_FILE} does not pin {}; under `required` it lists exactly the contexts \
                 the build writes; no bundle written",
                paths.join(", ")
            ),
            Self::Mismatch {
                path,
                pinned,
                built: Some(built),
            } => write!(
                f,
                "CONTEXT_PIN_MISMATCH: {path} would change its published bytes (pinned \
                 sha256 {pinned}, built {built}); a versioned context never changes: add a \
                 new context version, or revert the vocabulary change that moved it; no \
                 bundle written"
            ),
            Self::Mismatch {
                path,
                pinned,
                built: None,
            } => write!(
                f,
                "CONTEXT_PIN_MISMATCH: {path} is pinned (sha256 {pinned}) but this build does \
                 not write it; no bundle written"
            ),
        }
    }
}

impl std::error::Error for ContextPinError {}

/// The `(digest, path)` pairs of a pin file's text, comments and blank lines
/// skipped.
///
/// # Errors
/// [`ContextPinError::Malformed`] naming the first line that is not a pin.
pub fn parse(text: &str) -> Result<Vec<(String, String)>, ContextPinError> {
    let mut pins = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let malformed = || ContextPinError::Malformed { line: i + 1 };
        let (digest, path) = trimmed.split_once("  ").ok_or_else(malformed)?;
        let digest = digest.trim();
        let path = path.trim().trim_start_matches('*');
        if digest.len() != 64 || !digest.bytes().all(|b| b.is_ascii_hexdigit()) || path.is_empty() {
            return Err(malformed());
        }
        pins.push((digest.to_ascii_lowercase(), path.to_owned()));
    }
    Ok(pins)
}

/// Compare the corpus's pins under `repo_root` with the contexts the build
/// is about to write (`(output path, bytes)`). `required` is the corpus's
/// opt-in (`context_pins: required` in its vocabulary).
///
/// # Errors
/// The first [`ContextPinError`] met. With no pin file: `Ok` when not
/// `required`, else [`ContextPinError::Missing`].
pub fn check(
    repo_root: &Path,
    contexts: &[(&str, String)],
    required: bool,
) -> Result<(), ContextPinError> {
    let file = repo_root.join(PIN_FILE);
    let text = match std::fs::read_to_string(&file) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            return if required {
                Err(ContextPinError::Missing { empty: false })
            } else {
                Ok(())
            };
        }
        Err(e) => return Err(ContextPinError::Unreadable(e.to_string())),
    };
    let pins = parse(&text)?;
    if required && pins.is_empty() {
        return Err(ContextPinError::Missing { empty: true });
    }
    if required {
        // Exactly the set the build writes: a context left off the list
        // would stay unchecked (and an extra one is a mismatch below).
        let pinned: std::collections::BTreeSet<&str> =
            pins.iter().map(|(_, p)| p.as_str()).collect();
        let mut unpinned: Vec<String> = contexts
            .iter()
            .map(|(p, _)| *p)
            .filter(|p| !pinned.contains(p))
            .map(str::to_owned)
            .collect();
        unpinned.sort();
        unpinned.dedup();
        if !unpinned.is_empty() {
            return Err(ContextPinError::Unpinned { paths: unpinned });
        }
    }
    for (pinned, path) in pins {
        let built = contexts
            .iter()
            .find(|(p, _)| *p == path)
            .map(|(_, bytes)| hex::encode(Sha256::digest(bytes.as_bytes())));
        if built.as_deref() != Some(pinned.as_str()) {
            return Err(ContextPinError::Mismatch {
                path,
                pinned,
                built,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pin_file_reads_as_sha256sum_does() {
        let pins = parse(&format!(
            "# comment\n\n{}  context/v3.jsonld\n{} *ns/v3.jsonld\n",
            "A".repeat(64),
            "b".repeat(64)
        ));
        assert_eq!(
            pins,
            Err(ContextPinError::Malformed { line: 4 }),
            "one space is not the sha256sum separator"
        );
        let pins = parse(&format!("{}  context/v3.jsonld\n", "A".repeat(64))).unwrap();
        assert_eq!(pins, [("a".repeat(64), "context/v3.jsonld".to_owned())]);
        assert!(parse("abc  context/v3.jsonld\n").is_err());
        assert!(parse(&format!("{}  \n", "a".repeat(64))).is_err());
    }

    #[test]
    fn no_pin_file_is_nothing_to_compare_unless_the_corpus_requires_pins() {
        let dir = tempfile::tempdir().unwrap();
        let contexts = [("context/v3.jsonld", "{}".to_owned())];
        assert_eq!(check(dir.path(), &contexts, false), Ok(()));
        assert_eq!(
            check(dir.path(), &contexts, true),
            Err(ContextPinError::Missing { empty: false })
        );
        std::fs::create_dir_all(dir.path().join("ontology")).unwrap();
        std::fs::write(dir.path().join(PIN_FILE), "# nothing\n").unwrap();
        assert_eq!(check(dir.path(), &contexts, false), Ok(()));
        assert_eq!(
            check(dir.path(), &contexts, true),
            Err(ContextPinError::Missing { empty: true })
        );
    }

    /// Under `required` a pin file listing one path would leave every other
    /// context unchecked. It
    /// must list exactly the contexts the build writes.
    #[test]
    fn required_pins_list_exactly_the_contexts_the_build_writes() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("ontology")).unwrap();
        let contexts = [
            ("context/v3.jsonld", "{\"a\":1}".to_owned()),
            ("ns/v3.jsonld", "{\"a\":1}".to_owned()),
        ];
        let digest = hex::encode(Sha256::digest(contexts[0].1.as_bytes()));
        let write = |lines: &[&str]| {
            let text: String = lines.iter().map(|p| format!("{digest}  {p}\n")).collect();
            std::fs::write(dir.path().join(PIN_FILE), text).unwrap();
        };
        write(&["context/v3.jsonld"]);
        assert_eq!(
            check(dir.path(), &contexts, true),
            Err(ContextPinError::Unpinned {
                paths: vec!["ns/v3.jsonld".to_owned()]
            }),
            "a context the build writes and the file does not pin"
        );
        // Without the marker a partial file still compares what it lists.
        assert_eq!(check(dir.path(), &contexts, false), Ok(()));
        write(&["context/v3.jsonld", "ns/v3.jsonld", "context/v9.jsonld"]);
        assert!(
            matches!(
                check(dir.path(), &contexts, true),
                Err(ContextPinError::Mismatch { built: None, .. })
            ),
            "a pinned context the build does not write"
        );
        write(&["context/v3.jsonld", "ns/v3.jsonld"]);
        assert_eq!(check(dir.path(), &contexts, true), Ok(()));
    }
}
