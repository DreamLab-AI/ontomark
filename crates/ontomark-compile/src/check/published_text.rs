//! Text as a reader of the published files sees it, for finding private names
//! (`check::private_names`).
//!
//! A name can be written so that its bytes never stand together in a file:
//! `**Quiet** Lantern`, `Qu&#105;et Lantern`, two spaces, a soft hyphen, a
//! line break. So a name is never looked for in Markdown source alone. Every
//! piece of text is read in up to three ways, and a name found in any of them
//! is found:
//!
//! * **as written**, percent-decoded where it holds `%`: link addresses, link
//!   titles, footnote and block labels, comments, code;
//! * **as rendered**: the text a CommonMark parser (with the extensions the
//!   site uses) and an HTML tokenizer leave, markup gone and entities decoded;
//! * **as the site reads it** (`build::redact::quartz_text`), where that
//!   differs.
//!
//! Each reading is then folded ([`fold`]): Unicode NFKC, format characters and
//! other invisible characters removed, every run of white space one space, and
//! a hyphen, dash or underscore between two letters a space. Letter case is
//! kept.

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use pulldown_cmark::{Event, Options, Parser, Tag as Md, TagEnd};
use unicode_general_category::{get_general_category, GeneralCategory};
use unicode_normalization::UnicodeNormalization;

/// A hard break: no name runs over it.
const BREAK: char = '\u{0}';

/// Text put together from pieces, each with the source line it came from.
#[derive(Debug, Default)]
struct Raw {
    text: String,
    /// `(byte offset, line)`, ascending.
    lines: Vec<(usize, usize)>,
}

impl Raw {
    fn push(&mut self, piece: &str, line: usize) {
        if piece.is_empty() {
            return;
        }
        if self.lines.last().is_none_or(|(_, l)| *l != line) {
            self.lines.push((self.text.len(), line));
        }
        self.text.push_str(piece);
    }

    /// Push `piece`, whose first line is `line`, counting its own line breaks.
    fn push_lines(&mut self, piece: &str, line: usize) {
        for (i, part) in piece.split_inclusive('\n').enumerate() {
            self.push(part, line + i);
        }
    }

    fn line_of(&self, at: usize) -> usize {
        match self.lines.binary_search_by_key(&at, |(o, _)| *o) {
            Ok(i) => self.lines[i].1,
            Err(0) => 1,
            Err(i) => self.lines[i - 1].1,
        }
    }
}

/// Folded text, with the source line of each of its bytes.
#[derive(Debug, Default)]
pub(super) struct Folded {
    /// The folded text, letter case kept.
    pub text: String,
    /// The same in lower case.
    pub lower: String,
    /// For each byte of `lower`, the byte of `text` its character starts at;
    /// one more entry for the end.
    pub origin: Vec<usize>,
    lines: Vec<(usize, usize)>,
}

impl Folded {
    /// The source line of byte `at` of `text`.
    pub fn line_of(&self, at: usize) -> usize {
        match self.lines.binary_search_by_key(&at, |(o, _)| *o) {
            Ok(i) => self.lines[i].1,
            Err(0) => 1,
            Err(i) => self.lines[i - 1].1,
        }
    }
}

/// A character that is not seen: a format character (zero-width and
/// bidirectional marks, the soft hyphen), a variation selector, a combining
/// grapheme joiner or a filler.
fn invisible(c: char) -> bool {
    matches!(
        c,
        '\u{34f}' | '\u{115f}' | '\u{1160}' | '\u{17b4}' | '\u{17b5}' | '\u{180b}'..='\u{180f}'
            | '\u{3164}' | '\u{fe00}'..='\u{fe0f}' | '\u{ffa0}' | '\u{e0100}'..='\u{e01ef}'
    ) || get_general_category(c) == GeneralCategory::Format
}

/// A character that joins the words of a name in a file name or an address.
pub(super) fn joiner(c: char) -> bool {
    c == '_' || get_general_category(c) == GeneralCategory::DashPunctuation || c == '\u{2212}'
}

/// A letter, digit or combining mark.
pub(super) fn word_char(c: char) -> bool {
    c.is_alphanumeric()
        || matches!(
            get_general_category(c),
            GeneralCategory::NonspacingMark | GeneralCategory::SpacingMark
        )
}

