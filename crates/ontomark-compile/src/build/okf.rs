//! The OKF v0.2 bundle export and the JSON-LD context.
//!
//! `okf/` is the **exchange** form: an `index.md` (OKF §8) plus one markdown
//! concept file per public class, each carrying the lifecycle and trust block
//! in frontmatter. It is not a second copy of the vault — it is the
//! redacted, public projection, which is why it is generated from the
//! projected corpus rather than copied from disk.

use std::fmt::Write as _;

use crate::input::vocabulary::Vocabulary;
use serde_json::{json, Value};

use crate::ir::model::{ClassRecord, Corpus, RELATION_KEYS};
use crate::profile::Profile;

/// One file of the OKF bundle.
#[derive(Debug, Clone)]
pub struct BundleFile {
    /// Path relative to `okf/`.
    pub path: String,
    /// File contents.
    pub content: String,
}

/// Build the JSON-LD context document (`context/v1.jsonld`).
///
/// Every relation the vocabulary declares gets a term mapping, so a consumer
/// can expand the page API's camelCase keys without a second lookup table.
#[must_use]
pub fn context(profile: &Profile, vocab: &Vocabulary) -> Value {
    let iris = &profile.iris;
    let mut ctx = serde_json::Map::new();
    ctx.insert(
        iris.vocabulary_prefix.clone(),
        json!(iris.vocabulary_namespace),
    );
    ctx.insert(iris.class_prefix.clone(), json!(iris.class_base()));
    ctx.insert(
        iris.individual_prefix.clone(),
        json!(iris.individual_base()),
    );
    ctx.insert("owl".into(), json!("http://www.w3.org/2002/07/owl#"));
    ctx.insert(
        "rdfs".into(),
        json!("http://www.w3.org/2000/01/rdf-schema#"),
    );
    ctx.insert("xsd".into(), json!("http://www.w3.org/2001/XMLSchema#"));
    ctx.insert("prov".into(), json!("http://www.w3.org/ns/prov#"));
    ctx.insert("skos".into(), json!("http://www.w3.org/2004/02/skos/core#"));
    for (key, def) in &vocab.relations {
        ctx.insert(
            vocab.json_key(key),
            json!({ "@id": vocab.expand(&def.owl), "@type": "@id" }),
        );
    }
    for key in vocab.scalars.keys() {
        ctx.insert(
            key.clone(),
            json!(format!("{}{key}", iris.vocabulary_namespace)),
        );
    }
    json!({ "@context": Value::Object(ctx) })
}

