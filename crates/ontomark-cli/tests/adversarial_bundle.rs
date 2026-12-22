//! The adversarial fixture bundle (`conformance/adversarial/`).
//!
//! A small vocabulary-3 corpus built to break consumers: private pages that
//! public pages link to, relate to, cite, embed and name in plain words (an
//! ordinary word, a two-letter name, an alias equal to a public page's title,
//! plural, upper-case, hyphenated and decomposed-Unicode spellings), working
//! pages whose two publication fields disagree, a page held back by its
//! folder, a source URL that needs percent-encoding, a renamed class, an alias,
//! and constructs that must refuse the build. `expected/inclusion.json` is the
//! contract, written by hand; `expected/{public,machine}.sha256` record the
//! emitted bytes, less what the host's libm decides.
//!
//! The rule it holds the build to (bundle contract 3, ADR-OM-014 note of 21
//! December 2026) is structural: no published file contains a reference to a
//! private page, and free text is never rewritten. This test walks the whole
//! output tree itself and parses every format it reads (Markdown links and the
//! staged frontmatter, IRIs in Turtle and the certificate, strings in JSON)
//! rather than searching bytes:
//!
//! * (a) no reference to a private page in any file;
//! * (b) each public free-text probe is byte-identical in exactly the files
//!   the contract says carry it;
//! * (c) no private page's own content anywhere (bytes, every file, the graph
//!   tiers included);
//! * (d) any text atom that holds a probe's key holds the whole probe, so the
//!   same sentence reads the same in every artefact.
//!
//! Consumers vendor the bundle by hash: `SHA256SUMS` lists every file in it,
//! and this test fails when a file is added, removed or changed without the
//! manifest. Set `ONTOMARK_BLESS=1` to rewrite the two artefact hash lists and
//! `SHA256SUMS` after a deliberate change; the inclusion contract is never
//! rewritten.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde_json::Value;
use sha2::{Digest, Sha256};

mod differential;

const GENERATED_AT: &str = "2026-12-20T00:00:00+00:00";
const COMMIT: &str = "0000000000000000000000000000000000000000";

fn bundle() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../conformance/adversarial")
        .canonicalize()
        .expect("conformance/adversarial")
}

fn bless() -> bool {
    std::env::var_os("ONTOMARK_BLESS").is_some()
}

fn contract() -> Value {
    serde_json::from_slice(
        &std::fs::read(bundle().join("expected/inclusion.json")).expect("inclusion.json"),
    )
    .expect("inclusion.json is JSON")
}

fn strings(v: &Value) -> BTreeSet<String> {
    v.as_array()
        .expect("an array")
        .iter()
        .map(|s| s.as_str().expect("a string").to_owned())
        .collect()
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// Every file under `root`, as `/`-separated relative paths, sorted.
fn files(root: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for entry in std::fs::read_dir(dir).expect("read_dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                walk(root, &path, out);
            } else {
                let rel = path.strip_prefix(root).expect("below root");
                let parts: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
                out.push(parts.join("/"));
            }
        }
    }
    let mut out = Vec::new();
    walk(root, root, &mut out);
    out.sort();
    out
}

/// `sha256sum` lines for every file under `root`.
///
/// `data/graph/overview.json` and the two generation markers are hashed
/// without what the host's libm decides ([`host_independent`]).
fn hash_list(root: &Path) -> String {
    files(root)
        .iter()
        .map(|rel| {
            let bytes = std::fs::read(root.join(rel)).expect("read");
            let digest = sha256_hex(&host_independent(rel, bytes));
            format!("{digest}  {rel}\n")
        })
        .collect()
}

/// The bytes to hash for `rel`: the file's own, except where they depend on the
/// host. The layout calls the host's `sin` and `cos`, and glibc releases differ
/// in the last bit, so a coordinate of the overview can round to another third
/// decimal (`conformance/golden/README.md`). The overview is therefore hashed
/// without its coordinates, and a marker without the hash and size it records
/// for the overview and for the other marker. `conformance.rs` holds the
/// coordinates themselves to a tolerance.
fn host_independent(rel: &str, bytes: Vec<u8>) -> Vec<u8> {
    const OVERVIEW: &str = "data/graph/overview.json";
    const MARKER: &str = "data/.generation.json";
    let overview = rel == OVERVIEW;
    if !overview && !rel.ends_with(".generation.json") {
        return bytes;
    }
    let mut value: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
    let (lists, keys) = if overview {
        (["nodes", "categories"].as_slice(), ["x", "y"])
    } else {
        (["artifacts"].as_slice(), ["sha256", "bytes"])
    };
    for list in lists {
        for entry in value[*list].as_array_mut().expect("a list") {
            if overview || [OVERVIEW, MARKER].iter().any(|n| entry["name"] == *n) {
                let entry = entry.as_object_mut().expect("an object");
                for key in keys {
                    entry.shift_remove(key).expect("a host-dependent field");
                }
            }
        }
    }
    serde_json::to_vec(&value).expect("JSON")
}

