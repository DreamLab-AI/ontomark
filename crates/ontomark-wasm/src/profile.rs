//! Vocabulary profiles: which frontmatter keys carry ontology meaning.
//!
//! The normative typed model belongs to `ontomark-model`; compiler 0.1.3
//! provides an opt-in `model-projection` API. This module retains the engine's
//! released document-profile semantics for the engine's own projection.
//!
//! The explicit mapping EXP-10 asks for exists here for one consumer: each
//! engine [`Profile`] also implements [`ontomark_model::Profile`], reading a
//! vault by exactly the engine's grammar (case-insensitive kinds, `owl:`
//! prefix stripping, page IRIs minted from the path when the profile allows a
//! page without one). Assisted ingest ([`ontomark_ingest`]) builds its
//! [`ontomark_model::Model`] through that bridge, so the vocabulary a model is
//! offered is the set of entities the engine itself indexes
//! (`tests/profile_parity.rs` proves the identity sets equal over the fixture
//! vault). The engine's own axioms still come from [`crate::projection`];
//! replacing that needs native/WASM wire parity over the whole transcript.
//!
//! Two profiles exist. [`ProfileId::Generic`] is the default and works on any
//! vault: a page is an ontology entity only when its `type` says so, and only
//! the keys listed here become axioms. [`ProfileId::Estate`] follows the
//! estate corpus grammar (`resource` IRIs, `public` gate, `is-a` relations)
//! and is selected explicitly (EXP-05).

use std::sync::OnceLock;

use ontomark_model::{
    DocId, IdentityDecision, Iri, KindDecision, Lifecycle, LifecycleDef, PredicateDef,
    PredicateForm, PrefixMap, PropertyKind,
};
use ontomark_parse::{Document, Value};
use serde::{Deserialize, Serialize};

use crate::projection::PAGE_IRI_PREFIX;
use crate::text::pct_encode_path;

/// A profile identifier as it appears on the wire and in plugin settings.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum ProfileId {
    /// Any vault, no estate knowledge required. The default.
    #[default]
    Generic,
    /// The estate corpus grammar. Opt-in.
    Estate,
}

impl ProfileId {
    /// The profile's vocabulary for a vault of unknown kind
    /// ([`VaultKind::Unknown`]): the entry point that predates
    /// [`Self::profile_in`], and the safe one. See [`VaultKind`].
    #[must_use]
    pub fn profile(self) -> &'static Profile {
        self.profile_in(VaultKind::Unknown)
    }

    /// The profile's vocabulary for a vault the caller says is of `vault`
    /// kind. The kind decides which publication rule judges a page; it is
    /// never inferred from a page's path.
    #[must_use]
    pub fn profile_in(self, vault: VaultKind) -> &'static Profile {
        match (self, vault) {
            (Self::Generic, _) => &GENERIC,
            (Self::Estate, VaultKind::Unknown) => &ESTATE_UNKNOWN,
            (Self::Estate, VaultKind::Knowledge) => &ESTATE_KNOWLEDGE,
            (Self::Estate, VaultKind::Working) => &ESTATE_WORKING,
            (Self::Estate, VaultKind::Repository) => &ESTATE_REPOSITORY,
        }
    }
}

/// What the host opened, which decides how a page is judged public.
///
/// The estate has two vaults, `knowledge/` and `working/`, each with its own
/// `.obsidian`, and a host (the Obsidian plugin) may open either alone or the
/// repository root that holds both. A page's path inside a vault does not say
/// which vault it is in (`Note.md` is a path in both), so **the caller must
/// say** what it opened; the engine never guesses it from the path.
///
/// | Kind | Wire | A page is public when |
/// |---|---|---|
/// | [`Knowledge`](Self::Knowledge) | `"knowledge"` | `public: true`, and any `visibility` is `public`, at a publishable path in the vault |
/// | [`Working`](Self::Working) | `"working"` | `visibility: public` is stated, and any `public` is `true` |
/// | [`Repository`](Self::Repository) | `"repository"` | its first path segment is `knowledge` or `working` (as the repository says) and the page is public under that vault's rule at its path inside it; a page under neither is never public |
/// | [`Unknown`](Self::Unknown) | absent, or `"unknown"` | it is public under **both** the knowledge rule and the working rule (`public: true` **and** `visibility: public`) |
///
/// `Unknown` is what an older host gets by not sending a kind: it fails
/// closed, so a page that only says `public: true` is not public until the
/// host says which vault it opened. Under every kind a leading `/` or `./`,
/// empty segments and `.` segments are ignored, `..` and any other segment
/// that starts with `.` make the page never public, and case matters
/// (`Journals/` is not `journals/`).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[serde(rename_all = "lowercase")]
pub enum VaultKind {
    /// The host did not say. The safe reading applies.
    #[default]
    Unknown,
    /// The host opened the knowledge vault itself.
    Knowledge,
    /// The host opened the working vault itself.
    Working,
    /// The host opened the repository root, which holds `knowledge/` and
    /// `working/`; the first path segment says which vault a page is in.
    Repository,
}

