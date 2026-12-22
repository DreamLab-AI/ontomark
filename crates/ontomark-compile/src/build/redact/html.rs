//! Raw HTML in a page, read by a real HTML tokenizer.
//!
//! The WHATWG tokenizer of `html5ever` reads every tag the way a browser
//! does: unquoted values, spaces around `=`, entity references, upper-case
//! names and `xlink:href` are all just attributes. Each start tag's
//! URL-bearing attributes are judged by the caller; a tag carrying a private
//! reference is written out again with those values replaced by `#`, and
//! every other byte of the HTML is left as written.
//!
//! The tokenizer reports where a tag ends, not where it starts, so a tag's
//! start is found by reading back to the `<` from which a fresh tokenizer
//! reads exactly that tag again.

use std::cell::{Cell, RefCell};
use std::ops::Range;

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, Tag, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};

/// Attributes whose value is a URL, or a list of URLs.
pub(crate) const URL_ATTRIBUTES: &[&str] = &[
    "href",
    "src",
    "xlink:href",
    "srcset",
    "data",
    "poster",
    "action",
    "formaction",
    "cite",
    "background",
    "longdesc",
    "ping",
    "usemap",
    "manifest",
    "icon",
    "codebase",
    "archive",
    "lowsrc",
    "dynsrc",
    "itemid",
    "itemtype",
    "profile",
    "classid",
];

/// One start tag found in a run of HTML.
#[derive(Debug, Clone)]
pub(crate) struct StartTag {
    /// Byte range of the tag (`<` to `>`) in the text tokenized.
    pub range: Range<usize>,
    /// The tag as the tokenizer read it.
    pub tag: Tag,
}

/// What tokenizing a run of HTML found.
#[derive(Debug, Default)]
pub(crate) struct Tokens {
    /// Every start tag, in order.
    pub start_tags: Vec<StartTag>,
    /// The text ended inside a tag (`<a href="x` with no `>`): a parser that
    /// reads on into the following content may complete it.
    pub unterminated: bool,
}

#[derive(Default)]
struct Sink {
    at: Cell<usize>,
    tags: RefCell<Vec<(usize, Tag)>>,
    unterminated: Cell<bool>,
}

impl TokenSink for Sink {
    type Handle = ();

    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        match token {
            Token::TagToken(tag) if tag.kind == TagKind::StartTag => {
                self.tags.borrow_mut().push((self.at.get(), tag));
            }
            Token::ParseError(message) => {
                // Reported by `end()` when the input stops inside a tag.
                let m = message.as_ref();
                if m.starts_with("Saw EOF in state")
                    && (m.contains("Tag") || m.contains("Attribute"))
                {
                    self.unterminated.set(true);
                }
            }
            _ => {}
        }
        TokenSinkResult::Continue
    }
}

/// Every start tag in `text` with its byte range.
pub(crate) fn tokenize(text: &str) -> Tokens {
    let sink = Sink::default();
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let queue = BufferQueue::default();
    for (i, c) in text.char_indices() {
        tokenizer.sink.at.set(i + c.len_utf8());
        queue.push_back(StrTendril::from_char(c));
        let _ = tokenizer.feed(&queue);
    }
    tokenizer.sink.at.set(text.len());
    tokenizer.end();
    let ends = tokenizer.sink.tags.take();
    let mut start_tags = Vec::with_capacity(ends.len());
    let mut floor = 0;
    for (end, tag) in ends {
        let start = tag_start(text, floor, end, &tag).unwrap_or(floor);
        start_tags.push(StartTag {
            range: start..end,
            tag,
        });
        floor = end;
    }
    Tokens {
        start_tags,
        unterminated: tokenizer.sink.unterminated.get(),
    }
}

/// The tags a fresh tokenizer reads from all of `text`.
fn tags_of(text: &str) -> Vec<Tag> {
    let sink = Sink::default();
    let tokenizer = Tokenizer::new(sink, TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(text));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer
        .sink
        .tags
        .take()
        .into_iter()
        .map(|(_, t)| t)
        .collect()
}

