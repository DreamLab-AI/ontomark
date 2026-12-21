//! The typed-model profile `ingest` reads a vault through.
//!
//! `ontomark-ingest` works on [`ontomark_model::Profile`], while the CLI
//! loads vaults through the compiler's [`Vocabulary`]. For an estate-shaped
//! repository this module derives the model profile from that vocabulary, so
//! the keys a model may fill are exactly the `core` relations the vocabulary
//! declares (which `validate` accepts on a knowledge page) and entity IRIs
//! come from `resource`. A plain vault, which has no relations, reads as
//! `generic/1`.

use anyhow::Context as _;
use ontomark_compile::build::publish::HELD_BACK_DIRS;
use ontomark_compile::input::page::{VaultKind, UNPUBLISHED_DIRS};
use ontomark_compile::input::vocabulary::{RelationStatus, Vocabulary};
use ontomark_model::{
    DeclarativeProfile, KindSpec, PredicateForm, PredicateSpec, ProfileSpec, SkosRelation,
};

/// The form a relation's OWL property gives its key.
fn form_of(owl: &str) -> PredicateForm {
    match owl {
        "rdfs:subClassOf" => PredicateForm::SubClassOf,
        "rdf:type" => PredicateForm::ClassAssertion,
        "owl:equivalentClass" => PredicateForm::EquivalentClass,
        "owl:disjointWith" => PredicateForm::DisjointWith,
        "owl:sameAs" => PredicateForm::SameAs,
        "rdfs:subPropertyOf" => PredicateForm::SubPropertyOf,
        "skos:broader" => PredicateForm::Skos(SkosRelation::Broader),
        "skos:narrower" => PredicateForm::Skos(SkosRelation::Narrower),
        "skos:related" => PredicateForm::Skos(SkosRelation::Related),
        "skos:exactMatch" => PredicateForm::Skos(SkosRelation::ExactMatch),
        "skos:closeMatch" => PredicateForm::Skos(SkosRelation::CloseMatch),
        // A domain relation between two classes is a restriction on the
        // subject class; on an individual it is an object assertion.
        _ => PredicateForm::Existential,
    }
}

fn kind_of(owl: &str) -> Option<KindSpec> {
    match owl {
        "owl:Class" => Some(KindSpec::Class),
        "owl:NamedIndividual" => Some(KindSpec::Individual),
        "owl:ObjectProperty" => Some(KindSpec::ObjectProperty),
        "owl:DatatypeProperty" => Some(KindSpec::DataProperty),
        "owl:AnnotationProperty" => Some(KindSpec::AnnotationProperty),
        _ => None,
    }
}

/// Derive the model profile for `vocab`, reading the knowledge vault (what
/// `ingest` and `ground` read).
///
/// # Errors
/// When the vocabulary's prefixes or relation properties are not IRIs.
pub fn build(vocab: &Vocabulary) -> anyhow::Result<DeclarativeProfile> {
    build_for(vocab, VaultKind::Knowledge)
}

/// Derive the model profile for `vocab`, reading a vault of `kind`.
///
/// Publication follows the compiler's one rule
/// (`check::v3::state::is_published_in`): a version 3 working vault needs
/// `visibility: public` stated, and a page in a held-back folder (`_misc`,
/// `misc`, at any depth) is never public. The test below and the shared table
/// `conformance/visibility/cases.json` hold the two to the same answers.
///
/// # Errors
/// When the vocabulary's prefixes or relation properties are not IRIs.
pub fn build_for(vocab: &Vocabulary, kind: VaultKind) -> anyhow::Result<DeclarativeProfile> {
    let mut spec = spec_of(vocab);
    spec.visibility_required = vocab.is_v3() && kind == VaultKind::Working;
    spec.held_back_dirs = UNPUBLISHED_DIRS
        .iter()
        .chain(HELD_BACK_DIRS)
        .map(|d| (*d).to_owned())
        .collect();
    DeclarativeProfile::new(spec).context("deriving the ingest profile from the vocabulary")
}

/// The profile's spec before the vault's publication rule is applied.
fn spec_of(vocab: &Vocabulary) -> ProfileSpec {
    let relations: Vec<_> = vocab
        .relations
        .iter()
        .filter(|(_, r)| r.status == RelationStatus::Core)
        .collect();
    if relations.is_empty() {
        return DeclarativeProfile::generic().spec().clone();
    }
    ProfileSpec {
        id: "ontomark-cli/ingest-vocabulary/1".into(),
        prefixes: vocab
            .prefixes
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        type_key: "type".into(),
        kinds: vocab
            .types
            .iter()
            .filter_map(|(name, t)| kind_of(&t.owl).map(|k| (name.clone(), k)))
            .collect(),
        untyped: KindSpec::NotOntology,
        identity_key: "resource".into(),
        title_key: "title".into(),
        aliases_key: "aliases".into(),
        public_key: "public".into(),
        // The estate's one publication rule (ontomark-compile
        // `check::v3::state::is_published_in`), which ontomark-model cannot
        // call: ontomark-compile depends on it, not the other way round. Only a
        // YAML boolean `public: true` publishes, and a `visibility` that is not
        // `public` makes the page private; `build_for` adds the working vault's
        // rule and the held-back folders.
        lenient_booleans: false,
        visibility_key: Some("visibility".into()),
        visibility_required: false,
        held_back_dirs: Vec::new(),
        lifecycle_key: "status".into(),
        lifecycle: Vec::new(),
        predicates: relations
            .into_iter()
            .map(|(key, r)| {
                (
                    key.clone(),
                    PredicateSpec {
                        iri: r.owl.clone(),
                        form: form_of(&r.owl),
                        datatype: None,
                        domain: None,
                        range: None,
                        transitive: false,
                    },
                )
            })
            .collect(),
        curie_keys: false,
        reserved: Vec::new(),
        reference_namespaces: Vec::new(),
        publication: None,
        cycle_policy: ontomark_model::CyclePolicy::Warn,
        mint: None,
    }
}