/// Build the version 2 JSON-LD context (`context/v2.jsonld`, also served
/// at `ns/v2.jsonld`), ADR-OM-012.
///
/// Version 1 maps relation keys and scalars to IRIs but leaves most of the
/// page API unmapped and coins `vc:<key>` for every scalar, even one whose
/// vocabulary entry names a different property (`domain` is
/// `vc:sourceDomain`). Version 2 is the closed context of the page API
/// document: every key [`super::page_api`] emits has a term, scalars use
/// their vocabulary `owl:` property and datatype, link objects (`{id,
/// label}`) are nodes, and the `certification` block carries the
/// field-level review state. Version 1 is left byte-for-byte as it was:
/// its URL is versioned and already consumed.
#[must_use]
pub fn context_v2(profile: &Profile, vocab: &Vocabulary) -> Value {
    let iris = &profile.iris;
    let vc = iris.vocabulary_prefix.as_str();
    let mut ctx = serde_json::Map::new();
    ctx.insert("@version".into(), json!(1.1));
    ctx.insert(vc.to_owned(), json!(iris.vocabulary_namespace));
    ctx.insert(iris.class_prefix.clone(), json!(iris.class_base()));
    ctx.insert(
        iris.individual_prefix.clone(),
        json!(iris.individual_base()),
    );
    for (prefix, ns) in [
        ("owl", "http://www.w3.org/2002/07/owl#"),
        ("rdf", "http://www.w3.org/1999/02/22-rdf-syntax-ns#"),
        ("rdfs", "http://www.w3.org/2000/01/rdf-schema#"),
        ("xsd", "http://www.w3.org/2001/XMLSchema#"),
        ("prov", "http://www.w3.org/ns/prov#"),
        ("skos", "http://www.w3.org/2004/02/skos/core#"),
    ] {
        ctx.insert(prefix.into(), json!(ns));
    }
    let local = |name: &str| format!("{vc}:{name}");
    // Node identity and the link objects every list holds.
    ctx.insert("id".into(), json!("@id"));
    ctx.insert("label".into(), json!("rdfs:label"));
    ctx.insert("title".into(), json!("rdfs:label"));
    ctx.insert("slug".into(), json!(local("slug")));
    ctx.insert(
        "public".into(),
        json!({ "@id": local("public"), "@type": "xsd:boolean" }),
    );
    ctx.insert(
        "classIri".into(),
        json!({ "@id": local("classIri"), "@type": "@id" }),
    );
    ctx.insert(
        "entityType".into(),
        json!({ "@id": "rdf:type", "@type": "@vocab" }),
    );
    ctx.insert("Class".into(), json!("owl:Class"));
    ctx.insert("Individual".into(), json!("owl:NamedIndividual"));
    ctx.insert("definition".into(), json!("rdfs:comment"));
    // Scalars: the vocabulary's own property and datatype.
    let scalar = |key: &str, json_key: &str, datatype: Option<&str>| -> (String, Value) {
        let id = vocab
            .scalars
            .get(key)
            .and_then(|d| d.owl.clone())
            .unwrap_or_else(|| local(key));
        let v = match datatype {
            Some(t) => json!({ "@id": id, "@type": t }),
            None => json!(id),
        };
        (json_key.to_owned(), v)
    };
    for (k, v) in [
        scalar("domain", "domain", None),
        scalar("maturity", "maturity", None),
        scalar("quality", "qualityScore", Some("xsd:float")),
    ] {
        ctx.insert(k, v);
    }
    let set = |id: String| json!({ "@id": id, "@container": "@set" });
    ctx.insert("subClassOf".into(), set("rdfs:subClassOf".into()));
    for (key, def) in &vocab.relations {
        ctx.insert(vocab.json_key(key), set(vocab.expand(&def.owl)));
    }
    ctx.insert("relationships".into(), json!(local("relations")));
    ctx.insert(
        "inheritedRelations".into(),
        json!(local("inheritedRelations")),
    );
    ctx.insert(
        "inferredSuperClasses".into(),
        set(local("inferredSuperClass")),
    );
    ctx.insert("wikilinks".into(), set(local("wikilink")));
    ctx.insert("backlinks".into(), set(local("backlink")));
    ctx.insert(
        "provenance".into(),
        json!({
            "@id": "prov:qualifiedAttribution",
            "@context": {
                "wasAttributedTo": { "@id": "prov:agent", "@type": "@id" },
                "actor": local("actor"),
            },
        }),
    );
    ctx.insert(
        "certification".into(),
        json!({
            "@id": local("certification"),
            "@context": {
                "state": local("certificationState"),
                "keys": { "@id": local("certifiedKey"), "@container": "@set" },
            },
        }),
    );
    json!({ "@context": Value::Object(ctx) })
}

/// Version 3 adds content-binding freshness without changing either legacy context.
#[must_use]
pub fn context_v3(profile: &Profile, vocab: &Vocabulary) -> Value {
    let mut context = context_v2(profile, vocab);
    let vc = &profile.iris.vocabulary_prefix;
    context["@context"]["reviewBinding"] = json!({
        "@id": format!("{vc}:reviewBinding"),
        "@context": {
            "current": {"@id": format!("{vc}:currentReviewCount"), "@type": "xsd:nonNegativeInteger"},
            "stale": {"@id": format!("{vc}:staleReviewCount"), "@type": "xsd:nonNegativeInteger"},
            "unbound": {"@id": format!("{vc}:unboundReviewCount"), "@type": "xsd:nonNegativeInteger"}
        }
    });
    context
}

/// The version 5 context (vocabulary 3, ADR-VG-010 §8, ADR-OM-014 amendment of
/// 2026-12-04): version 3's terms plus the page API's time and recall keys.
/// Written by `build` only for a vocabulary of version 3 or later.
///
/// `validFrom` and `validUntil` are memory-ontology's `temporal:` terms
/// (CC BY 4.0, `https://w3id.org/agent-memory/temporal#`),
/// `xsd:dateTimeStamp`. Version 4 carried the same keys under memory-ontology's
/// earlier placeholder namespace (ADR-OM-014 records it); it is no longer built, because no
/// vocabulary 3 build cites it and a versioned context may not change its
/// bytes. Version 5 is its replacement, not an edit of it.
#[must_use]
pub fn context_v5(profile: &Profile, vocab: &Vocabulary) -> Value {
    let mut context = context_v3(profile, vocab);
    let vc = &profile.iris.vocabulary_prefix;
    context["@context"]["temporal"] = json!(crate::build::turtle::TEMPORAL);
    context["@context"]["validFrom"] =
        json!({ "@id": "temporal:validFrom", "@type": "xsd:dateTimeStamp" });
    context["@context"]["validUntil"] =
        json!({ "@id": "temporal:validUntil", "@type": "xsd:dateTimeStamp" });
    context["@context"]["provenance"]["@context"]["via"] = json!(format!("{vc}:via"));
    context["@context"]["recallable"] =
        json!({ "@id": format!("{vc}:recallable"), "@type": "xsd:boolean" });
    context["@context"]["sources"] = json!({
        "@id": format!("{vc}:source"),
        "@container": "@set",
        "@context": {
            "id": format!("{vc}:sourceId"),
            "rel": format!("{vc}:sourceRel"),
            "resource": { "@id": format!("{vc}:sourceTarget"), "@type": "@id" },
            "at": format!("{vc}:sourceAt"),
            "locator": format!("{vc}:sourceLocator"),
        },
    });
    context
}