/// The `<` that starts `tag`, which ends at `end`: the last `<` at or after
/// `floor` from which a fresh tokenizer reads exactly this one tag.
fn tag_start(text: &str, floor: usize, end: usize, tag: &Tag) -> Option<usize> {
    let window = &text[floor..end];
    window
        .match_indices('<')
        .map(|(i, _)| floor + i)
        .rev()
        .find(|&s| {
            let read = tags_of(&text[s..end]);
            read.len() == 1 && same_tag(&read[0], tag)
        })
}

fn same_tag(a: &Tag, b: &Tag) -> bool {
    a.name == b.name
        && a.self_closing == b.self_closing
        && a.attrs.len() == b.attrs.len()
        && a.attrs
            .iter()
            .zip(&b.attrs)
            .all(|(x, y)| x.name == y.name && x.value == y.value)
}

/// An attribute's name as written in the source (`xlink:href` keeps its
/// prefix).
pub(crate) fn attribute_name(attr: &html5ever::Attribute) -> String {
    match &attr.name.prefix {
        Some(prefix) => format!("{prefix}:{}", attr.name.local),
        None => attr.name.local.to_string(),
    }
}

/// The URLs one attribute value carries: the whole value, and for a list
/// attribute (`srcset`, `ping`, `archive`) each candidate URL in it.
pub(crate) fn urls_of(name: &str, value: &str) -> Vec<String> {
    let mut urls = vec![value.trim().to_owned()];
    match name {
        "srcset" => urls.extend(
            value
                .split(',')
                .filter_map(|c| c.split_whitespace().next())
                .map(str::to_owned),
        ),
        "ping" | "archive" => urls.extend(value.split_whitespace().map(str::to_owned)),
        _ => {}
    }
    urls
}

/// Each attribute of the start tag `source`, as the WHATWG tokenizer reads
/// it: its lower-cased name and the range of its value, quotes included
/// (`None` for an attribute without a value).
fn attribute_spans(source: &str) -> Vec<(String, Option<std::ops::Range<usize>>)> {
    let b = source.as_bytes();
    let space = |c: u8| matches!(c, b' ' | b'\t' | b'\n' | b'\r' | 0x0c);
    let skip = |mut i: usize, f: &dyn Fn(u8) -> bool| {
        while i < b.len() && f(b[i]) {
            i += 1;
        }
        i
    };
    let mut out = Vec::new();
    let mut i = skip(1, &|c| !space(c) && c != b'/' && c != b'>');
    loop {
        i = skip(i, &|c| space(c) || c == b'/');
        if i >= b.len() || b[i] == b'>' {
            return out;
        }
        // A `=` where a name starts is part of the name.
        let start = i;
        i = skip(i + 1, &|c| !space(c) && !matches!(c, b'/' | b'>' | b'='));
        let name = source[start..i].to_ascii_lowercase();
        let equals = skip(i, &space);
        if b.get(equals) != Some(&b'=') {
            out.push((name, None));
            continue;
        }
        let from = skip(equals + 1, &space);
        i = match b.get(from) {
            Some(q @ (b'"' | b'\'')) => (skip(from + 1, &|c| c != *q) + 1).min(b.len()),
            _ => skip(from, &|c| !space(c) && c != b'>'),
        };
        out.push((name, Some(from..i)));
    }
}

/// `source`, the start tag `tag` as written, with only the values of the
/// attributes `private` names replaced (by `"#"`), every other byte kept.
/// `None` when the attributes cannot be found in the source exactly as the
/// tokenizer read them (a repeated attribute, say), or when the result does
/// not read back as the same tag without those values.
pub(crate) fn rewrite_in_place(source: &str, tag: &Tag, private: &[bool]) -> Option<String> {
    let spans = attribute_spans(source);
    let same = spans.len() == tag.attrs.len()
        && spans
            .iter()
            .zip(&tag.attrs)
            .all(|((name, _), attr)| *name == attribute_name(attr));
    if !same {
        return None;
    }
    let mut out = source.to_owned();
    for ((_, value), gone) in spans.into_iter().zip(private).rev() {
        if *gone {
            out.replace_range(value?, "\"#\"");
        }
    }
    let read = tags_of(&out);
    let [again] = read.as_slice() else {
        return None;
    };
    let kept = again.name == tag.name
        && again.attrs.len() == tag.attrs.len()
        && again
            .attrs
            .iter()
            .zip(&tag.attrs)
            .zip(private)
            .all(|((x, y), gone)| {
                x.name == y.name
                    && if *gone {
                        &*x.value == "#"
                    } else {
                        x.value == y.value
                    }
            });
    kept.then_some(out)
}