/// The kind of ontology entity a page declares.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// An OWL class.
    Class,
    /// An OWL named individual.
    Individual,
    /// An OWL object property.
    Property,
}

/// The keys a profile reads. All slices are matched case-sensitively against
/// top-level frontmatter keys.
#[derive(Debug)]
pub struct Profile {
    /// Identifier.
    pub id: ProfileId,
    /// Key whose value declares the entity kind.
    pub type_key: &'static str,
    /// Key holding an authored absolute IRI.
    pub iri_key: &'static str,
    /// `true` when an entity page without an IRI key is refused.
    pub require_iri: bool,
    /// Key that must be a YAML boolean when present (`None`: no gate).
    pub gate_key: Option<&'static str>,
    /// Display label key.
    pub label_key: &'static str,
    /// Alias list key.
    pub alias_key: &'static str,
    /// Keys whose wikilinks are `SubClassOf` (classes) or types (individuals).
    pub subclass_keys: &'static [&'static str],
    /// Keys whose wikilinks are `EquivalentClasses`.
    pub equivalent_keys: &'static [&'static str],
    /// Keys whose wikilinks are `DisjointClasses`.
    pub disjoint_keys: &'static [&'static str],
    /// Keys whose wikilinks are `rdf:type` assertions on individuals.
    pub instance_keys: &'static [&'static str],
    /// Property domain keys.
    pub domain_keys: &'static [&'static str],
    /// Property range keys.
    pub range_keys: &'static [&'static str],
    /// Sub-property keys.
    pub subproperty_keys: &'static [&'static str],
    /// What the host opened; see [`VaultKind`]. Only the publication rule
    /// reads it.
    pub vault: VaultKind,
    /// Folder names whose pages are never public, at any depth of the page's
    /// path (the estate's `_misc` and `misc`).
    pub held_back_dirs: &'static [&'static str],
    /// The top-level folder of the estate's working vault, when the engine is
    /// opened at the repository root: a page under it is a version 3 working
    /// page, public only when it states `visibility: public`.
    pub working_dir: Option<&'static str>,
    /// The top-level folder of the estate's knowledge vault, when the engine
    /// is opened at the repository root: a page's path inside that vault is
    /// its path without this folder (`knowledge/journals/x.md` is a journal).
    pub knowledge_dir: Option<&'static str>,
}

impl Profile {
    /// Read a `type` value as an entity kind, if it names one.
    #[must_use]
    pub fn kind_of(&self, value: &str) -> Option<Kind> {
        let v = value.trim();
        let v = v.strip_prefix("owl:").unwrap_or(v).to_ascii_lowercase();
        match v.as_str() {
            "class" => Some(Kind::Class),
            "individual" | "namedindividual" | "instance" => Some(Kind::Individual),
            "property" | "objectproperty" | "relation" => Some(Kind::Property),
            _ => None,
        }
    }

    /// `true` when `key` is consumed by this profile (and so not emitted as a
    /// plain annotation).
    #[must_use]
    pub fn consumes(&self, key: &str) -> bool {
        key == self.type_key
            || key == self.iri_key
            || key == self.label_key
            || key == self.alias_key
            || self.gate_key == Some(key)
            || [
                self.subclass_keys,
                self.equivalent_keys,
                self.disjoint_keys,
                self.instance_keys,
                self.domain_keys,
                self.range_keys,
                self.subproperty_keys,
            ]
            .iter()
            .any(|keys| keys.contains(&key))
    }
}

static GENERIC: Profile = Profile {
    id: ProfileId::Generic,
    type_key: "type",
    iri_key: "iri",
    require_iri: false,
    gate_key: None,
    label_key: "title",
    alias_key: "aliases",
    subclass_keys: &["subclass-of", "is-a"],
    equivalent_keys: &["equivalent-to"],
    disjoint_keys: &["disjoint-with"],
    instance_keys: &["instance-of"],
    domain_keys: &["domain"],
    range_keys: &["range"],
    subproperty_keys: &["subproperty-of"],
    vault: VaultKind::Unknown,
    held_back_dirs: &[],
    working_dir: None,
    knowledge_dir: None,
};