#[test]
fn the_hash_lists_do_not_depend_on_the_hosts_last_bit() {
    let hash = |rel: &str, json: String| sha256_hex(&host_independent(rel, json.into_bytes()));
    let overview = |y: &str, label: &str| {
        hash(
            "data/graph/overview.json",
            format!(
                r#"{{"nodes":[{{"label":"{label}","x":1.5,"y":{y}}}],"categories":[{{"x":2.5,"y":{y}}}]}}"#
            ),
        )
    };
    assert_eq!(overview("-291.395", "Kiln"), overview("-291.394", "Kiln"));
    assert_ne!(overview("-291.395", "Kiln"), overview("-291.395", "Oven"));
    let marker = |name: &str, digest: &str| {
        hash(
            ".generation.json",
            format!(r#"{{"artifacts":[{{"name":"{name}","sha256":"{digest}","bytes":9}}]}}"#),
        )
    };
    let overview = "data/graph/overview.json";
    assert_eq!(marker(overview, "aa"), marker(overview, "bb"));
    let turtle = "data/ontology.ttl";
    assert_ne!(marker(turtle, "aa"), marker(turtle, "bb"));
}

fn copy_tree(from: &Path, to: &Path) {
    for rel in files(from) {
        let target = to.join(&rel);
        std::fs::create_dir_all(target.parent().expect("parent")).expect("mkdir");
        std::fs::copy(from.join(&rel), &target).expect("copy");
    }
}

/// Copy the corpus into a scratch repository, with `extra` pages added.
fn scratch_repo(extra: &[(&str, &str)]) -> tempfile::TempDir {
    let repo = tempfile::tempdir().expect("scratch");
    copy_tree(&bundle().join("vault"), repo.path());
    for (page, into) in extra {
        let name = Path::new(page).file_name().expect("file name");
        std::fs::copy(bundle().join(page), repo.path().join(into).join(name)).expect("copy page");
    }
    repo
}

fn build(repo: &Path, out: &Path, scope: &str) -> Output {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_ontomark"));
    cmd.arg("--repo").arg(repo).arg("build");
    for flag in contract()["build"]["flags"][scope]
        .as_array()
        .expect("build flags for the scope")
    {
        let flag = flag.as_str().expect("a flag");
        match flag.strip_prefix("<out>") {
            Some(rest) => cmd.arg(format!("{}{rest}", out.display())),
            None => cmd.arg(flag),
        };
    }
    cmd.arg("--out")
        .arg(out)
        .args(["--generated-at", GENERATED_AT, "--source-commit", COMMIT])
        .output()
        .expect("run ontomark build")
}

/// Build the fixture in `scope` (`public` is `--vault all` with the Markdown
/// mirror and the certificate, as visionGraph's publish workflow runs it).
fn built(scope: &str) -> (tempfile::TempDir, PathBuf) {
    let repo = scratch_repo(&[]);
    let out = repo.path().join("out");
    let output = build(repo.path(), &out, scope);
    assert!(
        output.status.success(),
        "{scope} build failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    (repo, out)
}

/// The page documents of the v1 page API (`api/pages/**`), the domain index
/// excluded.
fn page_documents(out: &Path) -> Vec<Value> {
    let pages = out.join("api/pages");
    files(&pages)
        .into_iter()
        .filter(|rel| !rel.ends_with("_domain-index.json"))
        .map(|rel| {
            serde_json::from_slice(&std::fs::read(pages.join(rel)).expect("read")).expect("JSON")
        })
        .collect()
}

fn ids(docs: &[Value], key: &str) -> BTreeSet<String> {
    docs.iter()
        .filter_map(|d| d.get(key).and_then(Value::as_str).map(str::to_owned))
        .collect()
}

fn check_inclusion(scope: &str) {
    let expected = &contract()[scope];
    let (_repo, out) = built(scope);
    let docs = page_documents(&out);
    assert_eq!(
        ids(&docs, "id"),
        strings(&expected["page_ids"]),
        "{scope}: the page API publishes exactly the contract's page identities"
    );
    assert_eq!(
        ids(&docs, "classIri"),
        strings(&expected["class_iris"]),
        "{scope}: the page API publishes exactly the contract's class IRIs"
    );
    let v3_pages = out.join("api/v3/pages");
    let v3: Vec<String> = files(&v3_pages);
    let v1: Vec<String> = files(&out.join("api/pages"));
    assert_eq!(v3, v1, "{scope}: the v3 page API lists the same documents");
    if let Some(staged) = expected.get("staged") {
        let got: BTreeSet<String> = files(&out.join("publish")).into_iter().collect();
        assert_eq!(got, strings(staged), "{scope}: the staged publish tree");
    } else {
        assert!(!out.join("publish").exists(), "{scope}: no publish tree");
    }
    let scaffold: Value =
        serde_json::from_slice(&std::fs::read(out.join("data/scaffold-index.json")).expect("read"))
            .expect("JSON");
    let classes: BTreeSet<String> = scaffold["classes"]
        .as_object()
        .expect("classes")
        .keys()
        .map(|slug| format!("urn:ngm:class:{slug}"))
        .collect();
    assert_eq!(
        classes,
        strings(&expected["class_iris"]),
        "{scope}: the scaffold index holds exactly the public classes"
    );
}

/// One private page of the contract.
struct PrivatePage {
    page: String,
    /// Titles and aliases, lower-cased, for resolving link targets.
    names: BTreeSet<String>,
    /// Slugs and machine slugs, as published.
    slugs: BTreeSet<String>,
    iris: BTreeSet<String>,
    content: Vec<String>,
}

fn private_pages() -> Vec<PrivatePage> {
    contract()["private_pages"]
        .as_array()
        .expect("private_pages")
        .iter()
        .map(|p| PrivatePage {
            page: p["page"].as_str().expect("page").to_owned(),
            names: strings(&p["names"])
                .into_iter()
                .map(|n| n.to_lowercase())
                .collect(),
            slugs: strings(&p["slugs"]),
            iris: strings(&p["iris"]),
            content: strings(&p["content"]).into_iter().collect(),
        })
        .collect()
}

/// `true` when `iri` is one of `page`'s IRIs or minted under one.
fn names_private_iri(page: &PrivatePage, iri: &str) -> bool {
    page.iris.iter().any(|own| {
        iri == own
            || iri
                .strip_prefix(own.as_str())
                .is_some_and(|rest| rest.starts_with(['#', '/', '?']))
    })
}

/// What a file says, parsed by its format.
#[derive(Default)]
struct Parsed {
    /// Text atoms: JSON strings and keys, YAML strings, Turtle literals,
    /// certificate literal cells, Markdown body lines, other text lines.
    atoms: Vec<String>,
    /// IRIs: Turtle terms, certificate `<…>` cells, IRI-shaped JSON strings,
    /// and IRI-shaped tokens inside every atom.
    iris: Vec<String>,
    /// Markdown link destinations and wikilink targets, from Markdown bodies
    /// and from every text atom.
    links: Vec<String>,
}

fn has_scheme(s: &str) -> bool {
    s.split_once(':').is_some_and(|(scheme, rest)| {
        !rest.is_empty()
            && scheme.len() >= 2
            && scheme.starts_with(|c: char| c.is_ascii_alphabetic())
            && scheme
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    })
}

fn yaml_strings(value: &serde_norway::Value, out: &mut Vec<String>) {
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

fn json_strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|v| json_strings(v, out)),
        Value::Object(map) => {
            for (k, v) in map {
                out.push(k.clone());
                json_strings(v, out);
            }
        }
        _ => {}
    }
}