/// `tag` written out again, with each attribute `private` names given the
/// value `#`. Values are double-quoted and escaped; nothing else is added.
pub(crate) fn rewrite(tag: &Tag, private: &[bool]) -> String {
    let mut out = String::from("<");
    out.push_str(&tag.name);
    for (attr, gone) in tag.attrs.iter().zip(private) {
        out.push(' ');
        out.push_str(&attribute_name(attr));
        out.push_str("=\"");
        if *gone {
            out.push('#');
        } else {
            for c in attr.value.chars() {
                match c {
                    '&' => out.push_str("&amp;"),
                    '"' => out.push_str("&quot;"),
                    '<' => out.push_str("&lt;"),
                    '>' => out.push_str("&gt;"),
                    c => out.push(c),
                }
            }
        }
        out.push('"');
    }
    if tag.self_closing {
        out.push_str(" /");
    }
    out.push('>');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn attrs(t: &StartTag) -> Vec<(String, String)> {
        t.tag
            .attrs
            .iter()
            .map(|a| (attribute_name(a), a.value.to_string()))
            .collect()
    }

    #[test]
    fn reads_every_quoting_style_and_locates_each_tag() {
        let text = "<p>x</p><a href=Private.md>a</a> <A HREF = 'Q'>b</A>\n<svg><use xlink:href=\"#R\"/></svg><img title=\"a<b\" src=\"S&#46;md\">";
        let tokens = tokenize(text);
        assert!(!tokens.unterminated);
        let found: Vec<(&str, Vec<(String, String)>)> = tokens
            .start_tags
            .iter()
            .map(|t| (&text[t.range.clone()], attrs(t)))
            .collect();
        assert_eq!(found[0].0, "<p>");
        assert_eq!(found[1].0, "<a href=Private.md>");
        assert_eq!(found[1].1, vec![("href".into(), "Private.md".into())]);
        assert_eq!(found[2].0, "<A HREF = 'Q'>");
        assert_eq!(found[2].1, vec![("href".into(), "Q".into())]);
        assert_eq!(found[4].0, "<use xlink:href=\"#R\"/>");
        assert_eq!(found[4].1, vec![("xlink:href".into(), "#R".into())]);
        assert_eq!(found[5].0, "<img title=\"a<b\" src=\"S&#46;md\">");
        assert_eq!(found[5].1[1], ("src".into(), "S.md".into()));
    }

    #[test]
    fn an_unterminated_tag_is_reported() {
        assert!(tokenize("<div>\n<a href=\"Private.md").unterminated);
        assert!(!tokenize("<div>\n<a href=\"x\">").unterminated);
    }

    #[test]
    fn rewrite_blanks_only_the_named_values() {
        let tokens = tokenize("<a class=x href=P.md title='a\"b'>");
        let tag = &tokens.start_tags[0].tag;
        assert_eq!(
            rewrite(tag, &[false, true, false]),
            "<a class=\"x\" href=\"#\" title=\"a&quot;b\">"
        );
    }

    #[test]
    fn rewrite_in_place_changes_only_the_named_values() {
        let one = |text: &str, private: &[bool]| {
            let tag = tags_of(text).remove(0);
            rewrite_in_place(text, &tag, private)
        };
        assert_eq!(
            one(
                "<Word <A  HREF='x y' Title=T/u disabled>",
                &[false, true, false, false]
            )
            .unwrap(),
            "<Word <A  HREF=\"#\" Title=T/u disabled>"
        );
        assert_eq!(
            one("<a href=x data-n = \"1\" />", &[true, false]).unwrap(),
            "<a href=\"#\" data-n = \"1\" />"
        );
        // A repeated attribute is dropped by the tokenizer: written out whole.
        assert_eq!(one("<a href=x href=y>", &[true]), None);
    }

    #[test]
    fn srcset_lists_each_candidate() {
        assert_eq!(
            urls_of("srcset", "a.png 1x, P.md 2x"),
            vec!["a.png 1x, P.md 2x", "a.png", "P.md"]
        );
    }
}