const ESTATE_BASE: Profile = Profile {
    id: ProfileId::Estate,
    type_key: "type",
    iri_key: "resource",
    require_iri: true,
    gate_key: Some("public"),
    label_key: "title",
    alias_key: "aliases",
    subclass_keys: &["is-a"],
    equivalent_keys: &["same-as"],
    disjoint_keys: &["disjoint-with"],
    instance_keys: &["instance-of"],
    domain_keys: &["domain"],
    range_keys: &["range"],
    subproperty_keys: &["subproperty-of"],
    vault: VaultKind::Unknown,
    held_back_dirs: ontomark_parse::visibility::HELD_BACK_DIRS,
    working_dir: Some("working"),
    knowledge_dir: Some("knowledge"),
};

static ESTATE_UNKNOWN: Profile = ESTATE_BASE;
static ESTATE_KNOWLEDGE: Profile = Profile {
    vault: VaultKind::Knowledge,
    ..ESTATE_BASE
};
static ESTATE_WORKING: Profile = Profile {
    vault: VaultKind::Working,
    ..ESTATE_BASE
};
static ESTATE_REPOSITORY: Profile = Profile {
    vault: VaultKind::Repository,
    ..ESTATE_BASE
};

const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const OWL: &str = "http://www.w3.org/2002/07/owl#";

static PREFIXES: OnceLock<PrefixMap> = OnceLock::new();

fn def(key: &str, iri: String, form: PredicateForm) -> PredicateDef {
    PredicateDef {
        key: key.to_owned(),
        iri: Iri::parse(iri).expect("constant predicate IRI"),
        form,
        datatype: None,
        domain: None,
        range: None,
        transitive: false,
    }
}

/// A page path with a leading `/`, `\\`, `./` and any empty or `.` segment
/// removed, joined by `/`. `..` is kept, so `publishable_path` refuses it.
fn normalise(path: &str) -> String {
    path.split(['/', '\\'])
        .filter(|part| !part.is_empty() && *part != ".")
        .collect::<Vec<_>>()
        .join("/")
}

impl Profile {
    /// The relation keys this profile reads, each with the predicate it
    /// asserts, in a fixed order. `domain` and `range` are declared as
    /// annotations: the typed model has no property-axiom form for them, and
    /// the engine's projection reads them itself.
    fn relation_keys(&self) -> impl Iterator<Item = (&'static str, String, PredicateForm)> + '_ {
        let groups: [(&'static [&'static str], String, PredicateForm); 7] = [
            (
                self.subclass_keys,
                format!("{RDFS}subClassOf"),
                PredicateForm::SubClassOf,
            ),
            (
                self.equivalent_keys,
                format!("{OWL}equivalentClass"),
                PredicateForm::EquivalentClass,
            ),
            (
                self.disjoint_keys,
                format!("{OWL}disjointWith"),
                PredicateForm::DisjointWith,
            ),
            (
                self.instance_keys,
                RDF_TYPE.to_owned(),
                PredicateForm::ClassAssertion,
            ),
            (
                self.subproperty_keys,
                format!("{RDFS}subPropertyOf"),
                PredicateForm::SubPropertyOf,
            ),
            (
                self.domain_keys,
                format!("{RDFS}domain"),
                PredicateForm::Annotation,
            ),
            (
                self.range_keys,
                format!("{RDFS}range"),
                PredicateForm::Annotation,
            ),
        ];
        groups
            .into_iter()
            .flat_map(|(keys, iri, form)| keys.iter().map(move |k| (*k, iri.clone(), form)))
    }

    /// The engine's minted page IRI for a note without an authored one.
    fn minted(id: &DocId) -> IdentityDecision {
        let text = format!("{PAGE_IRI_PREFIX}{}", pct_encode_path(id.as_str()));
        match Iri::parse(text) {
            Ok(iri) => IdentityDecision::Iri(iri),
            Err(e) => IdentityDecision::Invalid(e.to_string()),
        }
    }
}

/// The engine grammar as a typed-model profile (EXP-10 mapping). See the
/// module documentation.
impl ontomark_model::Profile for Profile {
    fn id(&self) -> &str {
        match self.id {
            ProfileId::Generic => "engine-generic/1",
            ProfileId::Estate => "engine-estate/1",
        }
    }

    fn prefixes(&self) -> &PrefixMap {
        PREFIXES.get_or_init(PrefixMap::standard)
    }