/// The lexical form of an N-Triples literal cell (`"…"@en`, `"…"^^<…>`).
fn ntriples_literal(cell: &str) -> Option<String> {
    let rest = cell.strip_prefix('"')?;
    let end = rest.rfind('"')?;
    let mut out = String::new();
    let mut chars = rest[..end].chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('u') => {
                let hex: String = chars.by_ref().take(4).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some('U') => {
                let hex: String = chars.by_ref().take(8).collect();
                out.extend(u32::from_str_radix(&hex, 16).ok().and_then(char::from_u32));
            }
            Some(other) => out.push(other),
            None => {}
        }
    }
    Some(out)
}

/// Wikilink targets and Markdown link destinations in `text`, read as a
/// tree (`differential::references`): code is not a link.
fn link_targets(text: &str, out: &mut Vec<String>) {
    for r in differential::references(text) {
        match r {
            differential::Reference::Wikilink(t) => out.push(t),
            differential::Reference::Destination(d) => out.push(format!("md:{d}")),
            differential::Reference::Text(_) => {}
        }
    }
}

fn parse(rel: &str, bytes: &[u8]) -> Parsed {
    let mut p = Parsed::default();
    let text = String::from_utf8_lossy(bytes).into_owned();
    if rel.ends_with(".md") {
        let (front, body) = text
            .strip_prefix("---\n")
            .and_then(|rest| {
                rest.find("\n---\n")
                    .map(|end| (&rest[..=end], &rest[end + 5..]))
                    .or_else(|| rest.strip_suffix("---\n").map(|f| (f, "")))
            })
            .unwrap_or(("", text.as_str()));
        if !front.is_empty() {
            let yaml: serde_norway::Value = serde_norway::from_str(front)
                .unwrap_or_else(|e| panic!("{rel}: the frontmatter is not YAML: {e}"));
            yaml_strings(&yaml, &mut p.atoms);
        }
        p.atoms.extend(body.lines().map(str::to_owned));
        // A body is read whole, so a fenced block is code.
        link_targets(body, &mut p.links);
    } else if rel.ends_with(".json") || rel.ends_with(".jsonld") {
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"));
        json_strings(&value, &mut p.atoms);
        p.iris.extend(
            p.atoms
                .iter()
                .filter(|s| has_scheme(s) && !s.contains(char::is_whitespace))
                .cloned(),
        );
    } else if rel.ends_with(".ttl") {
        for triple in oxttl::TurtleParser::new().for_slice(bytes) {
            let triple = triple.unwrap_or_else(|e| panic!("{rel} is not Turtle: {e}"));
            if let oxrdf::NamedOrBlankNode::NamedNode(n) = &triple.subject {
                p.iris.push(n.as_str().to_owned());
            }
            p.iris.push(triple.predicate.as_str().to_owned());
            match &triple.object {
                oxrdf::Term::NamedNode(n) => p.iris.push(n.as_str().to_owned()),
                oxrdf::Term::Literal(l) => {
                    p.atoms.push(l.value().to_owned());
                    p.iris.push(l.datatype().as_str().to_owned());
                }
                _ => {}
            }
        }
    } else if rel.ends_with(".tsv") {
        for cell in text.lines().flat_map(|l| l.split('\t')) {
            if let Some(iri) = cell.strip_prefix('<').and_then(|c| c.strip_suffix('>')) {
                p.iris.push(iri.to_owned());
            } else if let Some(literal) = ntriples_literal(cell) {
                p.atoms.push(literal);
            } else {
                p.atoms.push(cell.to_owned());
            }
        }
    } else if rel.ends_with(".bin") {
        // The graph tiers are binary: their IRIs and labels are read as the
        // UTF-8 runs they are stored as.
        p.atoms.extend(
            text.split(|c: char| c.is_control() || c == '\u{fffd}')
                .filter(|s| s.len() >= 4)
                .map(str::to_owned),
        );
    } else {
        p.atoms.extend(text.lines().map(str::to_owned));
    }
    let mut tokens = Vec::new();
    let mut links = std::mem::take(&mut p.links);
    for atom in &p.atoms {
        if !rel.ends_with(".md") {
            link_targets(atom, &mut links);
        }
        for token in atom.split(|c: char| {
            c.is_whitespace()
                || matches!(
                    c,
                    '<' | '>' | '"' | '\'' | '`' | '(' | ')' | '[' | ']' | '|' | ',' | ';'
                )
        }) {
            let token = token.trim_end_matches(['.', ':', '!', '?']);
            if has_scheme(token) {
                tokens.push(token.to_owned());
            }
        }
    }
    p.iris.extend(tokens);
    p.links = links;
    p
}

