//! The private names a corpus allows in its public text
//! (`ontology/allowed-private-names.yaml`).
//!
//! `ontomark gate` fails when what a public page publishes holds a name of a
//! page that is not public (`check::private_names`). Many such names are
//! ordinary words or public products. The corpus's owner allows one by listing
//! it, with the private page it belongs to, a reason and the date of the
//! decision:
//!
//! ```yaml
//! # ontology/allowed-private-names.yaml: PRIVATE. Never staged, published or logged.
//! version: 1
//! key: PASTE-HERE                         # the output of: openssl rand -hex 32
//! allowed:
//!   - name: soundcheck                    # exactly this name, letter case included
//!     page: urn:ngm:class:soundcheck      # the private page that has it
//!     reason: an ordinary word
//!     date: 2026-12-22
//! ```
//!
//! An entry allows exactly that name: not a shorter name inside it, a slug, or
//! another letter case. It allows it for one page: a page made later with the
//! same name needs an entry of its own. `page` is the page's own IRI, or, for a
//! page that states none, its vault's role and its path without the suffix
//! (`working/notes/Soundcheck`). `ontomark validate --show-private-names` prints
//! both values for each name it lists.
//!
//! The generation markers say that a list was used, how many entries it has
//! and the SHA-256 of the file. `key` is there so that nobody can test a guess
//! at the list against that digest; it is required once there is an entry. It
//! does that only while nobody else knows it, so make your own: a copied key, or
//! one that follows a pattern, is no protection. Patterns are refused.
//!
//! The file says which private pages exist, so it is private data. It lives in
//! the corpus, no build stages it, and nothing printed quotes it: an entry is
//! reported by its number.

use std::path::Path;

use serde::Deserialize;

/// Where a corpus keeps its list, relative to the repository root.
pub const ALLOWED_FILE: &str = "ontology/allowed-private-names.yaml";

/// The only format version this release reads.
pub const VERSION: u32 = 1;

/// The least number of hexadecimal digits in `key`.
pub const KEY_LEN: usize = 32;

/// One allowed name.
#[derive(Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllowedName {
    /// The private name, exactly as it is written.
    pub name: String,
    /// The private page that has it: its IRI, or its role and path.
    pub page: String,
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
    /// A random value, at least [`KEY_LEN`] hexadecimal digits.
    #[serde(default)]
    pub key: Option<String>,
    /// The entries.
    #[serde(default)]
    pub allowed: Vec<AllowedName>,
    /// SHA-256 of the file, when there is one.
    #[serde(skip)]
    pub sha256: Option<String>,
}

impl Default for AllowedNames {
    fn default() -> Self {
        Self {
            version: VERSION,
            key: None,
            allowed: Vec::new(),
            sha256: None,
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
         entries with a name, a page, a reason and a date (line {0})"
    )]
    Malformed(usize),
    /// There are entries and no usable `key`.
    #[error(
        "ALLOWED_PRIVATE_NAMES_MALFORMED: {ALLOWED_FILE} needs a `key` of at least {KEY_LEN} \
         random hexadecimal digits of your own (`openssl rand -hex 32`), not an example and not a \
         pattern, so that the digest in the published marker cannot be used to test guesses at \
         the list"
    )]
    NoKey,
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
        let mut list: Self = serde_norway::from_str(text)
            .map_err(|e| AllowedNamesError::Malformed(e.location().map_or(0, |l| l.line())))?;
        if list.version != VERSION {
            return Err(AllowedNamesError::Malformed(0));
        }
        let key = list.key.as_deref().unwrap_or_default();
        if !list.allowed.is_empty() && !is_random_key(key) {
            return Err(AllowedNamesError::NoKey);
        }
        let mut seen = std::collections::HashSet::new();
        for (i, e) in list.allowed.iter().enumerate() {
            let why = if e.name.trim().is_empty() || e.name.trim() != e.name {
                "has an empty name, or one with white space around it"
            } else if e.page.trim().is_empty() || e.page.trim() != e.page {
                "has an empty page, or one with white space around it"
            } else if !is_reason(&e.reason, &e.name) {
                "has no usable reason: say in two words or more why the name may be public, as in \
                 `a public product`"
            } else if !is_date(&e.date) {
                "has a date that is not a calendar date, YYYY-MM-DD"
            } else if !seen.insert((e.name.as_str(), e.page.as_str())) {
                "repeats an earlier entry"
            } else {
                continue;
            };
            return Err(AllowedNamesError::BadEntry { entry: i + 1, why });
        }
        list.sha256 = Some(hex::encode(<sha2::Sha256 as sha2::Digest>::digest(
            text.as_bytes(),
        )));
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

/// At least [`KEY_LEN`] hexadecimal digits that could be random: not a block
/// that repeats, and no run of eight digits that count up or down, which every
/// written example is.
fn is_random_key(key: &str) -> bool {
    let Some(digits) = key
        .chars()
        .map(|c| c.to_digit(16))
        .collect::<Option<Vec<u32>>>()
    else {
        return false;
    };
    let n = digits.len();
    let distinct: std::collections::HashSet<&u32> = digits.iter().collect();
    let repeats = (1..=n / 2).any(|p| digits.iter().zip(&digits[p..]).all(|(a, b)| a == b));
    let counts = |step: u32| {
        digits
            .windows(8)
            .any(|w| w.windows(2).all(|d| (d[0] + step) % 16 == d[1]))
    };
    n >= KEY_LEN && distinct.len() >= 6 && !repeats && !counts(1) && !counts(15)
}