/// Build the OKF bundle: `index.md` plus `concepts/<slug>.md` per public class.
#[must_use]
pub fn bundle(
    profile: &Profile,
    corpus: &Corpus,
    vocab: &Vocabulary,
    generation_id: &str,
) -> Vec<BundleFile> {
    let mut classes: Vec<&ClassRecord> = corpus.public_classes().collect();
    classes.sort_by_key(|r| r.class_slug());

    let title = if profile.dataset.bundle_title.is_empty() {
        "Knowledge Bundle"
    } else {
        profile.dataset.bundle_title.as_str()
    };
    let mut files = Vec::with_capacity(classes.len() + 1);
    let mut index = String::new();
    let _ = writeln!(index, "---");
    let _ = writeln!(index, "okf_version: \"0.2\"");
    let _ = writeln!(index, "type: Index");
    let _ = writeln!(index, "title: {title}");
    let _ = writeln!(index, "generation: {generation_id}");
    let _ = writeln!(index, "vocabulary_version: {}", vocab.version);
    let _ = writeln!(index, "concept_count: {}", classes.len());
    let _ = writeln!(index, "---");
    let _ = writeln!(index);
    let _ = writeln!(index, "# {title}");
    let _ = writeln!(index);
    let _ = writeln!(
        index,
        "{} concepts, exported from generation `{generation_id}`.",
        classes.len()
    );
    let _ = writeln!(index);

    for record in &classes {
        let slug = record.class_slug();
        let _ = writeln!(
            index,
            "- [{}](concepts/{slug}.md) — `{}`",
            record.label, record.iri
        );
        files.push(BundleFile {
            path: format!("concepts/{slug}.md"),
            content: concept_file(record),
        });
    }

    files.insert(
        0,
        BundleFile {
            path: "index.md".to_owned(),
            content: index,
        },
    );
    files
}

fn concept_file(record: &ClassRecord) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "---");
    let _ = writeln!(out, "okf_version: \"0.2\"");
    let _ = writeln!(out, "type: {}", record.entity_type.as_str());
    let _ = writeln!(out, "title: {}", yaml_scalar(&record.label));
    let _ = writeln!(out, "resource: {}", record.iri);
    if !record.domain.is_empty() {
        let _ = writeln!(out, "domain: {}", yaml_scalar(&record.domain));
    }
    // OKF `description`: a SHORT form of the definition, derived here rather
    // than authored. The page's definition is its leading paragraph — 451
    // characters at the median — and the same character cap the scaffold index
    // uses applies, so the two artefacts agree on what "short" means and the
    // rule stays Python's (characters, not bytes).
    if !record.definition.is_empty() {
        let _ = writeln!(
            out,
            "description: {}",
            yaml_scalar(&crate::build::indexes::truncate_definition(
                &record.definition
            ))
        );
    }
    let _ = writeln!(out, "maturity: {}", yaml_scalar(&record.maturity));
    let _ = writeln!(out, "quality: {}", record.quality);
    if !record.sub_class_of.is_empty() {
        let _ = writeln!(out, "is-a:");
        for r in &record.sub_class_of {
            let _ = writeln!(out, "  - {}", r.iri);
        }
    }
    for (_, json_key) in RELATION_KEYS {
        let refs = record.relation(json_key);
        if refs.is_empty() {
            continue;
        }
        let _ = writeln!(out, "{json_key}:");
        for r in refs {
            let _ = writeln!(out, "  - {}", r.iri);
        }
    }
    for (key, value) in &record.attestations {
        let _ = writeln!(out, "{key}: {value}");
    }
    let _ = writeln!(out, "---");
    let _ = writeln!(out);
    let _ = writeln!(out, "# {}", record.label);
    if !record.definition.is_empty() {
        let _ = writeln!(out);
        let _ = writeln!(out, "{}", record.definition);
    }
    out
}