/// Every file of a build, parsed.
fn parsed_tree(out: &Path) -> Vec<(String, Vec<u8>, Parsed)> {
    files(out)
        .into_iter()
        .map(|rel| {
            let bytes = std::fs::read(out.join(&rel)).expect("read");
            let parsed = parse(&rel, &bytes);
            (rel, bytes, parsed)
        })
        .collect()
}

/// (a) No file holds a reference to a private page: no IRI of one (or minted
/// under one), no wikilink or Markdown link that resolves to one by its title,
/// alias or slug, and no JSON string that is one's slug.
fn check_no_reference(scope: &str) {
    let private = private_pages();
    let (_repo, out) = built(scope);
    let tree = parsed_tree(&out);
    let mut leaks = Vec::new();
    for (rel, _, parsed) in &tree {
        for iri in &parsed.iris {
            for page in private.iter().filter(|p| names_private_iri(p, iri)) {
                leaks.push(format!("{rel}: IRI {iri} names {}", page.page));
            }
        }
        for link in &parsed.links {
            let target = match link.strip_prefix("md:") {
                Some(dest) if has_scheme(dest) => {
                    for page in private.iter().filter(|p| names_private_iri(p, dest)) {
                        leaks.push(format!("{rel}: link to {dest} names {}", page.page));
                    }
                    continue;
                }
                Some(dest) => {
                    let path = dest.split(['#', '?']).next().unwrap_or(dest);
                    let last = path.rsplit('/').next().unwrap_or(path);
                    let decoded = last.replace("%20", " ");
                    decoded.strip_suffix(".md").unwrap_or(&decoded).to_owned()
                }
                None => {
                    let target = link.split('|').next().unwrap_or(link);
                    let target = target.strip_suffix('\\').unwrap_or(target);
                    let target = target.split('#').next().unwrap_or(target).trim();
                    // A path-qualified target names its last segment.
                    let target = target.rsplit('/').next().unwrap_or(target);
                    target.strip_suffix(".md").unwrap_or(target).to_owned()
                }
            };
            let lower = target.trim().to_lowercase();
            for page in &private {
                if page.names.contains(&lower) || page.slugs.contains(&lower) {
                    leaks.push(format!("{rel}: link [[{link}]] resolves to {}", page.page));
                }
            }
        }
        if rel.ends_with(".json") || rel.ends_with(".jsonld") {
            for atom in &parsed.atoms {
                for page in private.iter().filter(|p| p.slugs.contains(atom.as_str())) {
                    leaks.push(format!(
                        "{rel}: the string {atom:?} is {}'s slug",
                        page.page
                    ));
                }
            }
        }
    }
    assert!(
        leaks.is_empty(),
        "{scope} build holds references to private pages:\n{}",
        leaks.join("\n")
    );
}