/// A character of a script written without spaces between words, or whose
/// words take endings with no space (Hangul): the neighbour of a name there
/// says nothing about where the name ends.
pub(super) fn unspaced(c: char) -> bool {
    matches!(u32::from(c),
        0x0E00..=0x0FFF       // Thai, Lao, Tibetan
        | 0x1000..=0x109F     // Myanmar
        | 0x1100..=0x11FF     // Hangul Jamo
        | 0x1780..=0x17FF     // Khmer
        | 0x2E80..=0x2FDF     // CJK radicals
        | 0x3005..=0x3007
        | 0x3040..=0x31FF     // kana, Bopomofo, Hangul compatibility
        | 0x3400..=0x4DBF
        | 0x4E00..=0x9FFF     // Han
        | 0xAC00..=0xD7FF     // Hangul
        | 0xF900..=0xFAFF
        | 0x20000..=0x3FFFF)
}

/// Fold a name or a piece of text to the form names are compared in. With
/// `join_words`, a hyphen, dash or underscore between two letters or digits is
/// a space; without it the text keeps them (for slugs).
#[must_use]
pub(super) fn fold(text: &str, join_words: bool) -> String {
    let mut raw = Raw::default();
    raw.push(text, 1);
    fold_raw(&raw, join_words).text
}

fn fold_raw(raw: &Raw, join_words: bool) -> Folded {
    let mut chars: Vec<(char, usize)> = Vec::with_capacity(raw.text.len());
    // NFKC per run without white space, so that a character's line is known;
    // no composition crosses white space.
    let mut start = 0;
    let run = |from: usize, to: usize, chars: &mut Vec<(char, usize)>| {
        if from == to {
            return;
        }
        let piece = &raw.text[from..to];
        let line = raw.line_of(from);
        if piece.is_ascii() {
            chars.extend(piece.chars().map(|c| (c, line)));
        } else {
            let seen: String = piece.nfkc().filter(|c| !invisible(*c)).collect();
            // Removing a character can bring two together that compose.
            chars.extend(seen.nfkc().map(|c| (c, line)));
        }
    };
    for (i, c) in raw.text.char_indices() {
        if c.is_whitespace() || c == BREAK {
            run(start, i, &mut chars);
            chars.push((c, raw.line_of(i)));
            start = i + c.len_utf8();
        }
    }
    run(start, raw.text.len(), &mut chars);

    let mut out = Folded::default();
    let mut push = |c: char, line: usize| {
        if out.lines.last().is_none_or(|(_, l)| *l != line) {
            out.lines.push((out.text.len(), line));
        }
        for l in c.to_lowercase() {
            for _ in 0..l.len_utf8() {
                out.origin.push(out.text.len());
            }
            out.lower.push(l);
        }
        out.text.push(c);
    };
    let mut last: Option<char> = None;
    let mut i = 0;
    while i < chars.len() {
        let (c, line) = chars[i];
        i += 1;
        let next_word = || {
            chars[i..]
                .iter()
                .map(|(c, _)| *c)
                .find(|c| !joiner(*c))
                .is_some_and(word_char)
        };
        let space = c.is_whitespace()
            || (join_words && joiner(c) && last.is_some_and(word_char) && next_word());
        if c == BREAK {
            push('\n', line);
            last = Some('\n');
        } else if space {
            if !matches!(last, None | Some(' ' | '\n')) {
                push(' ', line);
                last = Some(' ');
            }
            // The rest of a run of joiners belongs to this space.
            while join_words && joiner(c) && i < chars.len() && joiner(chars[i].0) {
                i += 1;
            }
        } else {
            push(c, line);
            last = Some(c);
        }
    }
    let end = out.text.len();
    out.origin.push(end);
    if out.text.ends_with(' ') {
        out.text.pop();
        out.lower.pop();
        out.origin.pop();
        if let Some(last) = out.origin.last_mut() {
            *last = out.text.len();
        }
    }
    out
}