#[cfg(test)]
mod tests {
    use ontomark_compile::check::v3::state::is_published_in;
    use ontomark_compile::input::page::{Page, VaultKind};
    use ontomark_model::{DocId, Profile as _};
    use ontomark_parse::Document;

    /// The compiler's one rule and the ingest profile built for each vault give
    /// the answer `conformance/visibility/cases.json` states, case by case: both
    /// vaults and the held-back folders (the model
    /// had no vault kind and no held-back folder, so a version 3 working page
    /// with `public: true` and no `visibility`, and a page under `misc/`, read
    /// as public). The WASM engine is held to the same table in its own crate.
    #[test]
    fn the_ingest_profile_reads_publication_as_the_compiler_does() {
        let table: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../conformance/visibility/cases.json"),
            )
            .expect("the shared visibility table"),
        )
        .expect("JSON");
        for yaml in [
            "version: 3\nnamespace: \"urn:ngm:class:\"\ntypes:\n  Class: { owl: \"owl:Class\" }\nrelations:\n  is-a: { owl: \"rdfs:subClassOf\" }\n",
            "version: 3\nnamespace: \"urn:ngm:class:\"\ntypes:\n  Class: { owl: \"owl:Class\" }\n",
        ] {
            let vocab =
                ontomark_compile::input::vocabulary::Vocabulary::from_yaml_str(yaml).unwrap();
            for case in table["cases"].as_array().expect("cases") {
                let kind = match case["vault"].as_str() {
                    Some("knowledge") => VaultKind::Knowledge,
                    Some("working") => VaultKind::Working,
                    other => panic!("unknown vault {other:?}"),
                };
                let path = case["path"].as_str().expect("path");
                let fields = case["fields"].as_str().expect("fields");
                let want = case["public"].as_bool().expect("public");
                let text = format!("---\ntype: Class\nresource: urn:ngm:class:x\n{fields}---\nBody.\n");
                let id = path.strip_suffix(".md").unwrap_or(path);
                let page = Page::parse(format!("/v/{path}"), path, id, &text).unwrap();
                let compiler = is_published_in(&page, kind, Some(&vocab));
                let profile = super::build_for(&vocab, kind).unwrap();
                let model = profile.is_public_at(&DocId::new(path), &Document::parse(&text));
                let why = case["why"].as_str().unwrap_or_default();
                assert_eq!(compiler, want, "compiler, {kind:?} {path} {fields:?}: {why}");
                assert_eq!(
                    model,
                    want,
                    "{}, {kind:?} {path} {fields:?}: {why}",
                    profile.spec().id
                );
            }
        }
    }

    /// The three entry points of the publication rule (the compiler's
    /// `is_published_in`, the model's profile built for each vault and the
    /// WASM estate engine) call one function,
    /// `ontomark_parse::visibility::is_published`. This
    /// generates the two publication fields in every YAML scalar form (plain,
    /// quoted and block strings; booleans in their YAML 1.1 and 1.2
    /// spellings and cases; nulls; numbers; tags; sequences; mappings;
    /// absent) at paths inside and outside the held-back, excluded and
    /// hidden folders, and asserts the three agree.
    mod one_rule {
        use ontomark_compile::check::v3::state::is_published_in;
        use ontomark_compile::input::page::{Page, VaultKind};
        use ontomark_model::{DocId, Profile as _};
        use ontomark_parse::Document;
        use proptest::prelude::*;

        const WORDS: &[&str] = &[
            "public", "private", "shared", "true", "false", "yes", "no", "on", "off", "y", "n",
            "1", "0", "1.0", "null", "~", "",
        ];
        const TAGS: &[&str] = &[
            "",
            "!!str ",
            "!!bool ",
            "!str ",
            "!<tag:yaml.org,2002:str> ",
            "!!null ",
            "!!int ",
        ];
        const PATHS: &[&str] = &[
            "X.md",
            "sub/X.md",
            "misc/X.md",
            "a/_misc/X.md",
            "journals/X.md",
            "templates/X.md",
            "sub/journals/X.md",
            ".hidden/X.md",
            "templates.md",
        ];

        /// One YAML value, written after `key: `.
        fn scalar() -> impl Strategy<Value = String> {
            (
                prop::sample::select(WORDS),
                0usize..3,
                0usize..7,
                prop::sample::select(TAGS),
                any::<bool>(),
            )
                .prop_map(|(word, case, style, tag, comment)| {
                    let word = match case {
                        0 => word.to_owned(),
                        1 => {
                            let mut c = word.chars();
                            c.next().map_or_else(String::new, |f| {
                                f.to_uppercase().collect::<String>() + c.as_str()
                            })
                        }
                        _ => word.to_uppercase(),
                    };
                    let note = if comment { " # a comment" } else { "" };
                    match style {
                        0 => format!("{tag}{word}{note}"),
                        1 => format!("{tag}'{word}'{note}"),
                        2 => format!("{tag}\"{word}\"{note}"),
                        3 => format!("{tag}|\n  {word}"),
                        4 => format!("{tag}>-\n  {word}"),
                        5 => format!("{tag}[{word}]{note}"),
                        _ => format!("{tag}{{v: {word}}}{note}"),
                    }
                })
        }

        fn page_text(public: Option<&str>, visibility: Option<&str>) -> String {
            let mut fields = String::new();
            if let Some(v) = public {
                fields = format!("{fields}public: {v}\n");
            }
            if let Some(v) = visibility {
                fields = format!("{fields}visibility: {v}\n");
            }
            format!("---\ntype: Class\nresource: urn:ngm:class:x\n{fields}---\nBody.\n")
        }

        fn vocab() -> ontomark_compile::input::vocabulary::Vocabulary {
            ontomark_compile::input::vocabulary::Vocabulary::from_yaml_str(
                "version: 3\nnamespace: \"urn:ngm:class:\"\ntypes:\n  Class: { owl: \"owl:Class\" }\nrelations:\n  is-a: { owl: \"rdfs:subClassOf\" }\n",
            )
            .expect("vocabulary")
        }

        /// `(compiler, model, wasm)` for one page.
        fn verdicts(kind: VaultKind, path: &str, text: &str) -> (bool, bool, bool) {
            let vocab = vocab();
            let id = path.strip_suffix(".md").unwrap_or(path);
            let compiler = Page::parse(format!("/v/{path}"), path, id, text)
                .is_ok_and(|page| is_published_in(&page, kind, Some(&vocab)));
            let doc = Document::parse(text);
            let model = super::super::build_for(&vocab, kind)
                .expect("profile")
                .is_public_at(&DocId::new(path), &doc);
            let root = match kind {
                VaultKind::Knowledge => "knowledge",
                VaultKind::Working => "working",
            };
            // The path carries its vault, so the host says it opened the
            // repository root (the kind is never inferred).
            let wasm = ontomark_wasm::profile::ProfileId::Estate
                .profile_in(ontomark_wasm::profile::VaultKind::Repository)
                .is_public_at(&DocId::new(format!("{root}/{path}")), &doc);
            (compiler, model, wasm)
        }

        proptest! {
            #![proptest_config(ProptestConfig::with_cases(4096))]
            #[test]
            fn every_entry_point_reads_publication_alike(
                public in prop::option::of(scalar()),
                visibility in prop::option::of(scalar()),
                working in any::<bool>(),
                path in prop::sample::select(PATHS),
            ) {
                let kind = if working { VaultKind::Working } else { VaultKind::Knowledge };
                let text = page_text(public.as_deref(), visibility.as_deref());
                let (compiler, model, wasm) = verdicts(kind, path, &text);
                prop_assert_eq!(compiler, model, "compiler and model, {:?} {}:\n{}", kind, path, text);
                prop_assert_eq!(compiler, wasm, "compiler and WASM, {:?} {}:\n{}", kind, path, text);
            }
        }

        /// Cases outside the shared table: tagged values and odd paths.
        #[test]
        fn cases_outside_the_table_agree_and_fail_closed() {
            for (kind, path, text) in [
                (
                    VaultKind::Knowledge,
                    "X.md",
                    page_text(Some("true"), Some("!!str public")),
                ),
                (
                    VaultKind::Working,
                    "X.md",
                    page_text(None, Some("!!str public")),
                ),
                (
                    VaultKind::Working,
                    "journals/X.md",
                    page_text(Some("true"), Some("public")),
                ),
                (
                    VaultKind::Working,
                    "templates/X.md",
                    page_text(Some("true"), Some("public")),
                ),
                (
                    VaultKind::Working,
                    ".obsidian/X.md",
                    page_text(Some("true"), Some("public")),
                ),
                (
                    VaultKind::Knowledge,
                    "journals/X.md",
                    page_text(Some("true"), None),
                ),
            ] {
                assert_eq!(
                    verdicts(kind, path, &text),
                    (false, false, false),
                    "{kind:?} {path}:\n{text}"
                );
            }
            assert_eq!(
                verdicts(
                    VaultKind::Working,
                    "X.md",
                    &page_text(Some("true"), Some("public"))
                ),
                (true, true, true)
            );
        }
    }
}
