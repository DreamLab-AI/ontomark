//! The body as a tree: every reference found by a CommonMark parser, removed
//! by source byte range.
//!
//! A page is read twice, because two renderers read it:
//!
//! * **as Obsidian reads it**: CommonMark with GFM tables, footnotes, task
//!   lists and strikethrough, and wikilinks (`[[…]]`, `![[…]]`) parsed as
//!   links and embeds;
//! * **as Quartz reads it** (the public site): Quartz's Obsidian-flavoured
//!   transform first rewrites the source text (it deletes `%% … %%` comments
//!   outside fenced code, splits a callout's title line, and escapes the
//!   pipes of wikilinks inside tables), then parses CommonMark with GFM, and
//!   finds wikilinks with its own regular expression in the parsed text
//!   nodes. This view applies the same text transform, with a map from every
//!   transformed byte back to the source, and the same expression over the
//!   parser's text.
//!
//! Each view is read with math (the site loads `remark-math`; Obsidian parses
//! math), without math, and once more with `$$` blocks read as blocks, since
//! where readers disagree about math and code either may be right; the text
//! transform includes Quartz's step 4, the anchor rewrite of every wikilink.
//! Each reading yields edits (a source byte range and its replacement), and a
//! wikilink or private IRI found anywhere in the raw text, code included,
//! yields one too; the union is applied once. A transformed byte maps back to
//! the source span it stands for, so an edit ends where its last byte ends.
//! The result is read again the same ways; if a reference is
//! still found after a few rounds the page is refused, never passed through.

use std::ops::Range;
use std::sync::LazyLock;

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use regex::Regex;

use super::{has_scheme, html, safe_label, PrivateLinks, Tally, MARKER};
use crate::input::page::VaultKind;

/// Quartz's wikilink expression (`ofm.ts`, `wikilinkRegex`), verbatim.
static WIKILINK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"!?\[\[([^\[\]\|\#\\]+)?(#+[^\[\]\|\#\\]+)?(\\?\|[^\[\]\#]*)?\]\]")
        .expect("valid expression")
});
/// Quartz's fenced-code expression used to keep comments in code.
static FENCED_CODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^[ \t]*(?:`{3,}|~{3,})[^\n]*\n[\s\S]*?^[ \t]*(?:`{3,}|~{3,})[ \t]*$")
        .expect("valid expression")
});
/// Quartz's Obsidian comment expression.
static COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"%%[\s\S]*?%%").expect("valid expression"));
/// Quartz's callout title line expression.
static CALLOUT_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^> *\[!\w+\|?.*?\][+-]?.*$").expect("valid expression"));
/// Quartz's table expression.
static TABLE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\|([^\n])+\|\n(\|)( ?:?-{3,}:? ?\|)+\n(\|([^\n])+\|\n?)+")
        .expect("valid expression")
});
/// Quartz's expression for a wikilink or footnote inside a table.
static TABLE_WIKILINK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(!?\[\[[^\]]*?\]\]|\[\^[^\]]*?\])").expect("valid expression"));

/// The parser options both views share: CommonMark with GFM.
fn base_options() -> Options {
    Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_STRIKETHROUGH
        | Options::ENABLE_TASKLISTS
        | Options::ENABLE_GFM
}

/// What one edit does, for the tally.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// A link replaced by [`MARKER`].
    Link,
    /// The opening of a link whose own text is kept.
    LabelKept,
    /// The closing of a link whose own text is kept (not counted).
    Silent,
    /// An embed or image removed.
    Embed,
    /// A link reference definition removed.
    Definition,
    /// A private IRI written in text.
    Iri,
    /// An HTML tag written out again without its private attribute values.
    Html,
}

/// One change to the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Edit {
    pub range: Range<usize>,
    pub with: String,
    pub kind: Kind,
}

/// A page whose body the redactor cannot make safe.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{code}: {detail}")]
pub struct Refused {
    /// The named error: `REDACTION_UNTERMINATED_HTML` or `REDACTION_RESIDUAL`.
    pub code: &'static str,
    /// What was found and where (a line of the body), never a private name.
    pub detail: String,
}

/// What one reading of a text found.
#[derive(Debug, Default)]
struct Scan {
    edits: Vec<Edit>,
    refused: Option<Refused>,
}

/// A text derived from a source, with the source span of every byte.
///
/// Each text byte records the source range it stands for: `start[i]..end[i]`.
/// A byte copied from the source stands for itself; a byte of a replacement
/// stands for the whole source range it replaced (so an edit that touches any
/// part of a rewritten wikilink removes all of it); an inserted byte stands
/// for the empty range where it was inserted. A range of the text maps to the
/// source from the start of its first byte to the end of its LAST byte, so an
/// edit that ends where the transform deleted something (a `%%` comment)
/// never reaches into what was deleted.
#[derive(Debug, Clone)]
pub(super) struct Mapped {
    pub text: String,
    /// `start[i]`: where the source span of text byte `i` starts.
    /// `start[text.len()]` is the source length.
    start: Vec<usize>,
    /// `end[i]`: where the source span of text byte `i` ends.
    end: Vec<usize>,
}