/// (c) No private page's own content (body, summary, sources) is in any byte
/// of any file.
fn check_no_private_content(scope: &str) {
    let private = private_pages();
    let (_repo, out) = built(scope);
    let mut leaks = Vec::new();
    for rel in files(&out) {
        let text =
            String::from_utf8_lossy(&std::fs::read(out.join(&rel)).expect("read")).into_owned();
        for page in &private {
            for content in page.content.iter().filter(|c| text.contains(c.as_str())) {
                leaks.push(format!("{rel}: {}'s content {content:?}", page.page));
            }
        }
    }
    assert!(
        leaks.is_empty(),
        "{scope} build carries private content:\n{}",
        leaks.join("\n")
    );
}

/// (b) and (d): each free-text probe is in exactly the files the contract
/// names, byte for byte, and every text atom that holds a probe's key holds
/// the whole probe. A public page's identity fields are published as written.
fn check_free_text(scope: &str) {
    let c = contract();
    let source: String = files(&bundle().join("vault"))
        .iter()
        .map(|rel| std::fs::read_to_string(bundle().join("vault").join(rel)).expect("source"))
        .collect();
    let (_repo, out) = built(scope);
    let tree = parsed_tree(&out);
    let mut faults = Vec::new();
    for probe in c["free_text"].as_array().expect("free_text") {
        let key = probe["key"].as_str().expect("key");
        let text = probe["text"].as_str().expect("text");
        let free: String = text.replace(" (private link)", "");
        assert!(
            source.contains(free.trim_end_matches('.')),
            "the probe {text:?} is not the authors' text"
        );
        let mut carried = BTreeSet::new();
        for (rel, _, parsed) in &tree {
            for atom in &parsed.atoms {
                if atom.contains(text) {
                    carried.insert(rel.clone());
                } else if atom.contains(key) {
                    faults.push(format!(
                        "(d) {rel}: {atom:?} holds {key:?} but not the sentence {text:?}"
                    ));
                }
            }
        }
        let want = strings(&probe["carried_by"][scope]);
        if carried != want {
            faults.push(format!(
                "(b) {text:?}: carried by {carried:?}, the contract says {want:?}"
            ));
        }
    }
    for field in c["identity_fields"].as_array().expect("identity_fields") {
        let file = field["file"].as_str().expect("file");
        let Some((_, _, parsed)) = tree.iter().find(|(rel, _, _)| rel == file) else {
            assert_eq!(scope, "machine", "{file} is not written");
            continue;
        };
        let _ = parsed;
        let text = std::fs::read_to_string(out.join(file)).expect("read");
        let front = text
            .strip_prefix("---\n")
            .and_then(|rest| rest.split_once("\n---\n"))
            .map(|(f, _)| f)
            .expect("frontmatter");
        let yaml: serde_norway::Value = serde_norway::from_str(front).expect("YAML");
        let got: Vec<&str> = yaml[field["key"].as_str().expect("key")]
            .as_sequence()
            .map(|s| s.iter().filter_map(serde_norway::Value::as_str).collect())
            .unwrap_or_default();
        let want: Vec<&str> = field["value"]
            .as_array()
            .expect("value")
            .iter()
            .filter_map(Value::as_str)
            .collect();
        if got != want {
            faults.push(format!(
                "{file}: {} is {got:?}, written {want:?}",
                field["key"]
            ));
        }
    }
    for title in c["public_titles"].as_array().expect("public_titles") {
        let name = title["title"].as_str().expect("title");
        for file in strings(&title["files"][scope]) {
            if !out.join(&file).is_file() {
                faults.push(format!("{file}: missing, so {name:?} is not its file name"));
            }
        }
        let iri = title["label_iri"].as_str().expect("label_iri");
        let ttl = std::fs::read(out.join("data/ontology.ttl")).expect("ttl");
        let label = oxttl::TurtleParser::new()
            .for_slice(&ttl)
            .filter_map(Result::ok)
            .find(|t| {
                matches!(&t.subject, oxrdf::NamedOrBlankNode::NamedNode(n) if n.as_str() == iri)
                    && t.predicate.as_str() == "http://www.w3.org/2000/01/rdf-schema#label"
            })
            .and_then(|t| match t.object {
                oxrdf::Term::Literal(l) => Some(l.value().to_owned()),
                _ => None,
            });
        if label.as_deref() != Some(name) {
            faults.push(format!("{iri}: rdfs:label {label:?}, written {name:?}"));
        }
    }
    assert!(
        faults.is_empty(),
        "{scope} build does not publish free text as written:\n{}",
        faults.join("\n")
    );
}