/// Words that say nothing about why a name may be public.
const FILLER: &[&str] = &[
    "a",
    "above",
    "allow",
    "allowed",
    "an",
    "and",
    "any",
    "as",
    "asdf",
    "because",
    "below",
    "blah",
    "dummy",
    "entry",
    "example",
    "filler",
    "fine",
    "fix",
    "foo",
    "bar",
    "for",
    "is",
    "it",
    "just",
    "later",
    "n",
    "na",
    "name",
    "nil",
    "no",
    "none",
    "not",
    "now",
    "null",
    "ok",
    "okay",
    "placeholder",
    "please",
    "reason",
    "same",
    "see",
    "so",
    "some",
    "tbc",
    "tbd",
    "temp",
    "temporary",
    "test",
    "testing",
    "tests",
    "that",
    "the",
    "this",
    "to",
    "todo",
    "wip",
    "x",
    "xx",
    "xxx",
    "yes",
];

/// `true` when `reason` can tell a reviewer something: two different words or
/// more, one of which is neither a [`FILLER`] nor a word of the name itself. In
/// a script without spaces between words, two different characters are enough.
/// Whether the reason is a good one is for the reviewer.
fn is_reason(reason: &str, name: &str) -> bool {
    let words = |s: &str| -> std::collections::HashSet<String> {
        s.to_lowercase()
            .split(|c: char| !c.is_alphanumeric())
            .filter(|w| !w.is_empty())
            .map(str::to_owned)
            .collect()
    };
    let (said, of_name) = (words(reason), words(name));
    let unspaced: std::collections::HashSet<char> = reason
        .chars()
        .filter(|c| crate::check::published_text::unspaced(*c) && !name.contains(*c))
        .collect();
    unspaced.len() >= 2
        || (said.len() >= 2
            && said.iter().any(|w| {
                w.chars().count() >= 3
                    && w.contains(char::is_alphabetic)
                    && !FILLER.contains(&w.as_str())
                    && !of_name.contains(w)
            }))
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

    const KEY: &str = concat!("1f83d9ab", "fb41bd6b", "5be0cd19", "137e2179");

    fn parse(entry: &str) -> Result<AllowedNames, AllowedNamesError> {
        AllowedNames::parse(&format!(
            "version: 1\nkey: {KEY}\nallowed:\n  - {{{entry}}}\n"
        ))
    }

    #[test]
    fn a_debug_print_withholds_the_names() {
        let list = parse("name: Quiet Lantern, page: working/x, reason: a lamp, date: 2026-12-22");
        assert!(!format!("{:?}", list.unwrap()).contains("Lantern"));
    }

    #[test]
    fn a_reason_must_say_something() {
        for reason in [
            "null",
            "~",
            "",
            "''",
            "' '",
            "'null'",
            "\"\\u200b\"",
            "'-'",
            "TBD",
        ] {
            let got = parse(&format!(
                "name: Quiet Lantern, page: working/x, reason: {reason}, date: 2026-12-22"
            ));
            assert!(got.is_err(), "{reason}");
        }
        assert!(parse("name: Quiet Lantern, page: working/x, date: 2026-12-22").is_err());
    }

    #[test]
    fn an_entry_names_its_page_and_only_version_1_is_read() {
        assert!(parse("name: Quiet Lantern, reason: a lamp, date: 2026-12-22").is_err());
        assert!(parse("name: Quiet Lantern, page: '', reason: a lamp, date: 2026-12-22").is_err());
        for text in ["version: 2\nallowed: []\n", "allowed: []\n", "version: 0\n"] {
            assert!(AllowedNames::parse(text).is_err(), "{text}");
        }
        assert!(AllowedNames::parse("version: 1\nallowed: []\n").is_ok());
    }

    #[test]
    fn entries_need_a_random_key() {
        let entry = "allowed:\n  - {name: A, page: p, reason: a lamp, date: 2026-12-22}\n";
        for key in [
            "",
            "key: abc\n",
            "key: '00000000000000000000000000000000'\n",
            "key: PASTE-HERE\n",
        ] {
            assert_eq!(
                AllowedNames::parse(&format!("version: 1\n{key}{entry}")).unwrap_err(),
                AllowedNamesError::NoKey,
                "{key}"
            );
        }
    }

    #[test]
    fn a_key_with_a_pattern_is_not_random() {
        assert!(is_random_key(KEY) && is_random_key(&KEY.to_uppercase()));
        let up = "0123456789abcdef";
        let down: String = up.chars().rev().collect();
        for known in [
            KEY[1..].to_owned(),
            KEY.repeat(2),
            up.repeat(2),
            down.repeat(3),
            format!("{}{up}", &KEY[..16]),
            format!("{}{down}", &KEY[..16]),
            "a1b2c3".repeat(6),
            format!("{}g", &KEY[1..]),
        ] {
            assert!(!is_random_key(&known), "{known}");
        }
    }

    #[test]
    fn an_unreadable_list_is_an_error_and_a_missing_one_is_not() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(AllowedNames::discover(dir.path()).unwrap().sha256, None);
        std::fs::create_dir_all(dir.path().join(ALLOWED_FILE)).unwrap();
        assert!(matches!(
            AllowedNames::discover(dir.path()),
            Err(AllowedNamesError::Unreadable(_))
        ));
    }
}