    /// A page is an entity only when its type names a kind; any other type
    /// value is an ordinary note, as the engine treats it (never refused).
    fn kind(&self, doc: &Document) -> KindDecision {
        let Some(value) = doc.value(self.type_key) else {
            return KindDecision::NotOntology;
        };
        match value.scalar_text().and_then(|t| self.kind_of(&t)) {
            Some(Kind::Class) => KindDecision::Entity(ontomark_model::Kind::Class),
            Some(Kind::Individual) => KindDecision::Entity(ontomark_model::Kind::Individual),
            Some(Kind::Property) => {
                KindDecision::Entity(ontomark_model::Kind::Property(PropertyKind::Object))
            }
            None => KindDecision::NotOntology,
        }
    }

    fn identity(&self, doc: &Document) -> IdentityDecision {
        match doc.value(self.iri_key) {
            None | Some(Value::Null) => IdentityDecision::Missing,
            Some(Value::String(s)) => match Iri::parse(s.trim()) {
                Ok(iri) => IdentityDecision::Iri(iri),
                Err(e) => IdentityDecision::Invalid(e.to_string()),
            },
            Some(v) => IdentityDecision::Invalid(format!("identity is a {}", v.type_name())),
        }
    }

    /// Authored IRIs verbatim; otherwise the engine's `urn:ontomark:page:`
    /// IRI, unless the profile requires an authored one (estate).
    fn identity_for(&self, id: &DocId, doc: &Document) -> IdentityDecision {
        match self.identity(doc) {
            IdentityDecision::Missing if !self.require_iri => Self::minted(id),
            other => other,
        }
    }

    fn label(&self, id: &DocId, doc: &Document) -> String {
        doc.value(self.label_key)
            .and_then(Value::scalar_text)
            .filter(|t| !t.trim().is_empty())
            .unwrap_or_else(|| id.name().to_owned())
    }

    fn aliases(&self, doc: &Document) -> Vec<String> {
        doc.value(self.alias_key)
            .map(Value::texts)
            .unwrap_or_default()
    }

    /// A page's publication judged without its path (the model's
    /// [`ontomark_model::Profile::is_public`]): the estate's rule under the
    /// compiler's two YAML readings (`ontomark_parse::agreement`), for the
    /// profile's [`VaultKind`]. A working vault uses the working rule, a
    /// knowledge vault the knowledge rule; with no path to tell the vaults of
    /// a repository root apart, and with an unknown kind, a page must satisfy
    /// both. A profile with no gate key publishes everything.
    fn is_public(&self, doc: &Document) -> bool {
        let Some(key) = self.gate_key else {
            return true;
        };
        let rule = |needs_visibility| {
            ontomark_parse::agreement::is_public(
                doc,
                key,
                Some("visibility"),
                false,
                needs_visibility,
            )
        };
        match self.vault {
            VaultKind::Knowledge => rule(false),
            VaultKind::Working => rule(true),
            VaultKind::Repository | VaultKind::Unknown => rule(false) && rule(true),
        }
    }

    /// `ontomark_parse::visibility::is_published`, the compiler's rule, at
    /// the page's path and under the compiler's two YAML readings, for the
    /// vault kind the caller supplied (see [`VaultKind`]):
    ///
    /// * `Knowledge` and `Working`: the path is the page's path in that vault.
    /// * `Repository`: the first segment (`working_dir` or `knowledge_dir`)
    ///   names the vault and the rest is the path inside it; any other page
    ///   is not public.
    /// * `Unknown`: the page is public only under both rules, at its path
    ///   as given and at its path without a leading `working_dir` or
    ///   `knowledge_dir` segment. The kind is never inferred.
    ///
    /// The path is normalised first (a leading `/` or `./` changes nothing);
    /// `..` and any dot-folder are never publishable.
    fn is_public_at(&self, id: &DocId, doc: &Document) -> bool {
        let Some(key) = self.gate_key else {
            return true;
        };
        let path = normalise(id.as_str());
        let published = |inner: &str, needs_visibility| {
            ontomark_parse::agreement::is_published(
                inner,
                self.held_back_dirs,
                doc,
                key,
                Some("visibility"),
                false,
                needs_visibility,
            )
        };
        let (first, rest) = path.split_once('/').unwrap_or((path.as_str(), ""));
        let in_vault = |dir: Option<&str>| dir == Some(first) && !rest.is_empty();
        match self.vault {
            VaultKind::Knowledge => published(&path, false),
            VaultKind::Working => published(&path, true),
            VaultKind::Repository if in_vault(self.working_dir) => published(rest, true),
            VaultKind::Repository if in_vault(self.knowledge_dir) => published(rest, false),
            VaultKind::Repository => false,
            VaultKind::Unknown => {
                let both = |p: &str| published(p, false) && published(p, true);
                both(&path)
                    && (!(in_vault(self.working_dir) || in_vault(self.knowledge_dir)) || both(rest))
            }
        }
    }

