//! The differential check of structural redaction: read a
//! published Markdown text as a tree, the way the public site (Quartz) and
//! Obsidian read it, and list every reference it holds. It is independent of
//! how redaction was done: it never calls the redactor, only the parser, the
//! HTML tokenizer, Quartz's own text transform and wikilink expression, and,
//! to decide whether a reference names a page that is not public, the
//! resolver the build uses for public links.

#![allow(dead_code)] // each test binary uses part of it

use html5ever::tendril::StrTendril;
use html5ever::tokenizer::{
    BufferQueue, TagKind, Token, TokenSink, TokenSinkResult, Tokenizer, TokenizerOpts,
};
use ontomark_compile::build::redact::{quartz_text, PrivateLinks};
use ontomark_compile::input::page::VaultKind;
use pulldown_cmark::{Event, LinkType, Options, Parser, Tag, TagEnd};
use std::cell::RefCell;

/// Quartz's wikilink expression (`ofm.ts`, `wikilinkRegex`).
fn wikilink() -> &'static regex::Regex {
    static RE: std::sync::LazyLock<regex::Regex> = std::sync::LazyLock::new(|| {
        regex::Regex::new(r"!?\[\[([^\[\]\|\#\\]+)?(#+[^\[\]\|\#\\]+)?(\\?\|[^\[\]\#]*)?\]\]")
            .expect("valid expression")
    });
    &RE
}

/// Attributes whose value is a URL or a list of URLs.
const URL_ATTRIBUTES: &[&str] = &[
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

/// One reference found in a text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reference {
    /// A wikilink or embed target, as written.
    Wikilink(String),
    /// A link, image, autolink or definition destination, or a URL-bearing
    /// HTML attribute value.
    Destination(String),
    /// Text outside code, or an attribute value, that may hold an IRI.
    Text(String),
}

#[derive(Default)]
struct Tags(RefCell<Vec<(String, String)>>);

impl TokenSink for Tags {
    type Handle = ();
    fn process_token(&self, token: Token, _line: u64) -> TokenSinkResult<()> {
        if let Token::TagToken(tag) = token {
            if tag.kind == TagKind::StartTag {
                for a in tag.attrs {
                    self.0.borrow_mut().push((
                        a.name.local.to_string().to_ascii_lowercase(),
                        a.value.to_string(),
                    ));
                }
            }
        }
        TokenSinkResult::Continue
    }
}

/// Every `(attribute, value)` of every start tag in `html`.
fn attributes(html: &str) -> Vec<(String, String)> {
    let tokenizer = Tokenizer::new(Tags::default(), TokenizerOpts::default());
    let queue = BufferQueue::default();
    queue.push_back(StrTendril::from_slice(html));
    let _ = tokenizer.feed(&queue);
    tokenizer.end();
    tokenizer.sink.0.take()
}

fn html_references(html: &str, out: &mut Vec<Reference>) {
    for (name, value) in attributes(html) {
        out.push(Reference::Text(value.clone()));
        if URL_ATTRIBUTES.contains(&name.as_str()) {
            out.push(Reference::Destination(value.clone()));
            if name == "srcset" {
                for candidate in value.split(',') {
                    if let Some(url) = candidate.split_whitespace().next() {
                        out.push(Reference::Destination(url.to_owned()));
                    }
                }
            }
        }
        for caps in wikilink().captures_iter(&value) {
            if let Some(t) = caps.get(1) {
                out.push(Reference::Wikilink(t.as_str().to_owned()));
            }
        }
    }
}

fn flush(run: &mut String, out: &mut Vec<Reference>) {
    if run.is_empty() {
        return;
    }
    for caps in wikilink().captures_iter(run) {
        if let Some(t) = caps.get(1) {
            out.push(Reference::Wikilink(t.as_str().to_owned()));
        }
    }
    out.push(Reference::Text(std::mem::take(run)));
}

