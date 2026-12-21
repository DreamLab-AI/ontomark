//! Retired non-public pages: the corpus's tombstone list
//! (`ontology/retired-pages.yaml`).
//!
//! The redaction rule removes a reference only when its target resolves to a
//! page that is not public. A page that was deleted or renamed no longer
//! resolves, so every public reference to it would be published as written,
//! its name and IRI included. A corpus keeps the names and IRIs of its
//! retired non-public pages in a file it commits, and the resolver treats each
//! as a page that is not public:
//!
//! ```yaml
//! # ontology/retired-pages.yaml: PRIVATE. Never staged, published or logged.
//! version: 1
//! retired:
//!   - name: Old Prototype            # the page's file stem (or title) when it was retired
//!     vault: knowledge               # knowledge | working; optional (both when absent)
//!     title: Old Prototype Notes     # optional, when it differed from the file stem
//!     aliases: [Prototype Zero]      # optional
//!     iris: [urn:ngm:class:old-prototype]   # optional: resource / page_resource
//!     retired: 2026-12-21            # optional, free text
//!     note: deleted in abc1234       # optional, free text
//! ```
//!
//! A name a current page carries is that page's: a retired name reused by a
//! new public page is public again, and an IRI a public page holds is never
//! private. `ontomark retired propose` reads the git history and proposes
//! entries for a human to review; it never writes this file.
//!
//! The file is itself private data. It is not a page (it is YAML outside both
//! vaults), so no build stages it, and the adversarial test asserts that no
//! published file holds any of its entries.

use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::input::page::VaultKind;

/// Where a corpus keeps its tombstone list, relative to the repository root.
pub const RETIRED_FILE: &str = "ontology/retired-pages.yaml";

/// The only format version this build reads.
pub const VERSION: u32 = 1;

/// One retired page.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RetiredPage {
    /// The page's file stem, or its title, when it was retired.
    pub name: String,
    /// The vault it lived in: `knowledge` or `working`. Absent: either.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vault: Option<String>,
    /// Its title, when it differed from `name`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Its aliases.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub aliases: Vec<String>,
    /// Its identity IRIs (`resource`, `page_resource`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub iris: Vec<String>,
    /// When it was retired (free text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retired: Option<String>,
    /// Anything a reviewer should know (free text).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
}

impl RetiredPage {
    /// Every name the page was known by: `name`, `title` and the aliases,
    /// trimmed, without empties.
    #[must_use]
    pub fn names(&self) -> Vec<String> {
        std::iter::once(self.name.as_str())
            .chain(self.title.as_deref())
            .chain(self.aliases.iter().map(String::as_str))
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_owned)
            .collect()
    }

    /// The vault the entry is limited to, when it names one.
    #[must_use]
    pub fn vault_kind(&self) -> Option<VaultKind> {
        match self.vault.as_deref().map(str::trim) {
            Some("knowledge") => Some(VaultKind::Knowledge),
            Some("working") => Some(VaultKind::Working),
            _ => None,
        }
    }
}

/// The whole tombstone list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Retired {
    /// The format version: [`VERSION`].
    pub version: u32,
    /// The retired pages.
    #[serde(default)]
    pub retired: Vec<RetiredPage>,
}

/// Why the tombstone list could not be used. The message never quotes the
/// file's contents: they are private.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RetiredError {
    /// The file exists and could not be read.
    #[error("RETIRED_PAGES_UNREADABLE: {path} could not be read ({reason})")]
    Unreadable {
        /// The file.
        path: String,
        /// The I/O error, without contents.
        reason: String,
    },
    /// The file is not a version 1 tombstone list.
    #[error(
        "RETIRED_PAGES_MALFORMED: {path} is not a version {VERSION} tombstone list (line {line})"
    )]
    Malformed {
        /// The file.
        path: String,
        /// The 1-based line the YAML reader stopped at, 0 when unknown.
        line: usize,
    },
    /// An entry with an empty `name`, or a `vault` that is neither
    /// `knowledge` nor `working`.
    #[error(
        "RETIRED_PAGES_MALFORMED: {path}: entry {entry} has an empty name or an unknown vault"
    )]
    BadEntry {
        /// The file.
        path: String,
        /// The 1-based entry number.
        entry: usize,
    },
}

impl Retired {
    /// Read a tombstone list from YAML text. `path` names the file in errors.
    ///
    /// # Errors
    /// [`RetiredError::Malformed`] or [`RetiredError::BadEntry`].
    pub fn parse(text: &str, path: &str) -> Result<Self, RetiredError> {
        let parsed: Self = serde_norway::from_str(text).map_err(|e| RetiredError::Malformed {
            path: path.to_owned(),
            line: e.location().map_or(0, |l| l.line()),
        })?;
        if parsed.version != VERSION {
            return Err(RetiredError::Malformed {
                path: path.to_owned(),
                line: 0,
            });
        }
        for (i, entry) in parsed.retired.iter().enumerate() {
            let bad_vault = entry.vault.is_some() && entry.vault_kind().is_none();
            if entry.name.trim().is_empty() || bad_vault {
                return Err(RetiredError::BadEntry {
                    path: path.to_owned(),
                    entry: i + 1,
                });
            }
        }
        Ok(parsed)
    }

    /// The corpus's list at `<repo_root>/ontology/retired-pages.yaml`, or an
    /// empty list when the file does not exist.
    ///
    /// # Errors
    /// A file that exists and cannot be read or parsed: the build must not
    /// go on without the names it lists (fail closed).
    pub fn discover(repo_root: &Path) -> Result<Self, RetiredError> {
        Self::load(&repo_root.join(RETIRED_FILE))
    }

    /// The list at `path`, or an empty list when the file does not exist.
    ///
    /// # Errors
    /// As [`Retired::discover`].
    pub fn load(path: &Path) -> Result<Self, RetiredError> {
        let shown = path.display().to_string();
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text, &shown),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self {
                version: VERSION,
                retired: Vec::new(),
            }),
            Err(e) => Err(RetiredError::Unreadable {
                path: shown,
                reason: e.kind().to_string(),
            }),
        }
    }

    /// `true` when the list names nothing.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.retired.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_reads_and_an_absent_file_is_empty() {
        let list = Retired::parse(
            "version: 1\nretired:\n  - name: Old Prototype\n    vault: knowledge\n    aliases: [Prototype Zero]\n    iris: [urn:ngm:class:old-prototype]\n",
            "x.yaml",
        )
        .unwrap();
        assert_eq!(list.retired.len(), 1);
        assert_eq!(list.retired[0].names(), ["Old Prototype", "Prototype Zero"]);
        assert_eq!(list.retired[0].vault_kind(), Some(VaultKind::Knowledge));
        let dir = tempfile::tempdir().unwrap();
        assert!(Retired::discover(dir.path()).unwrap().is_empty());
    }

    #[test]
    fn a_malformed_list_refuses_without_quoting_it() {
        for text in [
            "version: 2\nretired: []\n",
            "version: 1\nretired:\n  - name: ''\n",
            "version: 1\nretired:\n  - name: Old Prototype\n    vault: attic\n",
            "version: 1\nretired:\n  - name: Old Prototype\n    colour: red\n",
            "version: 1\nretired: [\n",
        ] {
            let err = Retired::parse(text, "x.yaml").unwrap_err().to_string();
            assert!(err.starts_with("RETIRED_PAGES_MALFORMED"), "{err}");
            assert!(!err.contains("Old Prototype"), "{err}");
        }
    }
}