impl Mapped {
    fn identity(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            start: (0..=text.len()).collect(),
            end: (1..=text.len()).collect(),
        }
    }

    /// Apply `(range, replacement)` changes (sorted, disjoint) to the text.
    /// Bytes of a replacement stand for the whole source range they replace.
    fn apply(&self, changes: &[(Range<usize>, String)]) -> Self {
        let mut text = String::with_capacity(self.text.len());
        let mut start = Vec::with_capacity(self.start.len());
        let mut end = Vec::with_capacity(self.end.len());
        let mut at = 0;
        for (range, with) in changes {
            text.push_str(&self.text[at..range.start]);
            start.extend_from_slice(&self.start[at..range.start]);
            end.extend_from_slice(&self.end[at..range.start]);
            let replaced = self.span(range);
            text.push_str(with);
            start.extend(std::iter::repeat_n(replaced.start, with.len()));
            end.extend(std::iter::repeat_n(replaced.end, with.len()));
            at = range.end;
        }
        text.push_str(&self.text[at..]);
        start.extend_from_slice(&self.start[at..]);
        end.extend_from_slice(&self.end[at..]);
        Self { text, start, end }
    }

    /// The source span of text range `r`: from the start of its first byte
    /// to the end of its last; an empty range is the point before byte
    /// `r.start`.
    fn span(&self, r: &Range<usize>) -> Range<usize> {
        let from = self.start[r.start];
        if r.is_empty() {
            return from..from;
        }
        let to = self.end[r.start..r.end]
            .iter()
            .copied()
            .max()
            .unwrap_or(from);
        from..to.max(from)
    }

    /// The source range of text range `r`.
    fn source(&self, r: &Range<usize>) -> Range<usize> {
        self.span(r)
    }
}

/// The source text as Quartz's Obsidian-flavoured `textTransform` leaves it
/// (`ofm.ts`, with the options `quartz.config.ts` sets), mapped back to the
/// source.
pub(super) fn quartz_view(source: &str) -> Mapped {
    let mut view = Mapped::identity(source);
    // 1. `%% … %%` comments, outside fenced code (Quartz's own fence test).
    let mut changes = Vec::new();
    let mut at = 0;
    let strip = |from: usize, to: usize, changes: &mut Vec<(Range<usize>, String)>| {
        for m in COMMENT.find_iter(&source[from..to]) {
            changes.push((from + m.start()..from + m.end(), String::new()));
        }
    };
    for fence in FENCED_CODE.find_iter(source) {
        strip(at, fence.start(), &mut changes);
        at = fence.end();
    }
    strip(at, source.len(), &mut changes);
    if !changes.is_empty() {
        view = view.apply(&changes);
    }
    // 2. A callout's title line gets a line of its own.
    let changes: Vec<(Range<usize>, String)> = CALLOUT_LINE
        .find_iter(&view.text)
        .map(|m| (m.end()..m.end(), "\n> ".to_owned()))
        .collect();
    if !changes.is_empty() {
        view = view.apply(&changes);
    }
    // 3. Inside a table, a wikilink's first `#` and its unescaped pipes are
    //    escaped so the table does not split it.
    let mut changes = Vec::new();
    for table in TABLE.find_iter(&view.text) {
        for link in TABLE_WIKILINK.find_iter(table.as_str()) {
            let base = table.start() + link.start();
            let raw = link.as_str();
            if let Some(hash) = raw.find('#') {
                changes.push((base + hash..base + hash, "\\".to_owned()));
            }
            // `((^|[^\\])(\\\\)*)\|` → `$1\|`: a pipe after an even run of
            // backslashes.
            let bytes = raw.as_bytes();
            for (i, b) in bytes.iter().enumerate() {
                if *b == b'|' {
                    let run = bytes[..i].iter().rev().take_while(|c| **c == b'\\').count();
                    if run % 2 == 0 {
                        changes.push((base + i..base + i, "\\".to_owned()));
                    }
                }
            }
        }
    }
    if !changes.is_empty() {
        changes.sort_by_key(|(r, _)| r.start);
        view = view.apply(&changes);
    }
    // 4. Every wikilink, anywhere in the text (code included), is written out
    //    again with its anchor slugged (`ofm.ts`, "replace all other
    //    wikilinks"). A character the slug drops (a backtick, a `$`) is gone
    //    before the site parses the page, so a code span or math span it
    //    opened is gone too.
    let changes: Vec<(Range<usize>, String)> = WIKILINK
        .captures_iter(&view.text)
        .filter_map(|caps| {
            let whole = caps.get(0).expect("group 0");
            let rewritten = quartz_wikilink(
                whole.as_str(),
                caps.get(1).map(|m| m.as_str()),
                caps.get(2).map(|m| m.as_str()),
                caps.get(3).map(|m| m.as_str()),
            );
            (rewritten != whole.as_str()).then(|| (whole.range(), rewritten))
        })
        .collect();
    if !changes.is_empty() {
        view = view.apply(&changes);
    }
    view
}