/// Quote a YAML scalar when it could otherwise be misread.
fn yaml_scalar(s: &str) -> String {
    let needs_quotes = s.is_empty()
        || s.starts_with(|c: char| c.is_whitespace())
        || s.ends_with(|c: char| c.is_whitespace())
        || s.contains(": ")
        || s.contains(" #")
        || s.starts_with([
            '&', '*', '!', '|', '>', '\'', '"', '%', '@', '`', '-', '?', ':', '[', ']', '{', '}',
            ',',
        ])
        || matches!(
            s.to_ascii_lowercase().as_str(),
            "true" | "false" | "null" | "yes" | "no" | "on" | "off" | "~"
        );
    if needs_quotes {
        format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
    } else {
        s.to_owned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::model::{EntityType, Ref};
    use crate::profile::testing::est;
    use indexmap::IndexMap;

    fn vocab() -> Vocabulary {
        Vocabulary::from_yaml_str(
            r#"
version: 3
namespace: "urn:ngm:class:"
relations:
  is-a:     { owl: "rdfs:subClassOf" }
  requires: { owl: "vc:requires", json_key: requires }
scalars:
  domain: { type: text }
"#,
        )
        .unwrap()
    }

    fn record(id: &str) -> ClassRecord {
        ClassRecord {
            page_id: id.to_owned(),
            slug: crate::input::slug::slugify(id),
            title: id.to_owned(),
            public: true,
            page_iri: String::new(),
            iri: format!("urn:ngm:class:{}", crate::input::slug::slugify(id)),
            label: id.to_owned(),
            entity_type: EntityType::Class,
            domain: "blockchain".into(),
            definition: "A definition.".into(),
            maturity: "established".into(),
            quality: 0.5,
            legacy_term_id: String::new(),
            attestations: Default::default(),
            generated_by: None,
            certification: crate::input::okf::Certification::default(),
            v3: None,
            sub_class_of: Vec::new(),
            instance_of: Vec::new(),
            relations: IndexMap::new(),
            links: Vec::new(),
            body: String::new(),
            has_ontology: true,
            defines_as: Vec::new(),
        }
    }

    fn corpus_of(records: Vec<ClassRecord>) -> Corpus {
        let mut by_class_slug = IndexMap::new();
        for (i, r) in records.iter().enumerate() {
            by_class_slug.entry(r.class_slug()).or_insert(i);
        }
        Corpus {
            records,
            by_class_slug,
        }
    }

    #[test]
    fn the_context_maps_every_declared_relation() {
        let ctx = context(est(), &vocab());
        assert_eq!(
            ctx["@context"]["requires"]["@id"],
            "https://narrativegoldmine.com/ns/v1#requires"
        );
        assert_eq!(ctx["@context"]["requires"]["@type"], "@id");
        assert!(ctx["@context"]["domain"].is_string());
    }

    #[test]
    fn the_bundle_has_an_index_and_one_file_per_class() {
        let files = bundle(
            est(),
            &corpus_of(vec![record("Zeta"), record("Alpha")]),
            &vocab(),
            "visionGraph@abc",
        );
        assert_eq!(files.len(), 3);
        assert_eq!(files[0].path, "index.md");
        assert_eq!(files[1].path, "concepts/alpha.md");
        assert_eq!(files[2].path, "concepts/zeta.md");
        assert!(files[0].content.contains("concept_count: 2"));
        assert!(files[0].content.contains("visionGraph@abc"));
    }

    #[test]
    fn a_concept_file_carries_the_okf_block_and_relations() {
        let mut r = record("Graph");
        r.sub_class_of = vec![Ref {
            iri: "urn:ngm:class:thing".into(),
            label: "Thing".into(),
        }];
        r.relations.insert(
            "requires",
            vec![Ref {
                iri: "urn:ngm:class:store".into(),
                label: "Store".into(),
            }],
        );
        let files = bundle(est(), &corpus_of(vec![r]), &vocab(), "g");
        let c = &files[1].content;
        assert!(c.contains("okf_version: \"0.2\""));
        assert!(c.contains("resource: urn:ngm:class:graph"));
        assert!(c.contains("is-a:\n  - urn:ngm:class:thing"));
        assert!(c.contains("requires:\n  - urn:ngm:class:store"));
        assert!(c.contains("# Graph"));
        assert!(c.contains("A definition."));
    }

    #[test]
    fn private_classes_never_reach_the_bundle() {
        let mut r = record("Secret");
        r.public = false;
        assert_eq!(bundle(est(), &corpus_of(vec![r]), &vocab(), "g").len(), 1);
    }

    #[test]
    fn ambiguous_scalars_are_quoted() {
        assert_eq!(yaml_scalar("plain"), "plain");
        assert_eq!(yaml_scalar("true"), "\"true\"");
        assert_eq!(yaml_scalar("a: b"), "\"a: b\"");
        assert_eq!(yaml_scalar("- leading"), "\"- leading\"");
        assert_eq!(yaml_scalar(""), "\"\"");
    }
}