fn check_hashes(scope: &str) {
    let (_repo, out) = built(scope);
    let got = hash_list(&out);
    let path = bundle().join(format!("expected/{scope}.sha256"));
    if bless() {
        std::fs::write(&path, &got).expect("bless");
    }
    let want = std::fs::read_to_string(&path).expect("expected hash list");
    assert_eq!(
        got, want,
        "{scope}: the emitted artefacts changed; if deliberate, rerun with ONTOMARK_BLESS=1 and review the diff"
    );
}

#[test]
fn the_public_build_publishes_exactly_the_inclusion_set() {
    check_inclusion("public");
}

#[test]
fn the_machine_build_publishes_exactly_the_inclusion_set() {
    check_inclusion("machine");
}

#[test]
fn the_public_build_holds_no_reference_to_a_private_page() {
    check_no_reference("public");
}

#[test]
fn the_machine_build_holds_no_reference_to_a_private_page() {
    check_no_reference("machine");
}

#[test]
fn the_public_build_publishes_free_text_as_written_everywhere() {
    check_free_text("public");
}

#[test]
fn the_machine_build_publishes_free_text_as_written_everywhere() {
    check_free_text("machine");
}

#[test]
fn no_build_carries_a_private_pages_content() {
    check_no_private_content("public");
    check_no_private_content("machine");
}

#[test]
fn an_alias_and_a_rename_keep_their_identities() {
    let (_repo, out) = built("public");
    let anchor: Value = serde_json::from_slice(
        &std::fs::read(out.join("api/pages/public-anchor.json")).expect("read"),
    )
    .expect("JSON");
    for edge in contract()["edges"].as_array().expect("edges") {
        let targets: BTreeSet<&str> = anchor["relationships"]
            [edge["relation"].as_str().expect("relation")]
        .as_array()
        .expect("relation list")
        .iter()
        .filter_map(|r| r["id"].as_str())
        .collect();
        assert!(
            targets.contains(edge["to"].as_str().expect("to")),
            "{edge}: got {targets:?}"
        );
    }
    let renamed: Value = serde_json::from_slice(
        &std::fs::read(out.join("api/pages/successor-name.json")).expect("read"),
    )
    .expect("JSON");
    assert_eq!(renamed["classIri"], "urn:ngm:class:original-name");
    let ttl = std::fs::read_to_string(out.join("data/ontology.ttl")).expect("ttl");
    assert!(
        ttl.contains("ngm:original-name a owl:Class"),
        "the renamed class keeps its IRI"
    );
    assert!(
        ttl.contains("<https://papers.example.org/list?author%5B0%5D=17>"),
        "the source URL is percent-encoded into a valid IRI"
    );
}

#[test]
fn wikilinks_name_the_page_an_alias_resolves_to() {
    for scope in ["public", "machine"] {
        let (_repo, out) = built(scope);
        let anchor: Value = serde_json::from_slice(
            &std::fs::read(out.join("api/pages/public-anchor.json")).expect("read"),
        )
        .expect("JSON");
        let slugs: Vec<&str> = anchor["wikilinks"]
            .as_array()
            .expect("wikilinks")
            .iter()
            .filter_map(|l| l["slug"].as_str())
            .collect();
        assert!(
            slugs.contains(&"alias-carrier"),
            "{scope}: the alias link lists its page: {slugs:?}"
        );
        assert!(
            !slugs.contains(&"carrier-synonym"),
            "{scope}: the alias slug is not a page: {slugs:?}"
        );
        assert_eq!(
            slugs.iter().filter(|s| **s == "alias-carrier").count(),
            1,
            "{scope}: listed once: {slugs:?}"
        );
    }
}

#[test]
fn an_unsupported_construct_refuses_the_build() {
    for case in contract()["refused"].as_array().expect("refused") {
        let page = case["page"].as_str().expect("page");
        let into = case["into"].as_str().expect("into");
        let code = case["code"].as_str().expect("code");
        let repo = scratch_repo(&[(page, into)]);
        let out = repo.path().join("out");
        for scope in ["public", "machine"] {
            let output = build(repo.path(), &out, scope);
            assert!(
                !output.status.success(),
                "{page}: the {scope} build must refuse"
            );
            let stderr = String::from_utf8_lossy(&output.stderr);
            assert!(
                stderr.contains(code),
                "{page}: refused with {code}, got {stderr}"
            );
            assert!(!out.exists(), "{page}: a refused build writes no bundle");
        }
    }
}

#[test]
fn the_public_artefacts_keep_their_recorded_hashes() {
    check_hashes("public");
}