/// Quartz's step-4 rewrite of one wikilink (`ofm.ts`, `textTransform`):
/// `[[fp#anchor|alias]]` becomes `[[fp#slug(anchor)|alias]]`, a heading with
/// no alias becomes the alias, and an external target becomes a Markdown link.
fn quartz_wikilink(
    value: &str,
    raw_fp: Option<&str>,
    raw_header: Option<&str>,
    raw_alias: Option<&str>,
) -> String {
    let joined = format!("{}{}", raw_fp.unwrap_or(""), raw_header.unwrap_or(""));
    let (fp, anchor) = quartz_split_anchor(&joined);
    let block_ref = if raw_header.is_some_and(|h| h.starts_with("#^")) {
        "^"
    } else {
        ""
    };
    let display_anchor = if anchor.is_empty() {
        String::new()
    } else {
        format!("#{block_ref}{}", anchor.trim().trim_start_matches('#'))
    };
    let display_alias = match (raw_alias, raw_header) {
        (Some(alias), _) => alias.to_owned(),
        (None, Some(header)) => header.replacen('#', "|", 1),
        (None, None) => String::new(),
    };
    let embed = if value.starts_with('!') { "!" } else { "" };
    if raw_fp.is_some_and(|fp| {
        let lower = fp.to_ascii_lowercase();
        lower.starts_with("http://") || lower.starts_with("https://")
    }) {
        let alias = display_alias.strip_prefix('|').unwrap_or(&display_alias);
        return format!("{embed}[{alias}]({})", raw_fp.unwrap_or(""));
    }
    format!("{embed}[[{fp}{display_anchor}{display_alias}]]")
}

/// Quartz's `splitAnchor` (`util/path.ts`): the text before the first `#`,
/// and `#` plus the slug of the text between the first and second `#`
/// (JavaScript's `split("#", 2)` drops the rest); a PDF keeps its anchor as
/// written.
fn quartz_split_anchor(link: &str) -> (String, String) {
    let mut parts = link.split('#');
    let fp = parts.next().unwrap_or("").to_owned();
    let anchor = parts.next();
    if fp.ends_with(".pdf") {
        return (fp, anchor.map(|a| format!("#{a}")).unwrap_or_default());
    }
    (
        fp,
        anchor
            .map(|a| format!("#{}", github_slug(a)))
            .unwrap_or_default(),
    )
}

/// `github-slugger`'s `slug`: lower case, every character that is not a
/// letter, mark, digit, space, `-` or `_` removed, spaces to `-`.
fn github_slug(value: &str) -> String {
    value
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') || is_mark(*c))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// A combining mark (the general categories `M*`), by the blocks that hold
/// them; github-slugger keeps marks.
fn is_mark(c: char) -> bool {
    matches!(c as u32,
        0x0300..=0x036F | 0x0483..=0x0489 | 0x0591..=0x05BD | 0x0610..=0x061A
        | 0x064B..=0x065F | 0x0900..=0x0903 | 0x093A..=0x094F | 0x1AB0..=0x1AFF
        | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF | 0xFE20..=0xFE2F)
}

/// The text with every `$$` math block blanked (each byte but line endings
/// made a space), as `remark-math` (which the site loads) reads them: a line
/// opening with two or more `$` and no other `$` opens a block, a line of at
/// least as many `$` and nothing else closes it, and an unclosed block runs to
/// the end. Fenced code is tracked so a `$$` inside it opens nothing. `None`
/// when the text has no such block. This is one more reading, not a mask:
/// what follows a math block holding a fence line is prose to the site,
/// and reading it again this way can only add edits.
fn blank_math_blocks(text: &str) -> Option<String> {
    if !text.contains("$$") {
        return None;
    }
    let mut out = text.to_owned();
    let mut fence: Option<(char, usize)> = None;
    let mut math: Option<(usize, usize)> = None; // (dollars, block start)
    let mut found = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let content = body.trim_start_matches(['>', ' ', '\t']);
        let lead = |ch: char| content.chars().take_while(|c| *c == ch).count();
        if let Some((n, from)) = math {
            let d = lead('$');
            if d >= n && content[d..].trim().is_empty() {
                blank(&mut out, from..at + body.len());
                found = true;
                math = None;
            }
        } else if let Some((ch, n)) = fence {
            let k = lead(ch);
            if k >= n && content[k..].trim().is_empty() {
                fence = None;
            }
        } else {
            let d = lead('$');
            let b = lead('`');
            let t = lead('~');
            if d >= 2 && !content[d..].contains('$') {
                math = Some((d, at));
            } else if b >= 3 && !content[b..].contains('`') {
                fence = Some(('`', b));
            } else if t >= 3 {
                fence = Some(('~', t));
            }
        }
        at += line.len();
    }
    if let Some((_, from)) = math {
        blank(&mut out, from..text.len());
        found = true;
    }
    found.then_some(out)
}

/// A run of adjacent parsed text (one mdast text node, as Quartz sees it).
#[derive(Debug, Default)]
struct Run {
    text: String,
    pieces: Vec<Piece>,
}

/// One parsed text event inside a [`Run`].
#[derive(Debug)]
struct Piece {
    /// Where its decoded text sits in the run.
    start: usize,
    end: usize,
    /// The source range of the event.
    src: Range<usize>,
    /// Decoded-to-source segments `(decoded range, source range)`, both
    /// relative to the piece, when the decoded text could be aligned with
    /// the source (a backslash escape or an entity is one segment). `None`
    /// when it could not: a hit then maps to the whole piece.
    map: Option<Vec<(Range<usize>, Range<usize>)>>,
}