    fn lifecycle(&self, _doc: &Document) -> Lifecycle {
        Lifecycle::Absent
    }

    fn lifecycle_def(&self, _status: &str) -> Option<&LifecycleDef> {
        None
    }

    fn predicate(&self, key: &str) -> Option<PredicateDef> {
        self.relation_keys()
            .find(|(k, _, _)| *k == key)
            .map(|(k, iri, form)| def(k, iri, form))
    }

    fn predicates(&self) -> Vec<PredicateDef> {
        self.relation_keys()
            .map(|(k, iri, form)| def(k, iri, form))
            .collect()
    }

    fn is_reserved(&self, key: &str) -> bool {
        key == self.type_key
            || key == self.iri_key
            || key == self.label_key
            || key == self.alias_key
            || self.gate_key == Some(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_parse_case_and_prefix_insensitively() {
        let p = ProfileId::Generic.profile();
        assert_eq!(p.kind_of("Class"), Some(Kind::Class));
        assert_eq!(p.kind_of("owl:NamedIndividual"), Some(Kind::Individual));
        assert_eq!(p.kind_of("ObjectProperty"), Some(Kind::Property));
        assert_eq!(p.kind_of("note"), None);
    }

    #[test]
    fn the_estate_gate_fails_closed_on_visibility() {
        use ontomark_model::Profile as _;
        let p = ProfileId::Estate.profile_in(VaultKind::Knowledge);
        for (fields, want) in [
            ("public: true\n", true),
            ("public: true\nvisibility: public\n", true),
            ("public: true\nvisibility: private\n", false),
            ("public: true\nvisibility: shared\n", false),
            ("public: true\nvisibility: 3\n", false),
            ("public: \"true\"\n", false),
            ("visibility: public\n", false),
        ] {
            let doc = Document::parse(format!("---\ntype: Class\n{fields}---\n"));
            assert_eq!(p.is_public(&doc), want, "{fields:?}");
        }
    }

    /// The estate engine is held to `conformance/visibility/cases.json`, the
    /// table the compiler and the ingest profile are held to.
    /// Opened at the repository root, a knowledge page sits at `<path>` (a
    /// flat vault) or `knowledge/<path>`, a working page at `working/<path>`.
    #[test]
    fn the_estate_engine_reads_publication_as_the_compiler_does() {
        use ontomark_model::Profile as _;
        let table: serde_json::Value = serde_json::from_str(
            &std::fs::read_to_string(
                std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
                    .join("../../conformance/visibility/cases.json"),
            )
            .expect("the shared visibility table"),
        )
        .expect("JSON");
        let at = |vault: VaultKind, id: &str, doc: &Document| {
            ProfileId::Estate
                .profile_in(vault)
                .is_public_at(&DocId::new(id), doc)
        };
        for case in table["cases"].as_array().expect("cases") {
            let path = case["path"].as_str().expect("path");
            let fields = case["fields"].as_str().expect("fields");
            let want = case["public"].as_bool().expect("public");
            let doc = Document::parse(format!(
                "---\ntype: Class\nresource: urn:ngm:class:x\n{fields}---\nBody.\n"
            ));
            let why = &case["why"];
            if case["vault"].as_str() == Some("working") {
                assert_eq!(
                    at(VaultKind::Working, path, &doc),
                    want,
                    "{path} {fields:?}: {why}"
                );
                let rooted = format!("working/{path}");
                assert_eq!(
                    at(VaultKind::Repository, &rooted, &doc),
                    want,
                    "{rooted} {fields:?}: {why}"
                );
            } else {
                assert_eq!(
                    at(VaultKind::Knowledge, path, &doc),
                    want,
                    "{path} {fields:?}: {why}"
                );
                let rooted = format!("knowledge/{path}");
                assert_eq!(
                    at(VaultKind::Repository, &rooted, &doc),
                    want,
                    "{rooted} {fields:?}: {why}"
                );
            }
            // An unknown kind is never wider than either vault's verdict.
            if want {
                continue;
            }
            for id in [
                path.to_owned(),
                format!("working/{path}"),
                format!("knowledge/{path}"),
            ] {
                assert!(!at(VaultKind::Unknown, &id, &doc), "{id} {fields:?}: {why}");
            }
        }
    }

    #[test]
    fn default_profile_is_generic() {
        assert_eq!(ProfileId::default(), ProfileId::Generic);
        assert!(!ProfileId::Generic.profile().require_iri);
        assert!(ProfileId::Estate.profile().require_iri);
    }
}