/// Every reference in `text`: read as Obsidian reads it (CommonMark, GFM and
/// wikilinks) and as the site reads it (Quartz's transform, CommonMark and
/// GFM, and Quartz's wikilink expression over the parsed text). Code is what
/// the parser says is code and holds no reference.
#[must_use]
pub fn references(text: &str) -> Vec<Reference> {
    let mut out = Vec::new();
    let quartz = quartz_text(text);
    for (source, wikilinks) in [(text, true), (quartz.as_str(), false)] {
        let mut options = Options::ENABLE_TABLES
            | Options::ENABLE_FOOTNOTES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_GFM;
        if wikilinks {
            options |= Options::ENABLE_WIKILINKS;
        }
        let parser = Parser::new_ext(source, options);
        for (_, def) in parser.reference_definitions().iter() {
            out.push(Reference::Destination(def.dest.to_string()));
            out.push(Reference::Text(def.dest.to_string()));
        }
        let mut run = String::new();
        let mut in_code = false;
        let mut html = String::new();
        for event in parser {
            match event {
                Event::Start(Tag::Link {
                    link_type,
                    dest_url,
                    title,
                    ..
                })
                | Event::Start(Tag::Image {
                    link_type,
                    dest_url,
                    title,
                    ..
                }) => {
                    flush(&mut run, &mut out);
                    if matches!(link_type, LinkType::WikiLink { .. }) {
                        out.push(Reference::Wikilink(dest_url.to_string()));
                    } else {
                        out.push(Reference::Destination(dest_url.to_string()));
                    }
                    out.push(Reference::Text(dest_url.to_string()));
                    out.push(Reference::Text(title.to_string()));
                }
                Event::Start(Tag::CodeBlock(_)) => {
                    flush(&mut run, &mut out);
                    in_code = true;
                }
                Event::End(TagEnd::CodeBlock) => in_code = false,
                Event::Text(t) if !in_code => run.push_str(&t),
                Event::SoftBreak => run.push('\n'),
                Event::Html(t) => {
                    flush(&mut run, &mut out);
                    html.push_str(&t);
                }
                Event::End(TagEnd::HtmlBlock) => {
                    html_references(&std::mem::take(&mut html), &mut out);
                }
                Event::InlineHtml(t) => {
                    flush(&mut run, &mut out);
                    html_references(&t, &mut out);
                }
                Event::Text(_) => {}
                _ => flush(&mut run, &mut out),
            }
        }
        flush(&mut run, &mut out);
    }
    out
}

/// The references in `text` (a page of the `home` vault) that name a page
/// that is not public, by the build's resolver, each described for a report.
#[must_use]
pub fn private_references(links: &PrivateLinks, home: VaultKind, text: &str) -> Vec<String> {
    references(text)
        .into_iter()
        .filter_map(|r| {
            let private = match &r {
                Reference::Wikilink(t) => links.names_private(home, t, true),
                Reference::Destination(d) => {
                    links.names_private(home, d, false) || links.holds_private_iri(d)
                }
                Reference::Text(t) => links.holds_private_iri(t),
            };
            private.then(|| format!("{r:?}"))
        })
        .collect()
}

/// The YAML frontmatter and body of a staged Markdown file.
#[must_use]
pub fn split_page(text: &str) -> (Option<&str>, &str) {
    text.strip_prefix("---\n")
        .and_then(|rest| {
            rest.find("\n---\n")
                .map(|end| (Some(&rest[..=end]), &rest[end + 5..]))
                .or_else(|| rest.strip_suffix("---\n").map(|f| (Some(f), "")))
        })
        .unwrap_or((None, text))
}

/// Every string of a YAML value.
pub fn yaml_strings(value: &serde_norway::Value, out: &mut Vec<String>) {
    use serde_norway::Value as Yaml;
    match value {
        Yaml::String(s) => out.push(s.clone()),
        Yaml::Sequence(items) => items.iter().for_each(|v| yaml_strings(v, out)),
        Yaml::Mapping(map) => {
            for (k, v) in map {
                yaml_strings(k, out);
                yaml_strings(v, out);
            }
        }
        Yaml::Tagged(t) => yaml_strings(&t.value, out),
        _ => {}
    }
}

/// Every private reference in a staged or mirrored Markdown file: its body,
/// and every string of its frontmatter read as Markdown.
#[must_use]
pub fn private_references_in_file(
    links: &PrivateLinks,
    home: VaultKind,
    text: &str,
) -> Vec<String> {
    let (front, body) = split_page(text);
    let mut found = private_references(links, home, body);
    if let Some(front) = front {
        let yaml: serde_norway::Value = serde_norway::from_str(front).unwrap_or_default();
        let mut strings = Vec::new();
        yaml_strings(&yaml, &mut strings);
        for s in strings {
            found.extend(private_references(links, home, &s));
        }
    }
    found
}