/// Align decoded text with the source slice it came from, character by
/// character: a backslash escape (`\*`) and an entity (`&amp;`, `&#38;`) are
/// one segment each, every other character maps to itself. `None` when the
/// two cannot be aligned.
fn align(decoded: &str, source: &str) -> Option<Vec<(Range<usize>, Range<usize>)>> {
    let mut out = Vec::new();
    let (mut i, mut j) = (0, 0);
    while j < decoded.len() {
        let sc = source[i..].chars().next()?;
        let dc = decoded[j..].chars().next()?;
        if sc == '\\' {
            if let Some(next) = source[i + 1..].chars().next() {
                if next.is_ascii_punctuation() && next == dc {
                    out.push((j..j + 1, i..i + 2));
                    i += 2;
                    j += 1;
                    continue;
                }
            }
        }
        if sc == '&' && sc != dc {
            let semi = source[i..]
                .char_indices()
                .take(40)
                .find(|(_, c)| *c == ';')?
                .0;
            let entity = &source[i..=i + semi];
            let after = &source[i + semi + 1..];
            // The decoded form of an entity is one or two characters; take
            // the length that lets the rest align.
            let mut taken = None;
            for k in 1..=2 {
                let Some((len, _)) = decoded[j..].char_indices().nth(k - 1) else {
                    break;
                };
                let len = len + decoded[j + len..].chars().next().map_or(0, char::len_utf8);
                let rest = &decoded[j + len..];
                if rest.chars().next() == after.chars().next() {
                    taken = Some(len);
                    break;
                }
            }
            let len = taken?;
            out.push((j..j + len, i..i + entity.len()));
            i += entity.len();
            j += len;
            continue;
        }
        if sc != dc {
            return None;
        }
        out.push((j..j + dc.len_utf8(), i..i + sc.len_utf8()));
        i += sc.len_utf8();
        j += dc.len_utf8();
    }
    Some(out)
}

impl Run {
    fn push(&mut self, decoded: &str, range: Range<usize>, source: &str) {
        let start = self.text.len();
        self.text.push_str(decoded);
        let map = match source.get(range.clone()) {
            Some(slice) if slice == decoded => None,
            Some(slice) => align(decoded, slice),
            None => None,
        };
        let exact = source.get(range.clone()) == Some(decoded);
        self.pieces.push(Piece {
            start,
            end: self.text.len(),
            src: range,
            map: if exact { Some(Vec::new()) } else { map },
        });
    }

    /// The source range of run range `r`.
    fn source(&self, r: &Range<usize>) -> Range<usize> {
        let locate = |at: usize, end: bool| -> usize {
            for p in &self.pieces {
                let (s, e, src) = (p.start, p.end, &p.src);
                let inside = if end {
                    at > s && at <= e
                } else {
                    at >= s && at < e
                };
                if inside {
                    let rel = at - s;
                    return match &p.map {
                        // The decoded text is the source slice.
                        Some(segments) if segments.is_empty() => src.start + rel,
                        Some(segments) => segments
                            .iter()
                            .find(|(d, _)| {
                                if end {
                                    rel > d.start && rel <= d.end
                                } else {
                                    rel >= d.start && rel < d.end
                                }
                            })
                            .map_or(if end { src.end } else { src.start }, |(_, s)| {
                                src.start + if end { s.end } else { s.start }
                            }),
                        None if end => src.end,
                        None => src.start,
                    };
                }
            }
            if end {
                self.pieces.last().map_or(0, |p| p.src.end)
            } else {
                self.pieces.first().map_or(0, |p| p.src.start)
            }
        };
        let start = locate(r.start, false);
        start..locate(r.end, true).max(start)
    }
}

/// An open link or image while walking the tree.
#[derive(Debug)]
struct Frame {
    range: Range<usize>,
    dest: String,
    link_type: LinkType,
    image: bool,
    /// The source span of the link's own content (its visible text).
    inner: Option<Range<usize>>,
    /// The link's visible text as plain text.
    label: String,
}

impl PrivateLinks {
    /// `text` with every reference to a page that is not public removed, by
    /// the table in the module documentation, every other byte as written.
    ///
    /// # Errors
    /// [`Refused`] when the page holds HTML left open inside a tag that would
    /// carry such a reference, or when a reference is still there after
    /// redaction.
    pub fn redact_text(
        &self,
        home: VaultKind,
        text: &str,
        tally: &mut Tally,
    ) -> Result<String, Refused> {
        let mut current = text.to_owned();
        for _round in 0..4 {
            let edits = self.find_edits(home, &current)?;
            if edits.is_empty() {
                return Ok(current);
            }
            current = apply(&current, &edits, tally);
        }
        match self.find_edits(home, &current)?.first() {
            None => Ok(current),
            Some(edit) => Err(Refused {
                code: "REDACTION_RESIDUAL",
                detail: format!(
                    "a reference to a page that is not public is still there after redaction, at line {}",
                    line_of(&current, edit.range.start)
                ),
            }),
        }
    }