/// What kind of text a string is, for [`readings`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Kind {
    /// A Markdown body: a line break in the source ends a name only where the
    /// rendered text breaks.
    Markdown,
    /// A value of one property: white space, line breaks included, is a space.
    Value,
    /// A path or other text with no markup.
    Plain,
}

/// The readings of one text: each folded with words joined, and the text as
/// written with its hyphens kept, for slugs.
#[derive(Debug)]
pub(super) struct Readings {
    /// For names.
    pub names: Vec<Folded>,
    /// For slugs.
    pub slugs: Folded,
}

/// Read `text`, whose first line is `line` of its source.
pub(super) fn readings(text: &str, line: usize, kind: Kind) -> Readings {
    let mut written = Raw::default();
    if kind == Kind::Markdown {
        for (i, l) in text.split('\n').enumerate() {
            written.push(&decode_percent(l), line + i);
            written.push("\u{0}", line + i);
        }
    } else {
        written.push(&decode_percent(text), line);
    }
    let mut names = vec![fold_raw(&written, true)];
    let slugs = fold_raw(&written, false);
    let marked = text.contains(['*', '_', '<', '&', '\\', '`', '~', '=', '%', '[', '$'])
        || (kind == Kind::Markdown && text.contains('\n'));
    if kind != Kind::Plain && marked {
        names.push(rendered(text, line, kind));
        let site = crate::build::redact::quartz_text(text);
        if site != text {
            // Its lines are the source's only up to the first change, so its
            // findings are reported at the line the text starts on.
            let mut folded = rendered(&site, line, kind);
            folded.lines = vec![(0, line)];
            names.push(folded);
        }
    }
    Readings { names, slugs }
}

/// One line, or one value, with every `%XX` in it decoded.
fn decode_percent(text: &str) -> std::borrow::Cow<'_, str> {
    if text.contains('%') {
        percent_encoding::percent_decode_str(text).decode_utf8_lossy()
    } else {
        text.into()
    }
}

fn rendered(text: &str, line: usize, kind: Kind) -> Folded {
    let mut options = Options::empty();
    options.insert(Options::ENABLE_TABLES);
    options.insert(Options::ENABLE_FOOTNOTES);
    options.insert(Options::ENABLE_STRIKETHROUGH);
    options.insert(Options::ENABLE_TASKLISTS);
    options.insert(Options::ENABLE_WIKILINKS);
    let breaks: Vec<usize> = text.match_indices('\n').map(|(i, _)| i).collect();
    let line_at = |at: usize| match kind {
        Kind::Markdown => line + breaks.partition_point(|b| *b < at),
        _ => line,
    };
    let mut raw = Raw::default();
    let mut code = false;
    for (event, range) in Parser::new_ext(text, options).into_offset_iter() {
        let at = line_at(range.start);
        match event {
            // `==highlight==` is markup to the site.
            Event::Text(t) if !code && t.contains("==") => raw.push_lines(&t.replace("==", ""), at),
            Event::Text(t) | Event::Code(t) | Event::InlineMath(t) | Event::DisplayMath(t) => {
                raw.push_lines(&t, at);
            }
            Event::Html(t) | Event::InlineHtml(t) => raw.push_lines(&html_text(&t), at),
            Event::SoftBreak | Event::HardBreak => raw.push(" ", at),
            Event::Start(tag) => {
                if matches!(tag, Md::CodeBlock(_)) {
                    code = true;
                }
                if !inline(&tag) {
                    raw.push("\u{0}", at);
                }
            }
            Event::End(end) => {
                if end == TagEnd::CodeBlock {
                    code = false;
                }
                if !matches!(
                    end,
                    TagEnd::Emphasis
                        | TagEnd::Strong
                        | TagEnd::Strikethrough
                        | TagEnd::Link
                        | TagEnd::Image
                        | TagEnd::HtmlBlock
                ) {
                    raw.push("\u{0}", line_at(range.end.saturating_sub(1)));
                }
            }
            Event::Rule | Event::FootnoteReference(_) | Event::TaskListMarker(_) => {
                raw.push("\u{0}", at);
            }
        }
    }
    fold_raw(&raw, true)
}

fn inline(tag: &Md) -> bool {
    matches!(
        tag,
        Md::Emphasis
            | Md::Strong
            | Md::Strikethrough
            | Md::Link { .. }
            | Md::Image { .. }
            | Md::HtmlBlock
    )
}