#[test]
fn the_machine_artefacts_keep_their_recorded_hashes() {
    check_hashes("machine");
}

#[test]
fn the_manifest_lists_every_file_of_the_bundle() {
    let root = bundle();
    let listed: String = files(&root)
        .iter()
        .filter(|rel| rel.as_str() != "SHA256SUMS")
        .map(|rel| {
            let digest = sha256_hex(&std::fs::read(root.join(rel)).expect("read"));
            format!("{digest}  {rel}\n")
        })
        .collect();
    let path = root.join("SHA256SUMS");
    if bless() {
        std::fs::write(&path, &listed).expect("bless");
    }
    let want = std::fs::read_to_string(&path).expect("SHA256SUMS");
    assert_eq!(
        listed, want,
        "conformance/adversarial/SHA256SUMS does not match the bundle; consumers vendor by these hashes"
    );
}

/// `api/census.json` counts as public exactly what the build publishes: one
/// visibility rule, the held-back folder included, and both
/// vaults whenever both are published (`--vault all` and
/// `--scope machine` counted `knowledge/` only).
#[test]
fn the_census_counts_as_public_exactly_what_is_published() {
    for vault in ["working", "knowledge", "all"] {
        let repo = scratch_repo(&[]);
        let out = repo.path().join("out");
        let output = Command::new(env!("CARGO_BIN_EXE_ontomark"))
            .arg("--repo")
            .arg(repo.path())
            .args(["build", "--vault", vault, "--out"])
            .arg(&out)
            .args(["--generated-at", GENERATED_AT, "--source-commit", COMMIT])
            .output()
            .expect("run ontomark build");
        assert!(
            output.status.success(),
            "{vault}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let census: Value =
            serde_json::from_slice(&std::fs::read(out.join("api/census.json")).expect("census"))
                .expect("JSON");
        let published = files(&out.join("publish"))
            .iter()
            .filter(|rel| rel.as_str() != "index.md")
            .count();
        assert_eq!(
            census["public_pages"].as_u64(),
            Some(published as u64),
            "--vault {vault}: census {census} against {published} published page(s)"
        );
    }
    // The machine bundle publishes records, not a staged tree: its census
    // counts the page API's documents.
    let (_repo, out) = built("machine");
    let census: Value =
        serde_json::from_slice(&std::fs::read(out.join("api/census.json")).expect("census"))
            .expect("JSON");
    let records = page_documents(&out).len();
    assert_eq!(
        census["public_pages"].as_u64(),
        Some(records as u64),
        "machine: census {census} against {records} published record(s)"
    );
}

/// The resolver the build uses, over the fixture's vaults (both, under the
/// estate profile, as `--vault all` resolves them).
fn fixture_resolver(repo: &Path) -> ontomark_compile::build::redact::PrivateLinks {
    use ontomark_compile::input::page::{Vault, VaultKind};
    let vocab = ontomark_compile::input::vocabulary::Vocabulary::load(
        repo.join("ontology/vocabulary.yaml"),
    )
    .expect("vocabulary");
    let knowledge = Vault::load(repo.join("knowledge"), VaultKind::Knowledge).expect("knowledge");
    let working = Vault::load(repo.join("working"), VaultKind::Working).expect("working");
    ontomark_compile::build::redact::PrivateLinks::new_with(&[&knowledge, &working], Some(&vocab))
        .with_profile(&ontomark_profile_estate::profile())
}

/// The differential check: every published Markdown text
/// (the staged pages, the mirror and the OKF concepts, body and every
/// frontmatter string), read again as a tree by the parser, the HTML
/// tokenizer and Quartz's own transform, holds no link, image, embed,
/// autolink, definition, HTML attribute or IRI that the build's resolver
/// says names a page that is not public. It reads the output only, so it
/// holds however the redaction was done. The fixture page
/// `working/Reference Syntax.md` writes every reference construct.
fn check_differential(scope: &str) {
    use ontomark_compile::input::page::VaultKind;
    let (repo, out) = built(scope);
    let links = fixture_resolver(repo.path());
    let mut leaks = Vec::new();
    let mut read = 0;
    for rel in files(&out).into_iter().filter(|r| r.ends_with(".md")) {
        let home = if rel.starts_with("publish/working/") {
            VaultKind::Working
        } else {
            VaultKind::Knowledge
        };
        let text = std::fs::read_to_string(out.join(&rel)).expect("read");
        read += 1;
        for found in differential::private_references_in_file(&links, home, &text) {
            leaks.push(format!("{rel}: {found}"));
        }
    }
    assert!(read > 0, "{scope}: no Markdown read");
    assert!(
        leaks.is_empty(),
        "{scope}: the published Markdown, read as a tree, names private pages:\n{}",
        leaks.join("\n")
    );
}

#[test]
fn the_public_build_read_as_a_tree_names_no_private_page() {
    check_differential("public");
}

#[test]
fn the_machine_build_read_as_a_tree_names_no_private_page() {
    check_differential("machine");
}

/// The reference page's every construct is gone from its staged copy, its
/// code is as written but for wikilinks to private pages, and its
/// frontmatter keeps no slugified private link.
#[test]
fn every_reference_syntax_is_removed_and_code_is_kept() {
    let (_repo, out) = built("public");
    let staged =
        std::fs::read_to_string(out.join("publish/working/Reference Syntax.md")).expect("staged");
    let (_, body) = differential::split_page(&staged);
    for kept in [
        "`(private link)` in a span",
        "`[x](<Private Diary.md>)` as text",
        "(private link) in a closed block, beside [x](<Hidden Prototype.md>) as text",
        "[[Open Note#`|anchor]] (private link) `end`",
        "$`$ (private link) $`$",
        "```x``` is a paragraph, not a fence",
        "Every way a public page can write a reference",
    ] {
        assert!(body.contains(kept), "{kept:?} is as written:\n{body}");
    }
    for gone in [
        "Private%20Diary",
        "Hidden%20Prototype",
        "Tidewell.md",
        "[[Private Diary",
        "[[knowledge/",
        "[[../working/",
        "[[Tidewell#",
        "[[Shadow Model]]",
        "![[Hidden Prototype]]",
        "HiddenPrototype",
        "private-diary]]",
        "urn:ngm:class:hidden-prototype",
        "urn:ngm:class:tidewell",
        "urn:ngm:class:ai",
        "URN:NGM",
        "urn%3Angm",
        "urn:visionflow:page:private-diary",
        "obsidian://",
        "on the site: [[Private Diary]]",
        // Math, the anchor rewrite, the slugifier, a
        // retired page and an unclaimed page IRI.
        "[after math]",
        "[[Hidden\tPrototype]]",
        "[[Hidden\nPrototype]]",
        "[[Hidden\u{a0}Prototype]]",
        "Private Diary?",
        "Private Diary.html",
        "Tidewell.MD",
        "Private%20Diary.html",
        "Old Prototype",
        "Old%20Prototype",
        "prototype zero",
        "urn:ngm:class:old-prototype",
        "urn:visionflow:page:long-gone",
    ] {
        assert!(!body.contains(gone), "{gone:?} is still published:\n{body}");
    }
    let front = differential::split_page(&staged).0.unwrap_or("");
    assert!(!front.contains("see-also"), "{front}");
    assert!(
        !front.contains("Tidewell.html") && !front.contains("Hidden"),
        "{front}"
    );
    // The open fence at the end is read as prose, so its link goes too.
    assert!(body.trim_end().ends_with("```\n(private link)"), "{body}");
}

/// Nothing published depends on the
/// pages that are not published. Adding private pages (knowledge and
/// working), a journal and a template to the vault changes no published
/// file, not even the generation markers.
#[test]
fn adding_a_private_page_changes_no_published_file() {
    let (repo, before) = built("public");
    let page = |dir: &str, name: &str, text: &str| {
        let path = repo.path().join(dir).join(name);
        std::fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
        std::fs::write(path, text).expect("write");
    };
    page(
        "knowledge",
        "Quiet Class.md",
        "---\ntype: Class\npublic: false\nresource: urn:ngm:class:quiet-class\nstatus: draft\ngenerated: { by: did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a, at: '2026-12-01T00:00:00Z' }\n---\nA private class nobody links to.\n",
    );
    page(
        "working",
        "Quiet Note.md",
        "---\ntype: Note\nstatus: draft\npage_resource: urn:visionflow:page:quiet-note\nvisibility: private\ngenerated: { by: did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a, at: '2026-12-01T00:00:00Z' }\n---\nA private note nobody links to.\n",
    );
    page(
        "working/journals",
        "2031-02-03.md",
        "---\ntype: Journal\npage_resource: urn:visionflow:page:fixture-journal\nvisibility: private\ngenerated: { by: did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a, at: '2026-12-21T00:00:00Z' }\n---\nA day.\n",
    );
    page(
        "working/templates",
        "Note Template.md",
        "---\ntype: Note\n---\n",
    );
    let after = repo.path().join("out-after");
    let output = build(repo.path(), &after, "public");
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    // Every byte of every published file stays the same, the generation
    // markers included: their `content_digest` covers published content only,
    // so an observer of the marker cannot tell that a
    // private page was added.
    let (a, b) = (files(&before), files(&after));
    assert_eq!(a, b, "the published file list changed");
    let changed: Vec<&String> = a
        .iter()
        .filter(|rel| {
            std::fs::read(before.join(rel.as_str())).expect("read")
                != std::fs::read(after.join(rel.as_str())).expect("read")
        })
        .collect();
    assert!(
        changed.is_empty(),
        "published files changed when private pages were added: {changed:?}"
    );
}