    /// Every edit both views ask of `text`, merged.
    fn find_edits(&self, home: VaultKind, text: &str) -> Result<Vec<Edit>, Refused> {
        let mut edits = Vec::new();
        // As Obsidian reads it: with and without math (Obsidian parses math;
        // where a parser's reading of math and of code disagree, either may be
        // the reader's), and once more with `$$` blocks read as blocks.
        for scan in self.readings(home, text, true) {
            if let Some(r) = scan.refused {
                return Err(r);
            }
            edits.extend(scan.edits);
        }
        // As the site reads it: Quartz's text transform first, then the same
        // readings (the site loads `remark-math`).
        let view = quartz_view(text);
        for scan in self.readings(home, &view.text, false) {
            if let Some(r) = scan.refused {
                return Err(Refused {
                    code: r.code,
                    detail: format!("{} (as the site reads it)", r.detail),
                });
            }
            edits.extend(scan.edits.into_iter().map(|e| Edit {
                range: view.source(&e.range),
                ..e
            }));
        }
        // Whatever any reader takes for code: a wikilink or a private IRI
        // written anywhere, code included, is still removed
        // (ADR-OM-014). Readers disagree about where code starts and ends (math,
        // Quartz's anchor rewrite, the explorer's own code split), and a
        // wikilink in code is shown as written, never needed as a link.
        let mut raw = Scan::default();
        self.wikilinks_in(home, text, Clone::clone, &mut raw);
        self.wikilinks_in(home, &view.text, |r| view.source(r), &mut raw);
        for hit in self.iris.find(text) {
            raw.edits.push(Edit {
                range: hit,
                with: MARKER.to_owned(),
                kind: Kind::Iri,
            });
        }
        // An absolute URL on the site's own origin to a private page, written
        // anywhere: the site's Markdown links a bare one, and a browser
        // follows it in any spelling of the origin.
        for hit in self.own_origin_urls(home, text) {
            raw.edits.push(Edit {
                range: hit,
                with: MARKER.to_owned(),
                kind: Kind::Iri,
            });
        }
        edits.extend(raw.edits);
        Ok(merge(edits))
    }

    /// Every reading of one text: with math, without math, and with `$$`
    /// math blocks read as `remark-math` reads them.
    fn readings(&self, home: VaultKind, text: &str, wikilinks: bool) -> Vec<Scan> {
        let mut scans = vec![
            self.scan(home, text, wikilinks, true),
            self.scan(home, text, wikilinks, false),
        ];
        if let Some(blanked) = blank_math_blocks(text) {
            let mut scan = self.scan(home, &blanked, wikilinks, true);
            // Blanking keeps every byte's offset; an edit inside a blanked
            // block is read off the real text by the other readings.
            scan.edits
                .retain(|e| blanked.get(e.range.clone()) == text.get(e.range.clone()));
            scans.push(scan);
        }
        scans
    }

