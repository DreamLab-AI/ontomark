//! The private names a corpus allows in its public text
//! (`ontology/allowed-private-names.yaml`).
//!
//! `ontomark gate` fails when a public page's free text holds the title or an
//! alias of a page that is not public (`check::private_names`). Many such
//! names are ordinary words or public products. The corpus's owner allows one
//! by listing it, exactly as written, with a reason and the date of the
//! decision:
//!
//! ```yaml
//! # ontology/allowed-private-names.yaml: PRIVATE. Never staged, published or logged.
//! version: 1
//! allowed:
//!   - name: soundcheck            # the exact title or alias, letter case included
//!     reason: an ordinary word
//!     date: 2026-12-22
//! ```
//!
//! The file says which private pages exist, so it is private data. It lives in
//! the corpus, no build reads or stages it, and nothing printed quotes it: an
//! entry is reported by its number.

use std::path::Path;

use serde::Deserialize;

/// Where a corpus keeps its list, relative to the repository root.
pub const ALLOWED_FILE: &str = "ontology/allowed-private-names.yaml";

/// The only format version this release reads.
pub const VERSION: u32 = 1;

/// One allowed name.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowedName {
    /// The private title or alias, exactly as it is written.
    pub name: String,
    /// Why it may appear in public text.
    pub reason: String,
    /// When that was decided, `YYYY-MM-DD`.
    pub date: String,
}

/// The whole list.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowedNames {
    /// The format version: [`VERSION`].
    pub version: u32,
    /// The entries.
    #[serde(default)]
    pub allowed: Vec<AllowedName>,
}

impl Default for AllowedNames {
    fn default() -> Self {
        Self {
            version: VERSION,
            allowed: Vec::new(),
        }
    }
}

// Not derived: a debug print must not say the names.
impl std::fmt::Debug for AllowedNames {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AllowedNames({} entries, withheld)", self.allowed.len())
    }
}

/// Why the list could not be used. The message never quotes the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum AllowedNamesError {
    /// The file exists and could not be read.
    #[error("ALLOWED_PRIVATE_NAMES_UNREADABLE: {ALLOWED_FILE} could not be read ({0})")]
    Unreadable(String),
    /// The file is not a version 1 list.
    #[error(
        "ALLOWED_PRIVATE_NAMES_MALFORMED: {ALLOWED_FILE} is not a version {VERSION} list of \
         entries with a name, a reason and a date (line {0})"
    )]
    Malformed(usize),
    /// An entry cannot be used.
    #[error("ALLOWED_PRIVATE_NAMES_MALFORMED: {ALLOWED_FILE}: entry {entry} {why}")]
    BadEntry {
        /// The 1-based entry number.
        entry: usize,
        /// What is wrong with it.
        why: &'static str,
    },
}

impl AllowedNames {
    /// Read a list from YAML text.
    ///
    /// # Errors
    /// [`AllowedNamesError::Malformed`] or [`AllowedNamesError::BadEntry`].
    pub fn parse(text: &str) -> Result<Self, AllowedNamesError> {
        let list: Self = serde_norway::from_str(text)
            .map_err(|e| AllowedNamesError::Malformed(e.location().map_or(0, |l| l.line())))?;
        if list.version != VERSION {
            return Err(AllowedNamesError::Malformed(0));
        }
        let mut seen = std::collections::HashSet::new();
        for (i, e) in list.allowed.iter().enumerate() {
            let why = if e.name.trim().is_empty() || e.name.trim() != e.name {
                "has an empty name, or one with white space around it"
            } else if e.reason.trim().is_empty() {
                "has no reason"
            } else if !is_date(&e.date) {
                "has a date that is not a calendar date, YYYY-MM-DD"
            } else if !seen.insert(e.name.as_str()) {
                "repeats an earlier entry"
            } else {
                continue;
            };
            return Err(AllowedNamesError::BadEntry { entry: i + 1, why });
        }
        Ok(list)
    }

    /// The list of the corpus at `repo_root`; empty when it has none.
    ///
    /// # Errors
    /// A file that exists and cannot be read or parsed.
    pub fn discover(repo_root: &Path) -> Result<Self, AllowedNamesError> {
        match std::fs::read_to_string(repo_root.join(ALLOWED_FILE)) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(AllowedNamesError::Unreadable(e.kind().to_string())),
        }
    }
}

/// `YYYY-MM-DD`, and a day that month has.
fn is_date(s: &str) -> bool {
    crate::input::page::journal_date(s).is_some()
        && crate::input::time::parse_utc_seconds(&format!("{s}T00:00:00Z")).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_date_must_exist() {
        assert!(is_date("2028-02-29"));
        for bad in [
            "2027-02-29",
            "2026-04-31",
            "2026-00-10",
            "26-01-01",
            "2026-1-1",
            "",
        ] {
            assert!(!is_date(bad), "{bad}");
        }
    }

    #[test]
    fn a_debug_print_withholds_the_names() {
        let list = AllowedNames::parse(
            "version: 1\nallowed:\n  - {name: Quiet Lantern, reason: r, date: 2026-12-22}\n",
        )
        .unwrap();
        assert!(!format!("{list:?}").contains("Lantern"));
    }
}