/// HTML elements that do not break the text around them.
const INLINE_ELEMENTS: &[&str] = &[
    "a", "abbr", "b", "bdi", "bdo", "cite", "code", "data", "del", "dfn", "em", "font", "i", "ins",
    "kbd", "mark", "q", "s", "samp", "small", "span", "strike", "strong", "sub", "sup", "time",
    "tt", "u", "var", "wbr",
];

#[derive(Default)]
struct TextSink(std::cell::RefCell<String>);

impl TokenSink for TextSink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::CharacterTokens(t) => self.0.borrow_mut().push_str(&t),
            Token::TagToken(Tag { name, .. }) if &*name == "br" => self.0.borrow_mut().push(' '),
            Token::TagToken(Tag { name, .. }) if !INLINE_ELEMENTS.contains(&&*name) => {
                self.0.borrow_mut().push(BREAK);
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// The text of a run of HTML: tags and comments gone, entities decoded.
pub(super) fn html_text(html: &str) -> String {
    let tokenizer = Tokenizer::new(TextSink::default(), TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.take()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str, kind: Kind) -> Vec<String> {
        readings(text, 1, kind)
            .names
            .into_iter()
            .map(|f| f.text)
            .collect()
    }

    #[test]
    fn every_way_of_writing_a_name_reads_as_the_name() {
        for text in [
            "Quiet Lantern",
            "_Quiet Lantern_",
            "__Quiet Lantern__",
            "**Quiet** Lantern",
            "Quiet <b>Lantern</b>",
            "Quiet<!-- x --> Lantern",
            "Quiet %%x%%Lantern",
            "==Quiet== Lantern",
            "Quiet\\_Lantern",
            "Quiet  Lantern",
            "Quiet\u{a0}Lantern",
            "Quiet&nbsp;Lantern",
            "Quiet&#32;Lantern",
            "Qu&#105;et Lantern",
            "Qui\u{ad}et Lan\u{200b}tern",
            "\u{ff31}uiet Lantern",
            "[x](Quiet%20Lantern)",
            "Quiet_Lantern.png",
            "x[^Quiet-Lantern]",
            "^Quiet-Lantern",
            "Quiet\nLantern",
            "> Quiet\n> Lantern",
            "<p>Quiet\n<i>Lantern</i></p>",
        ] {
            let found = read(text, Kind::Markdown);
            assert!(
                found.iter().any(|t| t.contains("Quiet Lantern")),
                "{text:?}: {found:?}"
            );
        }
        assert_eq!(fold("Cafe\u{301} Noir", true), "Caf\u{e9} Noir");
    }

    #[test]
    fn separate_blocks_and_cells_do_not_make_a_name() {
        for text in [
            "Quiet\n\nLantern",
            "- Quiet\n- Lantern",
            "| Quiet | Lantern |\n|---|---|\n| a | b |",
            "<li>Quiet</li><li>Lantern</li>",
            "Quiet - Lantern",
            "# Quiet\nLantern",
        ] {
            let found = read(text, Kind::Markdown);
            assert!(
                !found.iter().any(|t| t.contains("Quiet Lantern")),
                "{text:?}: {found:?}"
            );
        }
    }

    #[test]
    fn a_finding_keeps_its_line() {
        let r = readings("a\n\nb Quiet\nLantern **c**\nd", 10, Kind::Markdown);
        let f = &r.names[1];
        assert_eq!(f.line_of(f.text.find("Quiet").unwrap()), 12);
        assert_eq!(f.line_of(f.text.find('c').unwrap()), 13);
        assert_eq!(f.line_of(f.text.find('d').unwrap()), 14);
    }

    #[test]
    fn lower_case_maps_back_to_the_text() {
        let f = fold_raw(
            &{
                let mut r = Raw::default();
                r.push("\u{130}x Quiet", 1);
                r
            },
            true,
        );
        let at = f.lower.find("quiet").unwrap();
        assert_eq!(&f.text[f.origin[at]..], "Quiet");
        assert_eq!(f.origin.len(), f.lower.len() + 1);
    }
}