    /// One reading of `text`: with Obsidian's wikilinks parsed as links
    /// (`wikilinks`), or as Quartz reads it (wikilinks found in the text).
    #[allow(clippy::too_many_lines)] // one walk over the event stream
    fn scan(&self, home: VaultKind, text: &str, wikilinks: bool, math: bool) -> Scan {
        let mut scan = Scan::default();
        let mut options = base_options();
        if wikilinks {
            options |= Options::ENABLE_WIKILINKS;
        }
        if math {
            options |= Options::ENABLE_MATH;
        }

        // Link reference definitions, wherever they may legally be. A label
        // defined twice keeps its first definition, and the parser reports
        // only that one, so found definitions are blanked and the text read
        // again until none is left.
        let mut masked = text.to_owned();
        for _ in 0..64 {
            let parser = Parser::new_ext(&masked, options);
            let defs: Vec<(Range<usize>, String)> = parser
                .reference_definitions()
                .iter()
                .map(|(_, d)| (d.span.clone(), d.dest.to_string()))
                .collect();
            if defs.is_empty() {
                break;
            }
            for (span, dest) in defs {
                if self.destination_private(home, &dest).is_some() {
                    scan.edits.push(Edit {
                        range: span.clone(),
                        with: String::new(),
                        kind: Kind::Definition,
                    });
                }
                blank(&mut masked, span);
            }
        }

        let events: Vec<(Event<'_>, Range<usize>)> =
            Parser::new_ext(text, options).into_offset_iter().collect();
        let mut code: Vec<Range<usize>> = Vec::new();
        let mut stack: Vec<Frame> = Vec::new();
        let mut run = Run::default();
        let mut in_code_block = false;
        let mut html_block: Option<Vec<(String, Range<usize>)>> = None;

        for (event, range) in events {
            if !matches!(event, Event::End(_)) {
                if let Some(frame) = stack.last_mut() {
                    frame.inner = Some(match frame.inner.take() {
                        Some(i) => i.start.min(range.start)..i.end.max(range.end),
                        None => range.clone(),
                    });
                }
            }
            match event {
                Event::Start(
                    ref tag @ (Tag::Link {
                        link_type,
                        ref dest_url,
                        ..
                    }
                    | Tag::Image {
                        link_type,
                        ref dest_url,
                        ..
                    }),
                ) => {
                    let image = matches!(tag, Tag::Image { .. });
                    self.flush(home, &mut run, &mut scan);
                    stack.push(Frame {
                        range,
                        dest: dest_url.to_string(),
                        link_type,
                        image,
                        inner: None,
                        label: String::new(),
                    });
                }
                Event::End(TagEnd::Link | TagEnd::Image) => {
                    self.flush(home, &mut run, &mut scan);
                    if let Some(frame) = stack.pop() {
                        let label = frame.label.clone();
                        self.decide(home, text, frame, &mut scan);
                        if let Some(parent) = stack.last_mut() {
                            parent.label.push_str(&label);
                        }
                    }
                }
                Event::Start(Tag::CodeBlock(ref kind)) => {
                    self.flush(home, &mut run, &mut scan);
                    in_code_block = true;
                    // A fence left open runs to the end of its container: a
                    // renderer may read its extent otherwise, so what it holds
                    // is read for references like prose (fail closed).
                    let open_fence = matches!(kind, pulldown_cmark::CodeBlockKind::Fenced(_))
                        && !fence_closed(&text[range.clone()]);
                    if !open_fence {
                        code.push(range);
                    }
                }
                Event::End(TagEnd::CodeBlock) => in_code_block = false,
                Event::Start(Tag::HtmlBlock) => {
                    self.flush(home, &mut run, &mut scan);
                    html_block = Some(Vec::new());
                }
                Event::End(TagEnd::HtmlBlock) => {
                    if let Some(pieces) = html_block.take() {
                        self.html(home, text, &pieces, &mut scan);
                    }
                }
                Event::Html(t) => {
                    if let Some(pieces) = html_block.as_mut() {
                        pieces.push((t.to_string(), range));
                    } else {
                        self.html(home, text, &[(t.to_string(), range)], &mut scan);
                    }
                }
                Event::InlineHtml(t) => {
                    self.flush(home, &mut run, &mut scan);
                    self.html(home, text, &[(t.to_string(), range)], &mut scan);
                }
                Event::Text(t) => {
                    if in_code_block {
                        continue;
                    }
                    if let Some(frame) = stack.last_mut() {
                        frame.label.push_str(&t);
                    }
                    run.push(&t, range, text);
                }
                Event::SoftBreak | Event::HardBreak => {
                    if let Some(frame) = stack.last_mut() {
                        frame.label.push(' ');
                    }
                    if matches!(event, Event::SoftBreak) {
                        run.push("\n", range, text);
                    } else {
                        self.flush(home, &mut run, &mut scan);
                    }
                }
                Event::Code(t) => {
                    self.flush(home, &mut run, &mut scan);
                    if let Some(frame) = stack.last_mut() {
                        frame.label.push_str(&t);
                    }
                    code.push(range);
                }
                // Math is not code: it hides nothing from the search for
                // wikilinks and IRIs over the raw text below.
                Event::InlineMath(_) | Event::DisplayMath(_) => {
                    self.flush(home, &mut run, &mut scan);
                }
                _ => self.flush(home, &mut run, &mut scan),
            }
        }
        self.flush(home, &mut run, &mut scan);

        // Quartz's own reading of the raw text (its `textTransform` runs the
        // wikilink expression over the whole source): a wikilink written
        // anywhere that is not code, such as inside a link's destination or
        // a definition, is a reference.
        let mut at = 0;
        let mut prose = Vec::new();
        let mut sorted = code.clone();
        sorted.sort_by_key(|r| r.start);
        for c in &sorted {
            if c.start > at {
                prose.push(at..c.start);
            }
            at = at.max(c.end);
        }
        prose.push(at..text.len());
        for part in prose {
            let base = part.start;
            self.wikilinks_in(
                home,
                &text[part],
                |r| base + r.start..base + r.end,
                &mut scan,
            );
        }

        // A private IRI written anywhere that is not code: prose, a link's
        // destination or title, an HTML attribute, a definition.
        for hit in self.iris.find(text) {
            if !code.iter().any(|c| c.start < hit.end && hit.start < c.end) {
                scan.edits.push(Edit {
                    range: hit,
                    with: MARKER.to_owned(),
                    kind: Kind::Iri,
                });
            }
        }
        scan
    }

    /// The verdict on one link or image.
    fn decide(&self, home: VaultKind, text: &str, frame: Frame, scan: &mut Scan) {
        let private = match frame.link_type {
            LinkType::WikiLink { .. } => self.wikilink_private(home, &frame.dest),
            LinkType::Email => None,
            _ => self.destination_private(home, &frame.dest),
        };
        let Some(entry) = private else {
            return;
        };
        if frame.image {
            scan.edits.push(Edit {
                range: frame.range,
                with: String::new(),
                kind: Kind::Embed,
            });
            return;
        }
        let inner = match frame.link_type {
            LinkType::WikiLink { has_pothole: true } => frame.inner.map(|i| trim(text, i)),
            LinkType::WikiLink { has_pothole: false } | LinkType::Autolink | LinkType::Email => {
                None
            }
            _ => frame.inner,
        };
        let label = frame.label.trim();
        let safe = inner.is_some()
            && !label.is_empty()
            && label != frame.dest
            && !has_scheme(label)
            && !self.iris.contains(label)
            && entry.is_none_or(|e| safe_label(label, e));
        self.push_link(frame.range, inner.filter(|_| safe), scan);
    }

    /// Replace a private link at `range` by its own text at `inner`, or by
    /// [`MARKER`] when there is none safe to keep.
    fn push_link(&self, range: Range<usize>, inner: Option<Range<usize>>, scan: &mut Scan) {
        let _ = self;
        match inner {
            Some(inner) if inner.start >= range.start && inner.end <= range.end => {
                scan.edits.push(Edit {
                    range: range.start..inner.start,
                    with: String::new(),
                    kind: Kind::LabelKept,
                });
                scan.edits.push(Edit {
                    range: inner.end..range.end,
                    with: String::new(),
                    kind: Kind::Silent,
                });
            }
            _ => scan.edits.push(Edit {
                range,
                with: MARKER.to_owned(),
                kind: Kind::Link,
            }),
        }
    }

    /// Quartz's wikilink expression over one run of parsed text, and any
    /// private IRI its decoded text holds.
    fn flush(&self, home: VaultKind, run: &mut Run, scan: &mut Scan) {
        let run = std::mem::take(run);
        if run.text.is_empty() {
            return;
        }
        self.wikilinks_in(home, &run.text, |r| run.source(r), scan);
        // The text as parsed: emphasis markers gone, entities and backslash
        // escapes decoded.
        for hit in self.iris.find(&run.text) {
            scan.edits.push(Edit {
                range: run.source(&hit),
                with: MARKER.to_owned(),
                kind: Kind::Iri,
            });
        }
    }

    /// Quartz's wikilink expression over `hay`, each match a reference by
    /// the rule of the parsed wikilinks; `to_source` maps a range of `hay`
    /// to the source.
    fn wikilinks_in(
        &self,
        home: VaultKind,
        hay: &str,
        to_source: impl Fn(&Range<usize>) -> Range<usize>,
        scan: &mut Scan,
    ) {
        for caps in WIKILINK.captures_iter(hay) {
            let whole = caps.get(0).expect("group 0");
            let Some(target) = caps.get(1) else {
                continue; // `[[#Heading]]`: a link within the page
            };
            let Some(entry) = self.wikilink_private(home, target.as_str()) else {
                continue;
            };
            let range = to_source(&whole.range());
            if whole.as_str().starts_with('!') {
                scan.edits.push(Edit {
                    range,
                    with: String::new(),
                    kind: Kind::Embed,
                });
                continue;
            }
            let alias = caps.get(3).map(|a| {
                let raw = a.as_str();
                let skip = raw.find('|').map_or(0, |p| p + 1);
                let body = &raw[skip..];
                let lead = body.len() - body.trim_start().len();
                let start = a.start() + skip + lead;
                start..(start + body.trim().len()).max(start)
            });
            let inner = alias.filter(|r| {
                let label = &hay[r.clone()];
                !label.is_empty()
                    && !has_scheme(label)
                    && !self.iris.contains(label)
                    && entry.is_none_or(|e| safe_label(label, e))
            });
            self.push_link(range, inner.map(|r| to_source(&r)), scan);
        }
    }

    /// The tags of one run of raw HTML (an HTML block, or one inline tag).
    fn html(
        &self,
        home: VaultKind,
        text: &str,
        pieces: &[(String, Range<usize>)],
        scan: &mut Scan,
    ) {
        let mut run = Run::default();
        for (t, r) in pieces {
            run.push(t, r.clone(), text);
        }
        let tokens = html::tokenize(&run.text);
        for tag in &tokens.start_tags {
            let flags = self.private_attributes(home, &tag.tag);
            if flags.iter().any(|f| *f) {
                let range = run.source(&tag.range);
                // In place when the tag is contiguous in the source, so the
                // bytes around the value stay as the author wrote them.
                let with = text
                    .get(range.clone())
                    .filter(|t| *t == &run.text[tag.range.clone()])
                    .and_then(|t| html::rewrite_in_place(t, &tag.tag, &flags))
                    .unwrap_or_else(|| html::rewrite(&tag.tag, &flags));
                scan.edits.push(Edit {
                    range,
                    with,
                    kind: Kind::Html,
                });
            }
        }
        if tokens.unterminated {
            // A parser that reads on into the rest of the page may complete
            // the open tag: read it that way, and refuse if it then names a
            // private page.
            let end = pieces.last().map_or(0, |p| p.1.end);
            let joined = format!("{}{}", run.text, &text[end.min(text.len())..]);
            let reread = html::tokenize(&joined);
            let open = reread
                .start_tags
                .iter()
                .filter(|t| t.range.start < run.text.len() && t.range.end > run.text.len())
                .any(|t| self.private_attributes(home, &t.tag).iter().any(|f| *f));
            if open {
                let at = pieces.first().map_or(0, |p| p.1.start);
                scan.refused = Some(Refused {
                    code: "REDACTION_UNTERMINATED_HTML",
                    detail: format!(
                        "an HTML tag left open at line {} would carry a reference to a page that is not public; close the tag",
                        line_of(text, at)
                    ),
                });
            }
        }
    }

    /// For each attribute of `tag`: does it name a page that is not public?
    fn private_attributes(&self, home: VaultKind, tag: &html5ever::tokenizer::Tag) -> Vec<bool> {
        tag.attrs
            .iter()
            .map(|attr| {
                let name = html::attribute_name(attr).to_ascii_lowercase();
                let value = attr.value.as_ref();
                if self.iris.contains(value) || !self.own_origin_urls(home, value).is_empty() {
                    return true;
                }
                // A wikilink written inside a value is still a reference.
                if WIKILINK.captures_iter(value).any(|c| {
                    c.get(1)
                        .is_some_and(|t| self.wikilink_private(home, t.as_str()).is_some())
                }) {
                    return true;
                }
                if html::URL_ATTRIBUTES.contains(&name.as_str()) {
                    return html::urls_of(&name, value)
                        .iter()
                        .any(|u| self.destination_private(home, u).is_some());
                }
                match name.as_str() {
                    // An inline document: read as HTML in its own right.
                    "srcdoc" => html::tokenize(value)
                        .start_tags
                        .iter()
                        .any(|t| self.private_attributes(home, &t.tag).iter().any(|f| *f)),
                    "style" => css_urls(value)
                        .iter()
                        .any(|u| self.destination_private(home, u).is_some()),
                    // `<meta http-equiv=refresh content="0; url=…">`.
                    "content" => value.to_ascii_lowercase().find("url=").is_some_and(|i| {
                        let url = value[i + 4..].trim().trim_matches(['\'', '"']);
                        self.destination_private(home, url).is_some()
                    }),
                    _ => false,
                }
            })
            .collect()
    }
}

/// The `url(…)` values of a CSS declaration list.
fn css_urls(css: &str) -> Vec<String> {
    let lower = css.to_ascii_lowercase();
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(i) = lower[from..].find("url(") {
        let start = from + i + 4;
        let end = lower[start..].find(')').map_or(css.len(), |j| start + j);
        out.push(css[start..end].trim().trim_matches(['\'', '"']).to_owned());
        from = end.min(css.len());
        if from >= css.len() {
            break;
        }
    }
    out
}

/// `true` when a fenced code block's source ends with a closing fence: a
/// line of the opening fence's character, at least as long.
fn fence_closed(block: &str) -> bool {
    let mut lines = block.lines();
    let Some(first) = lines.next() else {
        return false;
    };
    let strip = |l: &str| -> String {
        l.trim_start_matches(|c: char| c == '>' || c.is_whitespace())
            .trim_end()
            .to_owned()
    };
    let open = strip(first);
    let Some(ch) = open.chars().next().filter(|c| *c == '`' || *c == '~') else {
        return false;
    };
    let n = open.chars().take_while(|c| *c == ch).count();
    block
        .lines()
        .skip(1)
        .map(strip)
        .filter(|l| !l.is_empty())
        .last()
        .is_some_and(|last| last.chars().all(|c| c == ch) && last.chars().count() >= n)
}

/// Replace every byte of `range` but line endings with a space.
fn blank(text: &mut String, range: Range<usize>) {
    let blanked: String = text[range.clone()]
        .bytes()
        .map(|b| {
            if b == b'\n' || b == b'\r' {
                b as char
            } else {
                ' '
            }
        })
        .collect();
    text.replace_range(range, &blanked);
}

/// `range` without leading or trailing whitespace.
fn trim(text: &str, range: Range<usize>) -> Range<usize> {
    let slice = &text[range.clone()];
    let start = range.start + (slice.len() - slice.trim_start().len());
    let end = (range.start + slice.trim_end().len()).max(start);
    start..end
}

/// The 1-based line of byte `at`.
fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].matches('\n').count() + 1
}

/// Sort, drop duplicates and edits inside another, and merge edits that
/// overlap only in part into one [`MARKER`] over both.
fn merge(mut edits: Vec<Edit>) -> Vec<Edit> {
    edits.retain(|e| !(e.range.is_empty() && e.with.is_empty()));
    edits.sort_by_key(|e| (e.range.start, std::cmp::Reverse(e.range.end)));
    let mut out: Vec<Edit> = Vec::with_capacity(edits.len());
    for e in edits {
        if let Some(last) = out.last_mut() {
            let overlaps = if last.range.is_empty() {
                e.range.start < last.range.start
            } else {
                e.range.start < last.range.end
            };
            if overlaps || (e.range == last.range) {
                if e.range.end <= last.range.end {
                    continue; // inside (or the same as) an edit already taken
                }
                last.range = last.range.start..e.range.end;
                last.with = MARKER.to_owned();
                last.kind = Kind::Link;
                continue;
            }
        }
        out.push(e);
    }
    out
}

/// Apply merged edits to `text`, counting them.
fn apply(text: &str, edits: &[Edit], tally: &mut Tally) -> String {
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    for e in edits {
        out.push_str(&text[at..e.range.start]);
        out.push_str(&e.with);
        at = e.range.end;
        match e.kind {
            Kind::Link | Kind::Definition | Kind::Iri | Kind::Html => {
                tally.body_links_rewritten += 1
            }
            Kind::LabelKept => {
                tally.body_links_rewritten += 1;
                tally.body_labels_kept += 1;
            }
            Kind::Embed => tally.embeds_removed += 1,
            Kind::Silent => {}
        }
    }
    out.push_str(&text[at..]);
    out
}
