//! `ontology.ttl` — the asserted OWL 2 EL graph, ported from
//! `pipeline/jsonld_to_turtle.py`.
//!
//! The port keeps the *triples* identical, not the bytes: `rdflib`'s Turtle
//! serialiser is not reproducible outside `rdflib`, so the golden test compares
//! parsed triple sets. What is contractual, and what the vocabulary carries, is
//! the set of property IRIs — `vc:hasPart`, `vc:requires`, `vc:dependsOn` and
//! the rest under `https://narrativegoldmine.com/ns/v1#`.
//!
//! Three modelling decisions from the Python are preserved deliberately:
//!
//! * **No inverse or symmetric object properties.** Both are outside OWL 2 EL;
//!   `isPartOf`/`enabledBy` are declared as plain properties and
//!   `contrastsWith`/`bridgesTo`/`relatedTo` as plain associative links.
//! * **Domain-root disjointness stays off.** The corpus is a deliberate
//!   cross-domain lattice (1,396 multi-parent classes); disjoint roots made
//!   98.8% of classes unsatisfiable when they were last enabled. Disjointness
//!   is admitted only between **siblings** a page declares with
//!   `disjoint-with` (ADR-2125): it is emitted as `owl:disjointWith`, never
//!   onto a domain root or taxonomy category, `vault validate` refuses a
//!   non-sibling pair (`DISJOINT_NOT_SIBLINGS`), and `vault build` refuses any
//!   unsatisfiable class.
//! * **The single-ref tail becomes `skos:Concept` stubs**, not dangling
//!   `owl:Class` references, so the hierarchy stays well-founded for EL
//!   reasoning while the associative links into the long tail survive.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::input::vocabulary::Vocabulary;

use crate::ir::model::{Corpus, EntityType};
use crate::profile::Profile;

/// The `prov:` namespace, for `prov:wasAttributedTo` on every attributed class.
const PROV: &str = "http://www.w3.org/ns/prov#";
const OWL: &str = "http://www.w3.org/2002/07/owl#";
const RDF: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#";
const RDFS: &str = "http://www.w3.org/2000/01/rdf-schema#";
const XSD: &str = "http://www.w3.org/2001/XMLSchema#";
const SKOS: &str = "http://www.w3.org/2004/02/skos/core#";
const DCTERMS: &str = "http://purl.org/dc/terms/";

/// An RDF object term.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Term {
    /// An absolute IRI.
    Iri(String),
    /// A plain or language-tagged literal.
    Literal {
        /// The lexical form.
        value: String,
        /// A BCP-47 language tag, e.g. `en`.
        lang: Option<String>,
        /// A datatype IRI.
        datatype: Option<String>,
    },
    /// A blank node, identified by a deterministic label.
    Blank(String),
}

impl Term {
    /// A language-tagged literal.
    #[must_use]
    pub fn lang(value: impl Into<String>, lang: &str) -> Self {
        Self::Literal {
            value: value.into(),
            lang: Some(lang.to_owned()),
            datatype: None,
        }
    }

    /// A plain literal.
    #[must_use]
    pub fn plain(value: impl Into<String>) -> Self {
        Self::Literal {
            value: value.into(),
            lang: None,
            datatype: None,
        }
    }

    /// A typed literal.
    #[must_use]
    pub fn typed(value: impl Into<String>, datatype: &str) -> Self {
        Self::Literal {
            value: value.into(),
            lang: None,
            datatype: Some(datatype.to_owned()),
        }
    }
}

/// An RDF subject: an IRI or a blank node.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Subject {
    /// An absolute IRI.
    Iri(String),
    /// A blank node.
    Blank(String),
}

/// A set of triples with deterministic iteration order.
#[derive(Debug, Clone, Default)]
pub struct Graph {
    triples: BTreeMap<Subject, BTreeMap<String, BTreeSet<Term>>>,
    count: usize,
    next_bnode: usize,
}

impl Graph {
    /// An empty graph.
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// Number of distinct triples.
    #[must_use]
    pub fn len(&self) -> usize {
        self.count
    }

    /// `true` when the graph holds no triples.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Add a triple, ignoring duplicates.
    pub fn add(&mut self, subject: Subject, predicate: impl Into<String>, object: Term) {
        if self
            .triples
            .entry(subject)
            .or_default()
            .entry(predicate.into())
            .or_default()
            .insert(object)
        {
            self.count += 1;
        }
    }

    /// `true` when the graph holds `subject predicate object`.
    #[must_use]
    pub fn contains(&self, subject: &Subject, predicate: &str, object: &Term) -> bool {
        self.triples
            .get(subject)
            .and_then(|preds| preds.get(predicate))
            .is_some_and(|objs| objs.contains(object))
    }

    /// Add a triple with an IRI subject.
    pub fn add_iri(&mut self, subject: &str, predicate: &str, object: Term) {
        self.add(Subject::Iri(subject.to_owned()), predicate, object);
    }

    /// Mint a fresh blank node label. Labels are sequential so the serialised
    /// output is stable for a given input.
    pub fn fresh_blank(&mut self) -> String {
        self.next_bnode += 1;
        format!("r{}", self.next_bnode)
    }

    /// Every triple as `(subject, predicate, object)`, in canonical order.
    pub fn iter(&self) -> impl Iterator<Item = (&Subject, &str, &Term)> {
        self.triples.iter().flat_map(|(s, preds)| {
            preds
                .iter()
                .flat_map(move |(p, objs)| objs.iter().map(move |o| (s, p.as_str(), o)))
        })
    }
}

/// Build the asserted graph.
///
/// When `public_only`, private pages contribute nothing — though by the time
/// `vault build` calls this the corpus has already been through
/// [`crate::ir::projection::project`], so the flag is a belt-and-braces second
/// filter rather than the boundary itself.
#[must_use]
#[allow(clippy::too_many_lines)] // One faithful port of one Python function.
pub fn build_graph(
    profile: &Profile,
    corpus: &Corpus,
    vocab: &Vocabulary,
    public_only: bool,
) -> Graph {
    build_graph_attributed(
        profile,
        corpus,
        vocab,
        public_only,
        &super::attribution::Roster::default(),
    )
}

/// [`build_graph`] with an attribution roster: each class whose OKF `generated.by`
/// resolves in the roster carries `prov:wasAttributedTo <did:nostr:...>`.
pub fn build_graph_attributed(
    profile: &Profile,
    corpus: &Corpus,
    vocab: &Vocabulary,
    public_only: bool,
    roster: &super::attribution::Roster,
) -> Graph {
    let vc = profile.iris.vocabulary_namespace.as_str();
    let ngm = profile.iris.class_base();
    let ngmi = profile.iris.individual_base();
    let mut g = Graph::new();

    // Imported external vocabulary, declared so the ontology is self-contained
    // and EL-profile conformant (ROBOT and Whelk require every used term).
    g.add_iri(
        &format!("{SKOS}Concept"),
        &format!("{RDF}type"),
        Term::Iri(format!("{OWL}Class")),
    );
    g.add_iri(
        &format!("{SKOS}Concept"),
        &format!("{RDFS}label"),
        Term::lang("Concept", "en"),
    );
    for annotation in [
        format!("{SKOS}broader"),
        format!("{DCTERMS}creator"),
        format!("{PROV}wasAttributedTo"),
    ] {
        g.add_iri(
            &annotation,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}AnnotationProperty")),
        );
    }

    declare_object_properties(&mut g, profile, vocab);
    declare_annotation_properties(&mut g, profile);
    if vocab.is_v3() {
        declare_v3_annotation_properties(&mut g, profile);
    }
    declare_maturity(&mut g, profile);

    let records: Vec<_> = corpus
        .records
        .iter()
        .filter(|r| (!public_only || r.public) && r.has_ontology && !r.iri.is_empty())
        .collect();

    let declared: BTreeSet<String> = records
        .iter()
        .map(|r| iri_to_uri(profile, &r.iri))
        .collect();

    for record in &records {
        let uri = iri_to_uri(profile, &record.iri);
        let entity_slug = slug_from_uri(&uri);

        if record.entity_type == EntityType::Individual {
            g.add_iri(
                &uri,
                &format!("{RDF}type"),
                Term::Iri(format!("{OWL}NamedIndividual")),
            );
            for cls in record.instance_of.iter().chain(record.sub_class_of.iter()) {
                g.add_iri(
                    &uri,
                    &format!("{RDF}type"),
                    Term::Iri(iri_to_uri(profile, &cls.iri)),
                );
            }
        } else {
            g.add_iri(
                &uri,
                &format!("{RDF}type"),
                Term::Iri(format!("{OWL}Class")),
            );
            if profile.taxonomy.is_taxonomy_node(entity_slug.as_str()) {
                g.add_iri(
                    &uri,
                    &format!("{RDF}type"),
                    Term::Iri(format!("{SKOS}Concept")),
                );
            }
            for parent in &record.sub_class_of {
                let parent_uri = iri_to_uri(profile, &parent.iri);
                if profile
                    .taxonomy
                    .is_taxonomy_node(slug_from_uri(&parent_uri).as_str())
                {
                    g.add_iri(
                        &uri,
                        &format!("{SKOS}broader"),
                        Term::Iri(parent_uri.clone()),
                    );
                }
                g.add_iri(&uri, &format!("{RDFS}subClassOf"), Term::Iri(parent_uri));
            }
        }

        g.add_iri(
            &uri,
            &format!("{RDFS}label"),
            Term::lang(&record.label, "en"),
        );
        if !record.definition.is_empty() {
            g.add_iri(
                &uri,
                &format!("{RDFS}comment"),
                Term::lang(&record.definition, "en"),
            );
        }
        g.add_iri(
            &uri,
            &format!("{vc}sourceDomain"),
            Term::plain(&record.domain),
        );
        if let Some(gen) = record.generated_by.as_ref().and_then(|a| roster.resolve(a)) {
            g.add_iri(
                &uri,
                &format!("{PROV}wasAttributedTo"),
                Term::Iri(gen.did.clone()),
            );
        }
        if let Some(facts) = record.v3.as_deref() {
            emit_v3(&mut g, profile, roster, &uri, facts);
        }
        g.add_iri(
            &uri,
            &format!("{vc}qualityScore"),
            Term::typed(format_float(record.quality), &format!("{XSD}float")),
        );
        let mat = record.maturity.trim().to_lowercase();
        let mat = if profile
            .lifecycle
            .maturity_levels
            .iter()
            .any(|l| l.slug == mat)
        {
            mat
        } else {
            profile.lifecycle.default_maturity.clone()
        };
        if !profile.lifecycle.maturity_levels.is_empty() {
            g.add_iri(
                &uri,
                &format!("{vc}hasMaturity"),
                Term::Iri(format!("{ngmi}maturity-{mat}")),
            );
        }
        g.add_iri(&uri, &format!("{vc}slug"), Term::plain(&record.slug));

        for (fm_key, json_key) in crate::ir::model::RELATION_KEYS {
            let property = relation_property(profile, vocab, fm_key, json_key);
            for r in record.relation(json_key) {
                g.add_iri(&uri, &property, Term::Iri(iri_to_uri(profile, &r.iri)));
            }
        }
    }

    // Existential restrictions for the relations the vocabulary flags
    // `restriction: true` (an absent flag is false), where both endpoints are
    // declared. Whelk uses these for subsumption. Vocabulary order fixes the
    // blank-node order.
    let restricted: Vec<(String, String)> = vocab
        .restriction_relations()
        .into_iter()
        .map(|fm_key| {
            let json_key = vocab.json_key(fm_key);
            let property = relation_property(profile, vocab, fm_key, &json_key);
            (json_key, property)
        })
        .collect();
    for record in &records {
        if record.entity_type == EntityType::Individual {
            continue;
        }
        let uri = iri_to_uri(profile, &record.iri);
        for (json_key, property) in &restricted {
            for r in record.relation(json_key) {
                let target = iri_to_uri(profile, &r.iri);
                if !declared.contains(&target) {
                    continue;
                }
                let b = g.fresh_blank();
                let node = Subject::Blank(b.clone());
                g.add(
                    node.clone(),
                    format!("{RDF}type"),
                    Term::Iri(format!("{OWL}Restriction")),
                );
                g.add(
                    node.clone(),
                    format!("{OWL}onProperty"),
                    Term::Iri(property.clone()),
                );
                g.add(node, format!("{OWL}someValuesFrom"), Term::Iri(target));
                g.add_iri(&uri, &format!("{RDFS}subClassOf"), Term::Blank(b));
            }
        }
    }

    // Sibling disjointness (ADR-2125): `disjoint-with` targets, emitted as
    // `owl:disjointWith` only when the vocabulary registers the key, both
    // endpoints are declared classes, and neither is a domain root or taxonomy
    // category. `vault validate` refuses the non-sibling cases with
    // `DISJOINT_NOT_SIBLINGS`; this filter guarantees the roots can never
    // receive the axiom even from an unvalidated corpus.
    if vocab.is_emitted_relation(crate::input::consistency::DISJOINT_WITH_KEY) {
        for record in &records {
            if record.entity_type == EntityType::Individual
                || crate::input::consistency::is_taxonomic(&profile.taxonomy, &record.iri)
            {
                continue;
            }
            let uri = iri_to_uri(profile, &record.iri);
            for r in record.relation(crate::ir::model::DISJOINT_WITH_JSON_KEY) {
                let target = iri_to_uri(profile, &r.iri);
                if target == uri
                    || !declared.contains(&target)
                    || crate::input::consistency::is_taxonomic(&profile.taxonomy, &target)
                {
                    continue;
                }
                g.add_iri(
                    &uri,
                    crate::input::consistency::OWL_DISJOINT_WITH,
                    Term::Iri(target),
                );
            }
        }
    }

    // Curated EL definitions (ADR-2124): `defines-as` becomes
    // `C owl:equivalentClass (N₁ ⊓ … ⊓ ∃p.F …)`, only when the vocabulary
    // registers and emits the key. A definition is all or nothing: one term
    // over an undeclared class or an unusable relation drops it whole, since a
    // weakened definition classifies more than its author meant. `vault
    // validate` refuses those cases as `NON_EL_DEFINITION`. Emitted after
    // every other blank node, so a corpus without definitions keeps its
    // blank-node labels — and its version IRI — unchanged.
    if vocab.is_emitted_relation(crate::input::definition::DEFINES_AS_KEY) {
        for record in &records {
            if record.entity_type == EntityType::Individual || record.defines_as.is_empty() {
                continue;
            }
            let Some(members) = definition_members(profile, &record.defines_as, vocab, &declared)
            else {
                continue;
            };
            let expression = class_expression(&mut g, members);
            g.add_iri(
                &iri_to_uri(profile, &record.iri),
                crate::input::definition::OWL_EQUIVALENT_CLASS,
                expression,
            );
        }
    }

    // Version 3 annotation axioms (typed sources), minted after every other
    // blank node so a corpus without them keeps its blank-node labels.
    if vocab.is_v3() {
        let mut delegations: BTreeSet<(String, String)> = BTreeSet::new();
        for record in &records {
            if let Some(facts) = record.v3.as_deref() {
                if let (Some(principal), Some(instrument)) =
                    (&facts.principal, instrument_did(facts, roster))
                {
                    delegations.insert((instrument, principal.clone()));
                }
                let uri = iri_to_uri(profile, &record.iri);
                emit_v3_sources(&mut g, profile, &uri, facts);
                emit_v3_open_statements(&mut g, profile, vocab, &uri, facts);
            }
        }
        // `prov:wasAttributedTo` names the principal and the instrument alike,
        // so on its own a consumer cannot tell which is which (reading 2). The
        // instrument acted on behalf of the principal: said once per pair the
        // pages name, not for the whole roster. Nothing is typed, so the
        // corpus stays pure TBox.
        for (instrument, principal) in delegations {
            g.add_iri(
                &instrument,
                &format!("{PROV}actedOnBehalfOf"),
                Term::Iri(principal),
            );
        }
    }

    // Single-ref tail policy: an ngm: IRI that is only ever an object property
    // target becomes a declared skos:Concept stub rather than a dangling class.
    let object_props: BTreeSet<String> = [
        "hasPart",
        "isPartOf",
        "requires",
        "enables",
        "enabledBy",
        "dependsOn",
        "implements",
        "contrastsWith",
        "bridgesTo",
        "uses",
        "relatedTo",
        "supports",
        "standardizedBy",
    ]
    .iter()
    .map(|p| format!("{vc}{p}"))
    .collect();
    let mut tail: BTreeSet<String> = BTreeSet::new();
    for (_, predicate, object) in g.iter() {
        if let Term::Iri(target) = object {
            if object_props.contains(predicate)
                && target.starts_with(ngm)
                && !declared.contains(target)
            {
                tail.insert(target.clone());
            }
        }
    }
    for target in tail {
        let label = label_from_slug(profile, &slug_from_uri(&target));
        g.add_iri(
            &target,
            &format!("{RDF}type"),
            Term::Iri(format!("{SKOS}Concept")),
        );
        g.add_iri(&target, &format!("{RDFS}label"), Term::lang(label, "en"));
    }

    // Every IRI a `rdfs:subClassOf` edge names as a parent must be a declared
    // class for the file to be OWL 2 DL: an `is-a` parent that has no page of
    // its own (a taxonomy category, or a concept the corpus names but has not
    // yet written) would otherwise be a dangling class reference. Declare it
    // `owl:Class` with a label derived from its slug. The class gains no
    // axiom, so classification is unchanged; a `skos:Concept` stub that is
    // also a parent keeps its SKOS type and is punned as a class.
    let mut parents: BTreeSet<String> = BTreeSet::new();
    for (_, predicate, object) in g.iter() {
        if predicate == format!("{RDFS}subClassOf") {
            if let Term::Iri(parent) = object {
                if parent.starts_with(ngm) && !declared.contains(parent) {
                    parents.insert(parent.clone());
                }
            }
        }
    }
    let labelled: BTreeSet<String> = g
        .iter()
        .filter(|(_, p, _)| *p == format!("{RDFS}label"))
        .filter_map(|(s, _, _)| match s {
            Subject::Iri(iri) => Some(iri.clone()),
            Subject::Blank(_) => None,
        })
        .collect();
    for parent in parents {
        g.add_iri(
            &parent,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}Class")),
        );
        if !labelled.contains(&parent) {
            let label = label_from_slug(profile, &slug_from_uri(&parent));
            g.add_iri(&parent, &format!("{RDFS}label"), Term::lang(label, "en"));
        }
    }

    // The header goes on last: its `owl:versionIRI` addresses everything
    // above it, and none of it addresses itself (ADR-2128).
    let ontology_iri = profile.iris.ontology_iri.as_str();
    let version_iri = format!("{ontology_iri}/{}", ontology_digest(profile, &g));
    g.add_iri(
        ontology_iri,
        &format!("{RDF}type"),
        Term::Iri(format!("{OWL}Ontology")),
    );
    g.add_iri(
        ontology_iri,
        &format!("{RDFS}label"),
        Term::lang(profile.iris.ontology_label.as_str(), "en"),
    );
    g.add_iri(
        ontology_iri,
        &format!("{OWL}versionInfo"),
        Term::plain(profile.iris.version_info.as_str()),
    );
    g.add_iri(
        ontology_iri,
        &format!("{OWL}versionIRI"),
        Term::Iri(version_iri),
    );
    if let Some(creator) = profile.dataset.authors.first() {
        g.add_iri(
            ontology_iri,
            &format!("{DCTERMS}creator"),
            Term::plain(creator.as_str()),
        );
    }

    g
}

/// One conjunct of a definition, ready to emit.
enum Member {
    Named(String),
    Some { property: String, filler: String },
}

/// The conjuncts of `definition` as emittable members, or `None` when any
/// term names an undeclared class or a relation that is not an emitted object
/// property ([`Vocabulary::existential_property`]).
fn definition_members(
    profile: &Profile,
    definition: &[crate::ir::model::Conjunct],
    vocab: &Vocabulary,
    declared: &BTreeSet<String>,
) -> Option<Vec<Member>> {
    use crate::ir::model::Conjunct;
    definition
        .iter()
        .map(|conjunct| {
            let target = iri_to_uri(profile, &conjunct.target().iri);
            if !declared.contains(&target) {
                return None;
            }
            Some(match conjunct {
                Conjunct::Named(_) => Member::Named(target),
                Conjunct::Some { relation, .. } => Member::Some {
                    property: vocab.existential_property(relation)?,
                    filler: target,
                },
            })
        })
        .collect()
}

/// Write `members` as one class expression and return its term: the lone
/// member itself, or an `owl:intersectionOf` RDF list (OWL 2 requires at least
/// two operands for an intersection).
fn class_expression(g: &mut Graph, members: Vec<Member>) -> Term {
    let mut terms: Vec<Term> = members
        .into_iter()
        .map(|member| match member {
            Member::Named(iri) => Term::Iri(iri),
            Member::Some { property, filler } => {
                let b = g.fresh_blank();
                let node = Subject::Blank(b.clone());
                g.add(
                    node.clone(),
                    format!("{RDF}type"),
                    Term::Iri(format!("{OWL}Restriction")),
                );
                g.add(
                    node.clone(),
                    format!("{OWL}onProperty"),
                    Term::Iri(property),
                );
                g.add(node, format!("{OWL}someValuesFrom"), Term::Iri(filler));
                Term::Blank(b)
            }
        })
        .collect();
    if terms.len() == 1 {
        return terms.remove(0);
    }
    let mut rest = Term::Iri(format!("{RDF}nil"));
    for term in terms.into_iter().rev() {
        let cell = g.fresh_blank();
        g.add(Subject::Blank(cell.clone()), format!("{RDF}first"), term);
        g.add(Subject::Blank(cell.clone()), format!("{RDF}rest"), rest);
        rest = Term::Blank(cell);
    }
    let b = g.fresh_blank();
    let node = Subject::Blank(b.clone());
    g.add(
        node.clone(),
        format!("{RDF}type"),
        Term::Iri(format!("{OWL}Class")),
    );
    g.add(node, format!("{OWL}intersectionOf"), rest);
    Term::Blank(b)
}

/// The ADR-2023 content address (`sha256-12-<hex>`) of `g`'s emitted triples,
/// excluding every triple whose subject is the ontology header
/// (`iris.ontology_iri`) — so the header can carry it as `owl:versionIRI`.
///
/// The input is a canonical serialisation: one N-Triples-shaped line per
/// triple in the graph's own sorted order, so the digest depends on the
/// triple set (and the deterministic blank-node labels), never on Turtle
/// pretty-printing. A page change, a vocabulary change and an emitter change
/// all move it; an identical rebuild does not.
#[must_use]
pub fn ontology_digest(profile: &Profile, g: &Graph) -> String {
    let header = Subject::Iri(profile.iris.ontology_iri.clone());
    let mut canonical = String::new();
    for (subject, predicate, object) in g.iter() {
        if *subject == header {
            continue;
        }
        let s = match subject {
            Subject::Iri(iri) => format!("<{iri}>"),
            Subject::Blank(id) => format!("_:{id}"),
        };
        let o = match object {
            Term::Iri(iri) => format!("<{iri}>"),
            Term::Blank(id) => format!("_:{id}"),
            Term::Literal {
                value,
                lang,
                datatype,
            } => {
                let escaped = escape_literal(value);
                match (lang, datatype) {
                    (Some(l), _) => format!("\"{escaped}\"@{l}"),
                    (None, Some(d)) => format!("\"{escaped}\"^^<{d}>"),
                    (None, None) => format!("\"{escaped}\""),
                }
            }
        };
        let _ = writeln!(canonical, "{s} <{predicate}> {o} .");
    }
    super::generation::sha256_12(canonical.as_bytes())
}

/// The version IRI `g`'s header declares, if it has one.
#[must_use]
pub fn version_iri<'g>(profile: &Profile, g: &'g Graph) -> Option<&'g str> {
    let header = Subject::Iri(profile.iris.ontology_iri.clone());
    let predicate = format!("{OWL}versionIRI");
    g.iter().find_map(|(s, p, o)| match o {
        Term::Iri(iri) if *s == header && p == predicate => Some(iri.as_str()),
        _ => None,
    })
}

/// The OWL property IRI for a relation key: the vocabulary's declaration when
/// there is one, else the frozen `vc:` name.
fn relation_property(
    profile: &Profile,
    vocab: &Vocabulary,
    fm_key: &str,
    json_key: &str,
) -> String {
    let vc = profile.iris.vocabulary_namespace.as_str();
    vocab.relations.get(fm_key).map_or_else(
        || {
            let name = if json_key == "partOf" {
                "isPartOf"
            } else {
                json_key
            };
            format!("{vc}{name}")
        },
        |d| vocab.expand(&d.owl),
    )
}

fn declare_object_properties(g: &mut Graph, profile: &Profile, vocab: &Vocabulary) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    let simple = [
        "hasPart",
        "isPartOf",
        "enables",
        "enabledBy",
        "implements",
        "uses",
        "supports",
        "standardizedBy",
        "contrastsWith",
        "bridgesTo",
        "relatedTo",
        "utilises",
    ];
    for name in simple {
        declare_property(g, profile, vocab, name, false);
    }
    // requires and dependsOn are transitive.
    declare_property(g, profile, vocab, "requires", true);
    declare_property(g, profile, vocab, "dependsOn", true);

    g.add_iri(
        &format!("{vc}requires"),
        &format!("{RDFS}subPropertyOf"),
        Term::Iri(format!("{vc}dependsOn")),
    );
    for name in ["uses", "supports", "implements"] {
        g.add_iri(
            &format!("{vc}{name}"),
            &format!("{RDFS}subPropertyOf"),
            Term::Iri(format!("{vc}utilises")),
        );
    }

    // ADR-2128: a signature on any other emitted relation is emitted too, not
    // only on the fourteen above. Logical relations cannot carry one (the
    // vocabulary load refuses `SIGNATURE_ON_LOGICAL_RELATION`); the filter
    // keeps the emitter safe regardless. The graph deduplicates, so the
    // fourteen are harmlessly revisited.
    for def in vocab.relations.values().filter(|d| d.emitted) {
        if vocab.is_logical(&def.owl) {
            continue;
        }
        let uri = vocab.expand(def.owl.trim());
        for (predicate, class) in [("domain", &def.domain), ("range", &def.range)] {
            if let Some(class) = scoped_class(profile, class.as_ref()) {
                g.add_iri(&uri, &format!("{RDFS}{predicate}"), Term::Iri(class));
            }
        }
    }
}

fn declare_property(
    g: &mut Graph,
    profile: &Profile,
    vocab: &Vocabulary,
    name: &str,
    transitive: bool,
) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    let uri = format!("{vc}{name}");
    g.add_iri(
        &uri,
        &format!("{RDF}type"),
        Term::Iri(format!("{OWL}ObjectProperty")),
    );
    if transitive {
        g.add_iri(
            &uri,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}TransitiveProperty")),
        );
    }
    g.add_iri(&uri, &format!("{RDFS}label"), Term::lang(name, "en"));
    // ADR-2128: no blanket `owl:Thing` signature. A domain or range is emitted
    // only when the vocabulary scopes this property to a class.
    let (domain, range) = property_signature(profile, vocab, &uri);
    if let Some(class) = domain {
        g.add_iri(&uri, &format!("{RDFS}domain"), Term::Iri(class));
    }
    if let Some(class) = range {
        g.add_iri(&uri, &format!("{RDFS}range"), Term::Iri(class));
    }
}

/// The `(domain, range)` class IRIs the vocabulary declares for the property
/// `uri` — from the relation that emits it, else from a super-property entry.
/// A slug resolves into the class namespace like any page reference; an
/// absent value or `owl:Thing` (a tautology under OWL) yields `None`.
fn property_signature(
    profile: &Profile,
    vocab: &Vocabulary,
    uri: &str,
) -> (Option<String>, Option<String>) {
    let scoped = |v: Option<&String>| scoped_class(profile, v);
    if let Some(def) = vocab
        .relations
        .values()
        .find(|d| vocab.expand(&d.owl) == uri)
    {
        return (scoped(def.domain.as_ref()), scoped(def.range.as_ref()));
    }
    if let Some((_, def)) = vocab
        .super_properties
        .iter()
        .find(|(key, _)| vocab.expand(key) == uri)
    {
        return (scoped(def.domain.as_ref()), scoped(def.range.as_ref()));
    }
    (None, None)
}

/// A declared `domain`/`range` value as a class IRI: a slug resolves into the
/// class namespace like any page reference; absent, blank or `owl:Thing` (a
/// tautology under OWL) is no signature.
fn scoped_class(profile: &Profile, value: Option<&String>) -> Option<String> {
    value
        .map(|v| v.trim())
        .filter(|v| !v.is_empty())
        .map(|v| iri_to_uri(profile, v))
        .filter(|class| *class != format!("{OWL}Thing"))
}

fn declare_annotation_properties(g: &mut Graph, profile: &Profile) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    for name in ["sourceDomain", "qualityScore", "slug"] {
        g.add_iri(
            &format!("{vc}{name}"),
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}AnnotationProperty")),
        );
    }
}

/// The annotation properties a version 3 build uses, declared so the ontology
/// stays self-contained and EL-profile conformant.
fn declare_v3_annotation_properties(g: &mut Graph, profile: &Profile) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    // The page's authored valid time is the estate's own pair of annotation
    // properties, not memory-ontology's `temporal:validFrom`/`validUntil`: those
    // have `rdfs:domain temporal:TemporalAssertion`, so a reasoner that read them
    // on a class or an axiom would type it as an assertion record. `temporal:`
    // terms are used only on assertion-versions and closures (the contract).
    for (name, label, comment) in [
        (
            "validFrom",
            "valid from",
            "When the statement the annotated page or axiom makes began to hold in the world. Inclusive. An annotation, not a record: see the estate temporal contract for the assertion-version form.",
        ),
        (
            "validUntil",
            "valid until",
            "When the statement the annotated page or axiom stopped holding in the world. Exclusive. An annotation, not a record.",
        ),
    ] {
        let iri = format!("{vc}{name}");
        g.add_iri(
            &iri,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}AnnotationProperty")),
        );
        g.add_iri(&iri, &format!("{RDFS}label"), Term::plain(label));
        g.add_iri(&iri, &format!("{RDFS}comment"), Term::plain(comment));
    }
    for property in [
        format!("{DCTERMS}isReplacedBy"),
        format!("{PROV}wasRevisionOf"),
        format!("{vc}supersessionReason"),
        format!("{PROV}actedOnBehalfOf"),
        format!("{PROV}wasDerivedFrom"),
        format!("{PROV}hadPrimarySource"),
        format!("{DCTERMS}source"),
        format!("{vc}sourceRel"),
        format!("{vc}sourceLocator"),
        format!("{vc}sourceAt"),
    ] {
        g.add_iri(
            &property,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}AnnotationProperty")),
        );
    }
}

/// Publish a page's version 3 facts on its class (ADR-VG-010 §7, ADR-VG-011 §1).
///
/// * attribution: `prov:wasAttributedTo` the principal, and the instrument the
///   roster resolves `via` to as a second triple (never guessed);
/// * time: `vc:validFrom` and `vc:validUntil`, `xsd:dateTimeStamp` (the estate's
///   own annotation properties; memory-ontology's `temporal:` pair has a
///   `TemporalAssertion` domain and is for assertion-versions only).
///   An end on the record is acceptable here because the published file is a
///   static projection with no recorded-time query; the provenance store keeps
///   closure records;
/// * `status: deprecated` is `owl:deprecated true`;
/// * `superseded-by` is `dcterms:isReplacedBy`; each `supersedes` entry that
///   names a page is `prov:wasRevisionOf`, with its reason as an annotation of
///   that axiom. Never `temporal:supersedes`, `temporal:closes` or
///   `temporal:Closure` (memory-ontology's closing-record terms: this file
///   publishes the current state, and closing records live in the provenance
///   store), and a replaced page is not re-created as a class.
fn emit_v3(
    g: &mut Graph,
    profile: &Profile,
    roster: &super::attribution::Roster,
    uri: &str,
    facts: &crate::ir::model::V3Facts,
) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    if let Some(principal) = &facts.principal {
        g.add_iri(
            uri,
            &format!("{PROV}wasAttributedTo"),
            Term::Iri(principal.clone()),
        );
    }
    if let Some(instrument) = instrument_did(facts, roster) {
        g.add_iri(
            uri,
            &format!("{PROV}wasAttributedTo"),
            Term::Iri(instrument),
        );
    }
    let stamp = format!("{XSD}dateTimeStamp");
    if let Some(from) = &facts.valid_from {
        g.add_iri(
            uri,
            &format!("{vc}validFrom"),
            Term::typed(from.clone(), &stamp),
        );
    }
    if let Some(to) = &facts.valid_to {
        g.add_iri(
            uri,
            &format!("{vc}validUntil"),
            Term::typed(to.clone(), &stamp),
        );
    }
    if facts.status.as_deref() == Some("deprecated") {
        g.add_iri(
            uri,
            &format!("{OWL}deprecated"),
            Term::typed("true", &format!("{XSD}boolean")),
        );
    }
    for replaced_by in &facts.superseded_by {
        g.add_iri(
            uri,
            &format!("{DCTERMS}isReplacedBy"),
            Term::Iri(iri_to_uri(profile, replaced_by)),
        );
    }
    for entry in &facts.supersedes {
        let Some(target) = &entry.target else {
            continue;
        };
        let revision = format!("{PROV}wasRevisionOf");
        let target = iri_to_uri(profile, target);
        g.add_iri(uri, &revision, Term::Iri(target.clone()));
        let axiom = Subject::Blank(g.fresh_blank());
        for (predicate, object) in [
            (format!("{RDF}type"), Term::Iri(format!("{OWL}Axiom"))),
            (format!("{OWL}annotatedSource"), Term::Iri(uri.to_owned())),
            (format!("{OWL}annotatedProperty"), Term::Iri(revision)),
            (format!("{OWL}annotatedTarget"), Term::Iri(target)),
            (
                format!("{vc}supersessionReason"),
                Term::plain(entry.reason.clone()),
            ),
        ] {
            g.add(axiom.clone(), predicate, object);
        }
    }
}

/// The DID of the instrument a page's `via` names, through the roster. `None`
/// when there is no `via` or the roster cannot resolve it: never guessed.
fn instrument_did(
    facts: &crate::ir::model::V3Facts,
    roster: &super::attribution::Roster,
) -> Option<String> {
    facts
        .via
        .as_deref()
        .and_then(|v| v.parse::<crate::input::okf::Actor>().ok())
        .and_then(|a| roster.resolve(&a).map(|generator| generator.did.clone()))
}

/// The predicate a typed source publishes as (ADR-VG-010 §7). The ADR names
/// three predicates for six relations and gives no mapping; this one is a
/// reading, listed as a ruling: `derived-from` is `prov:wasDerivedFrom`,
/// `origin` is `prov:hadPrimarySource` (the PROV subproperty), and every other
/// relation is `dcterms:source`.
fn source_predicate(rel: &str) -> String {
    match rel {
        "derived-from" => format!("{PROV}wasDerivedFrom"),
        "origin" => format!("{PROV}hadPrimarySource"),
        _ => format!("{DCTERMS}source"),
    }
}

/// Publish a page's typed `sources` as annotations on its class: the triple
/// `<class> <predicate> <target>` with `owl:Axiom` annotations (`vc:sourceRel`,
/// `vc:sourceLocator`, `vc:sourceAt`) when the predicate alone loses
/// something (`episode`, `evidence` and `standard` all read `dcterms:source`)
/// or the entry has a locator or a date. All three predicates are annotation
/// properties, so the reasoner never sees them. Only entries the corpus kept
/// are here: a source that points at a non-public page was withheld when the
/// corpus was built and is not in `facts`.
fn emit_v3_sources(g: &mut Graph, profile: &Profile, uri: &str, facts: &crate::ir::model::V3Facts) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    for source in &facts.sources {
        let predicate = source_predicate(&source.rel);
        g.add_iri(uri, &predicate, Term::Iri(source.target.clone()));
        let lossy = !matches!(source.rel.as_str(), "origin" | "derived-from" | "reference");
        if !lossy && source.locator.is_none() && source.at.is_none() {
            continue;
        }
        let axiom = Subject::Blank(g.fresh_blank());
        for (p, o) in [
            (format!("{RDF}type"), Term::Iri(format!("{OWL}Axiom"))),
            (format!("{OWL}annotatedSource"), Term::Iri(uri.to_owned())),
            (format!("{OWL}annotatedProperty"), Term::Iri(predicate)),
            (
                format!("{OWL}annotatedTarget"),
                Term::Iri(source.target.clone()),
            ),
            (format!("{vc}sourceRel"), Term::plain(source.rel.clone())),
        ] {
            g.add(axiom.clone(), p, o);
        }
        if let Some(locator) = &source.locator {
            g.add(
                axiom.clone(),
                format!("{vc}sourceLocator"),
                Term::plain(locator.clone()),
            );
        }
        if let Some(at) = &source.at {
            g.add(axiom, format!("{vc}sourceAt"), Term::plain(at.clone()));
        }
    }
}

/// The IRI of the property a `statements` key publishes as, from the
/// vocabulary's relation table.
fn statement_property(vocab: &Vocabulary, key: &str) -> Option<String> {
    vocab.relations.get(key).map(|d| vocab.expand(&d.owl))
}

/// Publish a page's open statements (ADR-VG-010 §4, §7) as `owl:Axiom`
/// annotations on the relation triples they qualify, each with
/// `vc:validFrom`.
///
/// An open statement is already in the relation list, so the triple exists
/// and is unchanged: the reasoner's input is the same with or without the
/// annotation. An entry is skipped when it has no strict `valid-from` (there is
/// nothing to say), when it is closed (closed statements are history, see
/// [`build_history_graph`]) or when the graph does not hold the triple it
/// would annotate (a relation this build does not emit, or a value the page
/// does not list): an annotation never asserts a triple of its own.
fn emit_v3_open_statements(
    g: &mut Graph,
    profile: &Profile,
    vocab: &Vocabulary,
    uri: &str,
    facts: &crate::ir::model::V3Facts,
) {
    let vc = profile.iris.vocabulary_namespace.as_str();
    let stamp = format!("{XSD}dateTimeStamp");
    for entry in &facts.statements {
        let (None, Some(from), Some(property)) = (
            &entry.valid_to,
            &entry.valid_from,
            statement_property(vocab, &entry.key),
        ) else {
            continue;
        };
        let target = Term::Iri(iri_to_uri(profile, &entry.value));
        if !g.contains(&Subject::Iri(uri.to_owned()), &property, &target) {
            continue;
        }
        let axiom = Subject::Blank(g.fresh_blank());
        for (p, o) in [
            (format!("{RDF}type"), Term::Iri(format!("{OWL}Axiom"))),
            (format!("{OWL}annotatedSource"), Term::Iri(uri.to_owned())),
            (format!("{OWL}annotatedProperty"), Term::Iri(property)),
            (format!("{OWL}annotatedTarget"), target),
            (format!("{vc}validFrom"), Term::typed(from.clone(), &stamp)),
        ] {
            g.add(axiom.clone(), p, o);
        }
    }
}

/// The graph of closed statements, written to `data/history.ttl` under
/// vocabulary 3 (ADR-VG-010 §7: closed statements go to a separate file, never
/// into `ontology.ttl`, so no reasoner sees a union of versions).
///
/// The ADR fixes the file and not its shape, so this is the smallest form that
/// carries every fact of a closed entry, and it is a ruling for the owner. One
/// `rdf:Statement` per closed entry: `rdf:subject` the class, `rdf:predicate`
/// the relation property, `rdf:object` the value, then
/// `vc:validFrom` and `vc:validUntil`, `vc:supersessionReason`
/// (`reason`), `dcterms:isReplacedBy` (`replaced-by`), `prov:generatedAtTime`
/// (`at`), `prov:wasAttributedTo` (`by`, the canonical principal) and one
/// `dcterms:source` per cited source id the page published. `rdf:Statement` is
/// a reification and so asserts nothing: loading this file beside
/// `ontology.ttl` does not put a closed triple back. (`owl:Axiom` would: an
/// OWL parser reads it as the axiom.) An entry whose relation is not in the
/// vocabulary, or that has no `valid-to`, is not here. Only public records are
/// written, and a value or replacement naming a non-public page was removed
/// from the entry when the corpus was cleaned. The graph is empty when no
/// page has a closed statement, and the file is then a prologue only.
#[must_use]
pub fn build_history_graph(profile: &Profile, corpus: &Corpus, vocab: &Vocabulary) -> Graph {
    let vc = profile.iris.vocabulary_namespace.as_str();
    let stamp = format!("{XSD}dateTimeStamp");
    let mut g = Graph::new();
    for record in corpus
        .records
        .iter()
        .filter(|r| r.public && r.has_ontology && !r.iri.is_empty())
    {
        let Some(facts) = record.v3.as_deref() else {
            continue;
        };
        let class = iri_to_uri(profile, &record.iri);
        for entry in &facts.statements {
            let (Some(until), Some(property)) =
                (&entry.valid_to, statement_property(vocab, &entry.key))
            else {
                continue;
            };
            let node = Subject::Blank(g.fresh_blank());
            g.add(
                node.clone(),
                format!("{RDF}type"),
                Term::Iri(format!("{RDF}Statement")),
            );
            g.add(
                node.clone(),
                format!("{RDF}subject"),
                Term::Iri(class.clone()),
            );
            g.add(node.clone(), format!("{RDF}predicate"), Term::Iri(property));
            g.add(
                node.clone(),
                format!("{RDF}object"),
                Term::Iri(iri_to_uri(profile, &entry.value)),
            );
            if let Some(from) = &entry.valid_from {
                g.add(
                    node.clone(),
                    format!("{vc}validFrom"),
                    Term::typed(from.clone(), &stamp),
                );
            }
            g.add(
                node.clone(),
                format!("{vc}validUntil"),
                Term::typed(until.clone(), &stamp),
            );
            if let Some(reason) = &entry.reason {
                g.add(
                    node.clone(),
                    format!("{vc}supersessionReason"),
                    Term::plain(reason.clone()),
                );
            }
            if let Some(replacement) = &entry.replaced_by {
                g.add(
                    node.clone(),
                    format!("{DCTERMS}isReplacedBy"),
                    Term::Iri(iri_to_uri(profile, replacement)),
                );
            }
            if let Some(at) = &entry.at {
                let term = if crate::input::time::parse_utc_seconds(at).is_some() {
                    Term::typed(at.clone(), &stamp)
                } else {
                    Term::plain(at.clone())
                };
                g.add(node.clone(), format!("{PROV}generatedAtTime"), term);
            }
            if let Some(by) = &entry.by {
                g.add(
                    node.clone(),
                    format!("{PROV}wasAttributedTo"),
                    Term::Iri(by.clone()),
                );
            }
            for id in &entry.sources {
                for source in facts.sources.iter().filter(|s| &s.id == id) {
                    g.add(
                        node.clone(),
                        format!("{DCTERMS}source"),
                        Term::Iri(source.target.clone()),
                    );
                }
            }
        }
    }
    g
}

impl Graph {
    /// This graph without the triples of any class marked `owl:deprecated true`
    /// (ADR-VG-010 §7: a deprecated class and its axioms leave the reasoner's
    /// input). `None` when no class is deprecated, so the caller keeps the
    /// graph it has.
    #[must_use]
    pub fn without_deprecated(&self) -> Option<Graph> {
        let deprecated: BTreeSet<&Subject> = self
            .triples
            .iter()
            .filter(|(_, preds)| {
                preds.get(&format!("{OWL}deprecated")).is_some_and(|objs| {
                    objs.iter()
                        .any(|o| matches!(o, Term::Literal { value, .. } if value == "true"))
                })
            })
            .map(|(s, _)| s)
            .collect();
        if deprecated.is_empty() {
            return None;
        }
        let mut out = Graph {
            next_bnode: self.next_bnode,
            ..Graph::default()
        };
        for (subject, predicate, object) in self.iter() {
            if !deprecated.contains(subject) {
                out.add(subject.clone(), predicate, object.clone());
            }
        }
        Some(out)
    }
}

fn declare_maturity(g: &mut Graph, profile: &Profile) {
    if profile.lifecycle.maturity_levels.is_empty() {
        return;
    }
    let vc = profile.iris.vocabulary_namespace.as_str();
    let ngm = profile.iris.class_base();
    let ngmi = profile.iris.individual_base();
    let has_maturity = format!("{vc}hasMaturity");
    g.add_iri(
        &has_maturity,
        &format!("{RDF}type"),
        Term::Iri(format!("{OWL}ObjectProperty")),
    );
    g.add_iri(
        &has_maturity,
        &format!("{RDFS}label"),
        Term::lang("hasMaturity", "en"),
    );
    let maturity_class = format!("{ngm}MaturityLevel");
    g.add_iri(
        &maturity_class,
        &format!("{RDF}type"),
        Term::Iri(format!("{OWL}Class")),
    );
    g.add_iri(
        &maturity_class,
        &format!("{RDFS}label"),
        Term::lang("Maturity Level", "en"),
    );
    g.add_iri(
        &has_maturity,
        &format!("{RDFS}range"),
        Term::Iri(maturity_class.clone()),
    );
    for crate::profile::Term { slug, label } in &profile.lifecycle.maturity_levels {
        let uri = format!("{ngmi}maturity-{slug}");
        g.add_iri(
            &uri,
            &format!("{RDF}type"),
            Term::Iri(format!("{OWL}NamedIndividual")),
        );
        g.add_iri(
            &uri,
            &format!("{RDF}type"),
            Term::Iri(maturity_class.clone()),
        );
        g.add_iri(
            &uri,
            &format!("{RDFS}label"),
            Term::lang(label.as_str(), "en"),
        );
    }
}

/// Map a corpus IRI onto its HTTP projection, exactly as
/// `jsonld_to_turtle._iri_to_uriref` did.
#[must_use]
pub fn iri_to_uri(profile: &Profile, iri: &str) -> String {
    if iri == "owl:Thing" {
        return format!("{OWL}Thing");
    }
    if let Some(published) = profile.iris.project(iri) {
        return published;
    }
    if iri.starts_with("http") {
        return iri.to_owned();
    }
    format!("{}{iri}", profile.iris.class_base())
}

fn slug_from_uri(uri: &str) -> String {
    uri.rsplit('/').next().unwrap_or(uri).to_owned()
}

/// Reconstruct a display label from a slug (`_label_from_slug`).
#[must_use]
pub fn label_from_slug(profile: &Profile, slug: &str) -> String {
    slug.split('-')
        .map(|part| {
            profile
                .labels
                .acronyms
                .get(part)
                .map_or_else(|| capitalise(part), Clone::clone)
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Python's `str.capitalize()`: first character upper, the rest lower.
fn capitalise(s: &str) -> String {
    let mut chars = s.chars();
    match chars.next() {
        None => String::new(),
        Some(first) => first
            .to_uppercase()
            .chain(chars.flat_map(char::to_lowercase))
            .collect(),
    }
}

/// `xsd:float` lexical form: `rdflib` writes a Python float's `repr`, which
/// always carries a decimal point.
fn format_float(v: f64) -> String {
    if v.fract() == 0.0 && v.abs() < 1e15 {
        format!("{v:.1}")
    } else {
        let s = v.to_string();
        if s.contains('.') || s.contains('e') || s.contains('E') {
            s
        } else {
            format!("{s}.0")
        }
    }
}

/// A Turtle file the build emitted that a strict parser refuses.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InvalidTurtle {
    /// The artefact, e.g. `data/ontology.ttl`.
    pub file: String,
    /// The parser's reason, with its position.
    pub error: String,
}

impl std::fmt::Display for InvalidTurtle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "TURTLE_INVALID: {} does not parse as Turtle ({}); no bundle written",
            self.file, self.error
        )
    }
}

impl std::error::Error for InvalidTurtle {}

/// Parse `text` with `oxttl`'s strict Turtle parser (IRIs and language tags
/// validated, nothing lenient) and refuse it on the first error.
///
/// The build calls this on every Turtle file it emits, before anything is
/// written, so "the Turtle is always valid" is a check the build enforces,
/// not a property of the emitter it asserts. Every IRI that reaches the
/// Turtle is meant to be valid already (a page's own identifier by
/// `INVALID_IDENTITY_IRI` in `validate`, a cited URL by `iri::encode_iri`);
/// this catches whatever no rule anticipated, such as a vocabulary's own
/// `tail_iris`.
///
/// # Errors
/// [`InvalidTurtle`] naming `file` and the parser's error.
pub fn check_strict(file: &str, text: &str) -> Result<(), InvalidTurtle> {
    for triple in oxttl::TurtleParser::new().for_slice(text.as_bytes()) {
        triple.map_err(|e| InvalidTurtle {
            file: file.to_owned(),
            error: e.to_string(),
        })?;
    }
    Ok(())
}

/// Serialise the graph as Turtle.
///
/// Output is deterministic: prefixes in a fixed order, then subjects, their
/// predicates and objects in the graph's canonical order.
#[must_use]
pub fn serialise(profile: &Profile, g: &Graph) -> String {
    let iris = &profile.iris;
    let mut prefixes: Vec<(&str, &str)> = vec![
        ("dc", DCTERMS),
        (iris.class_prefix.as_str(), iris.class_base()),
        (iris.individual_prefix.as_str(), iris.individual_base()),
        ("owl", OWL),
        ("prov", "http://www.w3.org/ns/prov#"),
        ("rdf", RDF),
        ("rdfs", RDFS),
        ("skos", SKOS),
        (
            iris.vocabulary_prefix.as_str(),
            iris.vocabulary_namespace.as_str(),
        ),
        ("xsd", XSD),
    ];
    // Turtle prefix declarations are sorted by name, as the estate output always was.
    prefixes.sort_by(|a, b| a.0.cmp(b.0));
    let prefixes = prefixes.as_slice();
    let mut out = String::new();
    for (prefix, base) in prefixes {
        let _ = writeln!(out, "@prefix {prefix}: <{base}> .");
    }
    out.push('\n');

    for (subject, preds) in &g.triples {
        let s = match subject {
            Subject::Iri(iri) => shorten(iri, prefixes),
            Subject::Blank(id) => format!("_:{id}"),
        };
        let _ = write!(out, "{s}");
        let mut first = true;
        for (predicate, objects) in preds {
            for object in objects {
                let sep = if first { " " } else { " ;\n    " };
                first = false;
                let _ = write!(
                    out,
                    "{sep}{} {}",
                    render_predicate(predicate, prefixes),
                    render_term(object, prefixes)
                );
            }
        }
        out.push_str(" .\n");
    }
    out
}

fn render_term(t: &Term, prefixes: &[(&str, &str)]) -> String {
    match t {
        Term::Iri(iri) => shorten(iri, prefixes),
        Term::Blank(id) => format!("_:{id}"),
        Term::Literal {
            value,
            lang,
            datatype,
        } => {
            let escaped = escape_literal(value);
            match (lang, datatype) {
                (Some(l), _) => format!("\"{escaped}\"@{l}"),
                (None, Some(d)) => format!("\"{escaped}\"^^{}", shorten(d, prefixes)),
                (None, None) => format!("\"{escaped}\""),
            }
        }
    }
}

fn escape_literal(v: &str) -> String {
    let mut out = String::with_capacity(v.len());
    for c in v.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

/// Shorten an IRI to `prefix:local` when the local part is a legal `PN_LOCAL`,
/// else write it in angle brackets.
fn render_predicate(iri: &str, prefixes: &[(&str, &str)]) -> String {
    if iri == format!("{RDF}type") {
        "a".to_owned()
    } else {
        shorten(iri, prefixes)
    }
}

fn shorten(iri: &str, prefixes: &[(&str, &str)]) -> String {
    for (prefix, base) in prefixes {
        if let Some(local) = iri.strip_prefix(*base) {
            if !local.is_empty()
                && local
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
                && local.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_')
                && !local.ends_with('.')
            {
                return format!("{prefix}:{local}");
            }
        }
    }
    format!("<{iri}>")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::model::Ref;
    use crate::profile::testing::{est, ngm, ngmi, vc};
    use indexmap::IndexMap;

    fn vocab() -> Vocabulary {
        Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:     { owl: "rdfs:subClassOf" }
  requires: { owl: "vc:requires", restriction: true }
  has-part: { owl: "vc:hasPart", restriction: true }
  part-of:  { owl: "vc:isPartOf" }
"#,
        )
        .unwrap()
    }

    /// The same relations with no `restriction` flag anywhere.
    fn vocab_without_restrictions() -> Vocabulary {
        Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:     { owl: "rdfs:subClassOf" }
  requires: { owl: "vc:requires" }
  has-part: { owl: "vc:hasPart" }
  part-of:  { owl: "vc:isPartOf", restriction: true }
"#,
        )
        .unwrap()
    }

    /// Every `owl:onProperty` a restriction in `g` points at.
    fn restricted_properties(g: &Graph) -> BTreeSet<String> {
        g.iter()
            .filter(|(_, p, _)| *p == format!("{OWL}onProperty"))
            .filter_map(|(_, _, o)| match o {
                Term::Iri(i) => Some(i.clone()),
                _ => None,
            })
            .collect()
    }

    /// A pair of declared classes linked by `requires`, `has-part` and
    /// `part-of`, so each relation has a candidate restriction.
    fn linked_pair() -> crate::ir::model::Corpus {
        let target = || {
            vec![Ref {
                iri: "urn:ngm:class:b".into(),
                label: "B".into(),
            }]
        };
        let mut a = record("A");
        a.relations.insert("requires", target());
        a.relations.insert("hasPart", target());
        a.relations.insert("partOf", target());
        corpus_of(vec![a, record("B")])
    }

    #[test]
    fn restrictions_follow_the_vocabulary_flag() {
        let flagged = build_graph(est(), &linked_pair(), &vocab(), true);
        assert_eq!(
            restricted_properties(&flagged),
            BTreeSet::from([format!("{}hasPart", vc()), format!("{}requires", vc())]),
            "exactly the relations flagged `restriction: true`"
        );
    }

    #[test]
    fn an_absent_restriction_flag_means_no_restriction() {
        let g = build_graph(est(), &linked_pair(), &vocab_without_restrictions(), true);
        assert_eq!(
            restricted_properties(&g),
            BTreeSet::from([format!("{}isPartOf", vc())]),
            "requires/has-part lose their restriction once unflagged; part-of gains one"
        );
    }

    fn record(id: &str) -> crate::ir::model::ClassRecord {
        crate::ir::model::ClassRecord {
            page_id: id.to_owned(),
            slug: crate::input::slug::slugify(id),
            title: id.to_owned(),
            public: true,
            page_iri: String::new(),
            iri: format!("urn:ngm:class:{}", crate::input::slug::slugify(id)),
            label: id.to_owned(),
            entity_type: EntityType::Class,
            domain: "spatial-computing".into(),
            definition: String::new(),
            maturity: "established".into(),
            quality: 0.35,
            legacy_term_id: String::new(),
            attestations: Default::default(),
            generated_by: None,
            certification: crate::input::okf::Certification::default(),
            v3: None,
            sub_class_of: Vec::new(),
            instance_of: Vec::new(),
            relations: IndexMap::new(),
            links: Vec::new(),
            aliases: Vec::new(),
            body: String::new(),
            has_ontology: true,
            defines_as: Vec::new(),
        }
    }

    fn corpus_of(records: Vec<crate::ir::model::ClassRecord>) -> Corpus {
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
    fn maps_urns_onto_the_http_projection() {
        assert_eq!(iri_to_uri(est(), "urn:ngm:class:x"), format!("{}x", ngm()));
        assert_eq!(
            iri_to_uri(est(), "urn:ngm:individual:y"),
            format!("{}y", ngmi())
        );
        assert_eq!(iri_to_uri(est(), "owl:Thing"), format!("{OWL}Thing"));
        assert_eq!(
            iri_to_uri(est(), "https://example.org/z"),
            "https://example.org/z"
        );
        assert_eq!(iri_to_uri(est(), "bare"), format!("{}bare", ngm()));
    }

    #[test]
    fn rebuilds_labels_with_acronyms() {
        assert_eq!(label_from_slug(est(), "ai-reasoning"), "AI Reasoning");
        assert_eq!(label_from_slug(est(), "knowledge-graph"), "Knowledge Graph");
        assert_eq!(label_from_slug(est(), "defi-protocol"), "DeFi Protocol");
    }

    #[test]
    fn emits_a_class_with_its_annotations() {
        let g = build_graph(
            est(),
            &corpus_of(vec![record("Knowledge Graph")]),
            &vocab(),
            true,
        );
        let ttl = serialise(est(), &g);
        assert!(ttl.contains("ngm:knowledge-graph a owl:Class"));
        assert!(ttl.contains("vc:sourceDomain \"spatial-computing\""));
        assert!(ttl.contains("vc:hasMaturity ngmi:maturity-established"));
        assert!(ttl.contains("vc:qualityScore \"0.35\"^^xsd:float"));
    }

    fn v3_vocab() -> Vocabulary {
        let mut v = vocab();
        v.version = 3;
        v
    }

    const B4: &str = "did:nostr:b41654017f6850b13857d19d8ae0e3f88f1365600cab0321e8101c9e92682f7a";

    #[test]
    fn version_3_publishes_time_supersession_and_the_principal() {
        use crate::ir::model::{SupersessionFact, V3Facts};
        let mut r = record("Decentralised Finance");
        r.v3 = Some(Box::new(V3Facts {
            status: Some("deprecated".into()),
            valid_from: Some("2022-10-25T00:00:00Z".into()),
            valid_to: Some("2026-11-21T00:00:00Z".into()),
            superseded_by: vec!["urn:ngm:class:defi-2".into()],
            supersedes: vec![
                SupersessionFact {
                    target: Some("urn:ngm:class:decentralized-finance".into()),
                    reason: "merged".into(),
                },
                SupersessionFact {
                    target: None,
                    reason: "corrected".into(),
                },
            ],
            principal: Some(B4.into()),
            via: Some("agent:enrichment-swarm/6".into()),
            ..V3Facts::default()
        }));
        let roster = crate::build::attribution::Roster::from_yaml_str(
            "generators:\n  - did: did:nostr:94773a699927da1ef879b90843890b1fe0e671ae898163f4337dcbe5f96992c0\n    label: enrichment-swarm\n    version: \"6\"\n    kind: process\n",
        );
        let g = build_graph_attributed(est(), &corpus_of(vec![r]), &v3_vocab(), true, &roster);
        let ttl = serialise(est(), &g);
        assert!(
            !ttl.contains("@prefix temporal:"),
            "no temporal: prefix in the published ontology: {ttl}"
        );
        assert!(ttl.contains("vc:validFrom \"2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp"));
        assert!(ttl.contains("vc:validUntil \"2026-11-21T00:00:00Z\"^^xsd:dateTimeStamp"));
        assert!(
            ttl.contains("owl:deprecated true")
                || ttl.contains("owl:deprecated \"true\"^^xsd:boolean"),
            "{ttl}"
        );
        assert!(ttl.contains("dc:isReplacedBy ngm:defi-2"), "{ttl}");
        assert!(ttl.contains("prov:wasRevisionOf ngm:decentralized-finance"));
        // The reason is an annotation on that axiom, and the withdrawal entry (no page) adds nothing.
        assert!(ttl.contains("owl:annotatedTarget ngm:decentralized-finance"));
        assert!(ttl.contains("vc:supersessionReason \"merged\""));
        assert!(!ttl.contains("corrected"));
        // The principal, then the instrument as a second attribution.
        assert!(
            ttl.contains(&format!("<{B4}>")) || ttl.contains(B4),
            "{ttl}"
        );
        assert!(ttl.contains("94773a69"));
        // The loser is never re-created as a class.
        assert!(!ttl.contains("ngm:decentralized-finance a owl:Class"));
        // None of memory-ontology's closing-record terms, in either namespace
        // form, and no retired placeholder IRI.
        assert!(!ttl.contains("temporal:") && !ttl.contains("supersedes"));
        assert!(!ttl.contains("agent-memory"));
        assert!(!ttl.contains("closes") && !ttl.contains(concat!("nova", ".dev")));
    }

    #[test]
    fn version_3_publishes_typed_sources_as_annotations_by_relation() {
        use crate::ir::model::{SourceFact, V3Facts};
        let src = |id: &str, rel: &str, target: &str, locator: Option<&str>| SourceFact {
            id: id.into(),
            rel: rel.into(),
            target: target.into(),
            at: None,
            locator: locator.map(Into::into),
        };
        let mut r = record("Cited");
        r.v3 = Some(Box::new(V3Facts {
            sources: vec![
                src("a", "origin", "urn:visionflow:page:pub1", None),
                src(
                    "b",
                    "derived-from",
                    "urn:visionflow:page:brief1",
                    Some("sha256-v1:ab"),
                ),
                src(
                    "c",
                    "evidence",
                    "urn:visionflow:page:pub2",
                    Some("fp:32ebb74ef2751e32"),
                ),
                src("d", "reference", "https://example.org/r", None),
            ],
            ..V3Facts::default()
        }));
        let g = build_graph(est(), &corpus_of(vec![r]), &v3_vocab(), true);
        let ttl = serialise(est(), &g);
        assert!(
            ttl.contains("prov:hadPrimarySource <urn:visionflow:page:pub1>"),
            "{ttl}"
        );
        assert!(
            ttl.contains("prov:wasDerivedFrom <urn:visionflow:page:brief1>"),
            "{ttl}"
        );
        assert!(
            ttl.contains("dc:source <urn:visionflow:page:pub2>"),
            "{ttl}"
        );
        assert!(ttl.contains("dc:source <https://example.org/r>"), "{ttl}");
        // Evidence is told apart from a plain reference by its axiom annotation, with the locator.
        assert!(ttl.contains("vc:sourceRel \"evidence\""), "{ttl}");
        assert!(
            ttl.contains("vc:sourceLocator \"fp:32ebb74ef2751e32\""),
            "{ttl}"
        );
        assert!(ttl.contains("vc:sourceLocator \"sha256-v1:ab\""), "{ttl}");
        // Origin and a bare reference need no annotation: the predicate says it.
        assert!(
            !ttl.contains("vc:sourceRel \"origin\"") && !ttl.contains("vc:sourceRel \"reference\"")
        );
        // They are annotation properties: nothing for the reasoner.
        for p in ["prov:wasDerivedFrom", "prov:hadPrimarySource", "dc:source"] {
            assert!(
                ttl.contains(&format!("{p} a owl:AnnotationProperty")),
                "{p}\n{ttl}"
            );
        }
    }

    fn statement(
        value: &str,
        from: Option<&str>,
        to: Option<&str>,
    ) -> crate::ir::model::StatementFact {
        crate::ir::model::StatementFact {
            key: "requires".into(),
            value: value.into(),
            valid_from: from.map(Into::into),
            valid_to: to.map(Into::into),
            reason: None,
            replaced_by: None,
            at: None,
            by: None,
            sources: Vec::new(),
        }
    }

    #[test]
    fn version_3_annotates_open_statements_and_writes_closed_ones_to_history() {
        use crate::ir::model::{Ref, SourceFact, V3Facts};
        let mut r = record("Standard");
        r.relations.insert(
            "requires",
            vec![Ref {
                iri: "urn:ngm:class:iso-27001-2022".into(),
                label: "ISO 27001 2022".into(),
            }],
        );
        let mut closed = statement(
            "urn:ngm:class:iso-27001-2013",
            Some("2013-10-01T00:00:00Z"),
            Some("2022-10-25T00:00:00Z"),
        );
        closed.reason = Some("world-changed".into());
        closed.replaced_by = Some("urn:ngm:class:iso-27001-2022".into());
        closed.at = Some("2026-11-21T10:00:00Z".into());
        closed.by = Some(B4.into());
        closed.sources = vec!["iso".into(), "private-one".into()];
        r.v3 = Some(Box::new(V3Facts {
            statements: vec![
                statement(
                    "urn:ngm:class:iso-27001-2022",
                    Some("2022-10-25T00:00:00Z"),
                    None,
                ),
                // Open, but the relation list does not hold it: no annotation, no triple.
                statement("urn:ngm:class:ghost", Some("2020-01-01T00:00:00Z"), None),
                // Open with no start says nothing a reader could use.
                statement("urn:ngm:class:iso-27001-2022", None, None),
                closed,
            ],
            sources: vec![SourceFact {
                id: "iso".into(),
                rel: "standard".into(),
                target: "https://www.iso.org/standard/27001".into(),
                at: None,
                locator: None,
            }],
            ..V3Facts::default()
        }));
        let corpus = corpus_of(vec![r]);
        let g = build_graph(est(), &corpus, &v3_vocab(), true);
        let ttl = serialise(est(), &g);
        assert!(ttl.contains("owl:annotatedProperty vc:requires"), "{ttl}");
        assert!(
            ttl.contains("owl:annotatedTarget ngm:iso-27001-2022"),
            "{ttl}"
        );
        assert!(
            ttl.contains("vc:validFrom \"2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp"),
            "{ttl}"
        );
        assert_eq!(
            ttl.matches("owl:annotatedProperty vc:requires").count(),
            1,
            "{ttl}"
        );
        // Nothing closed, and nothing about a statement that is not in the list, reaches the reasoner's file.
        assert!(
            !ttl.contains("iso-27001-2013") && !ttl.contains("ghost"),
            "{ttl}"
        );
        assert!(!ttl.contains("2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp ;\n    vc:validUntil"));

        let history = serialise(est(), &build_history_graph(est(), &corpus, &v3_vocab()));
        for want in [
            "a rdf:Statement",
            "rdf:subject ngm:standard",
            "rdf:predicate vc:requires",
            "rdf:object ngm:iso-27001-2013",
            "vc:validFrom \"2013-10-01T00:00:00Z\"^^xsd:dateTimeStamp",
            "vc:validUntil \"2022-10-25T00:00:00Z\"^^xsd:dateTimeStamp",
            "vc:supersessionReason \"world-changed\"",
            "dc:isReplacedBy ngm:iso-27001-2022",
            "prov:generatedAtTime \"2026-11-21T10:00:00Z\"^^xsd:dateTimeStamp",
            "dc:source <https://www.iso.org/standard/27001>",
        ] {
            assert!(history.contains(want), "{want}\n{history}");
        }
        assert!(history.contains(B4), "{history}");
        // A source id the page did not publish is not invented.
        assert!(!history.contains("private-one"), "{history}");
        // A non-asserting reification: never an axiom, never a class, never the open statement.
        assert!(
            !history.contains("owl:Axiom") && !history.contains("owl:Class"),
            "{history}"
        );
        assert!(
            !history.contains("rdf:object ngm:iso-27001-2022"),
            "{history}"
        );
        assert_eq!(history.matches("a rdf:Statement").count(), 1);
    }

    #[test]
    fn history_is_empty_without_closed_statements_and_under_version_2() {
        let corpus = corpus_of(vec![record("Plain")]);
        let history = build_history_graph(est(), &corpus, &v3_vocab());
        assert_eq!(history.iter().count(), 0);
        assert!(!serialise(est(), &history).contains("temporal"));
    }

    /// Reading 2: a consumer must be able to tell the principal from the
    /// instrument. Two `prov:wasAttributedTo` objects cannot say which is which,
    /// so the instrument is tied to its principal by `prov:actedOnBehalfOf`,
    /// once per pair the pages actually name.
    #[test]
    fn version_3_ties_each_instrument_to_the_principal_it_directed() {
        use crate::ir::model::V3Facts;
        const SWARM: &str =
            "did:nostr:94773a699927da1ef879b90843890b1fe0e671ae898163f4337dcbe5f96992c0";
        let facts = |via: Option<&str>| {
            Some(Box::new(V3Facts {
                principal: Some(B4.into()),
                via: via.map(Into::into),
                ..V3Facts::default()
            }))
        };
        let (mut a, mut b, mut c, mut d) = (
            record("Alpha"),
            record("Beta"),
            record("Gamma"),
            record("Delta"),
        );
        a.v3 = facts(Some("agent:enrichment-swarm/6"));
        b.v3 = facts(Some("agent:enrichment-swarm/6"));
        c.v3 = facts(Some("agent:not-in-the-roster/1")); // cannot be resolved: never guessed
        d.v3 = facts(None); // no instrument
        let roster = crate::build::attribution::Roster::from_yaml_str(&format!(
            "generators:\n  - did: {SWARM}\n    label: enrichment-swarm\n    version: \"6\"\n    kind: process\n  - did: did:nostr:{}\n    label: unused-swarm\n    version: \"1\"\n    kind: process\n",
            "ab".repeat(32)
        ));
        let corpus = corpus_of(vec![a, b, c, d]);
        let g = build_graph_attributed(est(), &corpus, &v3_vocab(), true, &roster);
        let ttl = serialise(est(), &g);
        let pair = format!("<{SWARM}> prov:actedOnBehalfOf <{B4}>");
        assert_eq!(ttl.matches(&pair).count(), 1, "{ttl}");
        // Only the pair the pages name: the roster's other generator makes no claim.
        assert_eq!(ttl.matches("prov:actedOnBehalfOf <").count(), 1, "{ttl}");
        assert!(
            ttl.contains("prov:actedOnBehalfOf a owl:AnnotationProperty"),
            "{ttl}"
        );
        // Nothing is typed: the corpus stays pure TBox (an agent class assertion would make an individual).
        assert!(
            !ttl.contains("prov:Person") && !ttl.contains("prov:SoftwareAgent"),
            "{ttl}"
        );
        // Version 2 says nothing of it.
        let g2 = build_graph_attributed(est(), &corpus, &vocab(), true, &roster);
        assert!(!serialise(est(), &g2).contains("actedOnBehalfOf"));
    }

    #[test]
    fn version_2_emits_none_of_it_and_keeps_its_prologue() {
        let g = build_graph(est(), &corpus_of(vec![record("Plain")]), &vocab(), true);
        let ttl = serialise(est(), &g);
        assert!(!ttl.contains("temporal"), "{ttl}");
        assert!(!ttl.contains("supersessionReason"));
        assert!(g.without_deprecated().is_none());
    }

    #[test]
    fn a_deprecated_class_leaves_the_reasoner_view_but_not_the_ontology() {
        use crate::ir::model::V3Facts;
        let mut keep = record("Keep");
        keep.v3 = Some(Box::new(V3Facts::default()));
        let mut old = record("Old");
        old.v3 = Some(Box::new(V3Facts {
            status: Some("deprecated".into()),
            ..V3Facts::default()
        }));
        let g = build_graph(est(), &corpus_of(vec![keep, old]), &v3_vocab(), true);
        let ttl = serialise(est(), &g);
        assert!(ttl.contains("ngm:old a owl:Class"));
        let view = g.without_deprecated().expect("one class is deprecated");
        let reasoned = serialise(est(), &view);
        assert!(!reasoned.contains("ngm:old "), "{reasoned}");
        assert!(reasoned.contains("ngm:keep a owl:Class"));
    }

    #[test]
    fn a_taxonomic_parent_also_gets_skos_broader() {
        let mut child = record("Child");
        child.sub_class_of = vec![Ref {
            iri: "urn:ngm:class:spatial-computing".into(),
            label: "Spatial Computing".into(),
        }];
        let g = build_graph(est(), &corpus_of(vec![child]), &vocab(), true);
        let ttl = serialise(est(), &g);
        assert!(ttl.contains("skos:broader ngm:spatial-computing"));
        assert!(ttl.contains("rdfs:subClassOf ngm:spatial-computing"));
    }

    #[test]
    fn a_non_taxonomic_parent_gets_only_subclassof() {
        let mut child = record("Child");
        child.sub_class_of = vec![Ref {
            iri: "urn:ngm:class:ordinary".into(),
            label: "Ordinary".into(),
        }];
        let ttl = serialise(
            est(),
            &build_graph(est(), &corpus_of(vec![child]), &vocab(), true),
        );
        assert!(!ttl.contains("skos:broader ngm:ordinary"));
    }

    #[test]
    fn an_undeclared_relation_target_becomes_a_skos_concept_stub() {
        let mut r = record("A");
        r.relations.insert(
            "uses",
            vec![Ref {
                iri: "urn:ngm:class:tail-concept".into(),
                label: "Tail Concept".into(),
            }],
        );
        let ttl = serialise(
            est(),
            &build_graph(est(), &corpus_of(vec![r]), &vocab(), true),
        );
        assert!(ttl.contains("ngm:tail-concept a skos:Concept"));
        assert!(ttl.contains("\"Tail Concept\"@en"));
    }

    #[test]
    fn an_is_a_parent_without_a_page_is_declared_an_owl_class_with_a_label() {
        let mut r = record("A");
        r.sub_class_of = vec![Ref {
            iri: "urn:ngm:class:page-less-parent".into(),
            label: "Page Less Parent".into(),
        }];
        let ttl = serialise(
            est(),
            &build_graph(est(), &corpus_of(vec![r]), &vocab(), true),
        );
        assert!(ttl.contains("ngm:page-less-parent a owl:Class"), "{ttl}");
        assert!(ttl.contains("rdfs:label \"Page Less Parent\"@en"), "{ttl}");
    }

    #[test]
    fn an_existential_restriction_needs_both_endpoints_declared() {
        let mut a = record("A");
        a.relations.insert(
            "requires",
            vec![
                Ref {
                    iri: "urn:ngm:class:b".into(),
                    label: "B".into(),
                },
                Ref {
                    iri: "urn:ngm:class:nowhere".into(),
                    label: "Nowhere".into(),
                },
            ],
        );
        let g = build_graph(est(), &corpus_of(vec![a, record("B")]), &vocab(), true);
        let restrictions = g
            .iter()
            .filter(|(_, p, o)| {
                *p == format!("{OWL}someValuesFrom") && matches!(o, Term::Iri(_)) && {
                    let Term::Iri(i) = o else { unreachable!() };
                    i.ends_with("/b")
                }
            })
            .count();
        assert_eq!(restrictions, 1);
        assert_eq!(
            g.iter()
                .filter(|(_, p, _)| *p == format!("{OWL}Restriction"))
                .count(),
            0
        );
    }

    #[test]
    fn requires_and_dependson_are_transitive() {
        let ttl = serialise(
            est(),
            &build_graph(est(), &corpus_of(vec![]), &vocab(), true),
        );
        assert!(ttl.contains("owl:TransitiveProperty"));
        assert!(ttl.contains("rdfs:subPropertyOf vc:dependsOn"));
        let g = build_graph(est(), &corpus_of(vec![]), &vocab(), true);
        assert!(g.iter().any(|(s, p, o)| {
            matches!(s, Subject::Iri(i) if *i == format!("{}requires", vc()))
                && p == format!("{RDFS}subPropertyOf")
                && *o == Term::Iri(format!("{}dependsOn", vc()))
        }));
    }

    /// [`vocab`] plus the ADR-2125 `disjoint-with` registration.
    fn vocab_with_disjointness() -> Vocabulary {
        Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:          { owl: "rdfs:subClassOf" }
  requires:      { owl: "vc:requires", restriction: true }
  disjoint-with: { owl: "owl:disjointWith", status: provisional }
"#,
        )
        .unwrap()
    }

    /// Every `(subject, object)` of an `owl:disjointWith` triple in `g`.
    fn disjoint_pairs(g: &Graph) -> BTreeSet<(String, String)> {
        g.iter()
            .filter(|(_, p, _)| *p == format!("{OWL}disjointWith"))
            .filter_map(|(s, _, o)| match (s, o) {
                (Subject::Iri(s), Term::Iri(o)) => Some((s.clone(), o.clone())),
                _ => None,
            })
            .collect()
    }

    fn disjoint_with(r: &mut crate::ir::model::ClassRecord, targets: &[&str]) {
        r.relations.insert(
            crate::ir::model::DISJOINT_WITH_JSON_KEY,
            targets
                .iter()
                .map(|t| Ref {
                    iri: format!("urn:ngm:class:{t}"),
                    label: (*t).to_owned(),
                })
                .collect(),
        );
    }

    #[test]
    fn disjoint_with_between_declared_classes_is_emitted() {
        let mut a = record("A");
        disjoint_with(&mut a, &["b"]);
        let g = build_graph(
            est(),
            &corpus_of(vec![a, record("B")]),
            &vocab_with_disjointness(),
            true,
        );
        assert_eq!(
            disjoint_pairs(&g),
            BTreeSet::from([(format!("{}a", ngm()), format!("{}b", ngm()))])
        );
        assert!(serialise(est(), &g).contains("owl:disjointWith ngm:b"));
    }

    #[test]
    fn an_unregistered_disjoint_with_key_emits_nothing() {
        let mut a = record("A");
        disjoint_with(&mut a, &["b"]);
        let g = build_graph(est(), &corpus_of(vec![a, record("B")]), &vocab(), true);
        assert!(disjoint_pairs(&g).is_empty());
    }

    #[test]
    fn an_undeclared_disjoint_target_emits_nothing() {
        let mut a = record("A");
        disjoint_with(&mut a, &["nowhere"]);
        let g = build_graph(est(), &corpus_of(vec![a]), &vocab_with_disjointness(), true);
        assert!(disjoint_pairs(&g).is_empty());
    }

    // ── ADR-2124: `defines-as` → owl:equivalentClass ───────────────────────

    fn vocab_with_definitions() -> Vocabulary {
        Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:       { owl: "rdfs:subClassOf" }
  has-part:   { owl: "vc:hasPart", restriction: true }
  produces:   { owl: "vc:produces", emitted: false, status: provisional }
  defines-as: { owl: "owl:equivalentClass", status: provisional }
"#,
        )
        .unwrap()
    }

    fn named(slug: &str) -> crate::ir::model::Conjunct {
        crate::ir::model::Conjunct::Named(Ref {
            iri: format!("urn:ngm:class:{slug}"),
            label: slug.to_owned(),
        })
    }

    fn some(relation: &str, slug: &str) -> crate::ir::model::Conjunct {
        crate::ir::model::Conjunct::Some {
            relation: relation.to_owned(),
            filler: Ref {
                iri: format!("urn:ngm:class:{slug}"),
                label: slug.to_owned(),
            },
        }
    }

    /// The objects of `subject predicate ?o`.
    fn objects(g: &Graph, subject: &Subject, predicate: &str) -> Vec<Term> {
        g.iter()
            .filter(|(s, p, _)| *s == subject && *p == predicate)
            .map(|(_, _, o)| o.clone())
            .collect()
    }

    fn blank(t: &Term) -> Subject {
        match t {
            Term::Blank(b) => Subject::Blank(b.clone()),
            other => panic!("expected a blank node, got {other:?}"),
        }
    }

    /// Walk an RDF list from its head cell.
    fn list_members(g: &Graph, head: &Term) -> Vec<Term> {
        let mut out = Vec::new();
        let mut cell = head.clone();
        while cell != Term::Iri(format!("{RDF}nil")) {
            let node = blank(&cell);
            out.push(objects(g, &node, &format!("{RDF}first")).remove(0));
            cell = objects(g, &node, &format!("{RDF}rest")).remove(0);
        }
        out
    }

    fn defined_corpus(conjuncts: Vec<crate::ir::model::Conjunct>) -> Corpus {
        let mut d = record("Gripping Robot");
        d.defines_as = conjuncts;
        corpus_of(vec![record("Robot"), record("Gripper"), d])
    }

    #[test]
    fn a_definition_is_emitted_as_an_equivalent_intersection() {
        let g = build_graph(
            est(),
            &defined_corpus(vec![named("robot"), some("has-part", "gripper")]),
            &vocab_with_definitions(),
            true,
        );
        let defined = Subject::Iri(format!("{}gripping-robot", ngm()));
        let eq = objects(&g, &defined, &format!("{OWL}equivalentClass"));
        assert_eq!(eq.len(), 1, "{eq:?}");
        let node = blank(&eq[0]);
        assert_eq!(
            objects(&g, &node, &format!("{RDF}type")),
            vec![Term::Iri(format!("{OWL}Class"))]
        );
        let head = objects(&g, &node, &format!("{OWL}intersectionOf")).remove(0);
        let members = list_members(&g, &head);
        assert_eq!(members.len(), 2, "{members:?}");
        assert_eq!(members[0], Term::Iri(format!("{}robot", ngm())));
        let restriction = blank(&members[1]);
        assert_eq!(
            objects(&g, &restriction, &format!("{OWL}onProperty")),
            vec![Term::Iri(format!("{}hasPart", vc()))]
        );
        assert_eq!(
            objects(&g, &restriction, &format!("{OWL}someValuesFrom")),
            vec![Term::Iri(format!("{}gripper", ngm()))]
        );
        assert_eq!(
            objects(&g, &restriction, &format!("{RDF}type")),
            vec![Term::Iri(format!("{OWL}Restriction"))]
        );
        // The definition is not also asserted as a superclass.
        assert_eq!(objects(&g, &defined, &format!("{RDFS}subClassOf")), []);
        let ttl = serialise(est(), &g);
        assert!(ttl.contains("owl:equivalentClass"), "{ttl}");
        assert!(ttl.contains("owl:intersectionOf"), "{ttl}");
    }

    #[test]
    fn a_lone_conjunct_is_the_equivalent_class_itself() {
        let g = build_graph(
            est(),
            &defined_corpus(vec![some("has-part", "gripper")]),
            &vocab_with_definitions(),
            true,
        );
        let defined = Subject::Iri(format!("{}gripping-robot", ngm()));
        let eq = objects(&g, &defined, &format!("{OWL}equivalentClass"));
        assert_eq!(eq.len(), 1);
        let node = blank(&eq[0]);
        assert_eq!(objects(&g, &node, &format!("{OWL}intersectionOf")), []);
        assert_eq!(
            objects(&g, &node, &format!("{OWL}someValuesFrom")),
            vec![Term::Iri(format!("{}gripper", ngm()))]
        );
    }

    #[test]
    fn an_unregistered_defines_as_key_emits_nothing() {
        let g = build_graph(
            est(),
            &defined_corpus(vec![named("robot"), some("has-part", "gripper")]),
            &vocab(),
            true,
        );
        assert!(!serialise(est(), &g).contains("equivalentClass"));
    }

    /// A definition is all or nothing: dropping one conjunct would *weaken*
    /// it and classify more classes than the author meant.
    #[test]
    fn a_definition_with_an_undeclared_or_unusable_term_is_dropped_whole() {
        for conjuncts in [
            vec![named("robot"), some("has-part", "nowhere")],
            vec![named("nowhere"), some("has-part", "gripper")],
            vec![named("robot"), some("produces", "gripper")],
            vec![named("robot"), some("is-a", "gripper")],
            vec![named("robot"), some("undeclared", "gripper")],
        ] {
            let g = build_graph(
                est(),
                &defined_corpus(conjuncts.clone()),
                &vocab_with_definitions(),
                true,
            );
            let ttl = serialise(est(), &g);
            assert!(!ttl.contains("equivalentClass"), "{conjuncts:?}");
            assert!(!ttl.contains("intersectionOf"), "{conjuncts:?}");
        }
    }

    #[test]
    fn an_individual_is_never_defined() {
        let mut d = record("R2");
        d.entity_type = EntityType::Individual;
        d.defines_as = vec![named("robot")];
        let g = build_graph(
            est(),
            &corpus_of(vec![record("Robot"), d]),
            &vocab_with_definitions(),
            true,
        );
        assert!(!serialise(est(), &g).contains("equivalentClass"));
    }

    /// Replaces `no_domain_disjointness_is_emitted` (ADR-2125), which only
    /// checked `AllDisjointClasses` on an empty corpus. Every domain root and
    /// taxonomy category is declared, each is made disjoint with an ordinary
    /// class and vice versa, and not one `owl:disjointWith` may reach them.
    #[test]
    fn domain_roots_never_receive_owl_disjoint_with() {
        let taxonomy = &est().taxonomy;
        let taxonomic: Vec<&str> = taxonomy
            .domains
            .iter()
            .map(|d| d.slug.as_str())
            .chain(taxonomy.categories.iter().map(|c| c.slug.as_str()))
            .collect();
        let mut x = record("X");
        disjoint_with(&mut x, &taxonomic);
        let mut records = vec![x];
        for slug in &taxonomic {
            let mut r = record(slug);
            disjoint_with(&mut r, &["x"]);
            records.push(r);
        }
        let g = build_graph(est(), &corpus_of(records), &vocab_with_disjointness(), true);
        let pairs = disjoint_pairs(&g);
        assert!(pairs.is_empty(), "{pairs:?}");
        assert!(!serialise(est(), &g).contains("AllDisjointClasses"));
    }

    #[test]
    fn private_records_contribute_nothing_when_public_only() {
        let mut private = record("Secret");
        private.public = false;
        let ttl = serialise(
            est(),
            &build_graph(est(), &corpus_of(vec![private]), &vocab(), true),
        );
        assert!(!ttl.contains("ngm:secret "));
    }

    #[test]
    fn float_formatting_always_carries_a_decimal_point() {
        assert_eq!(format_float(0.0), "0.0");
        assert_eq!(format_float(1.0), "1.0");
        assert_eq!(format_float(0.35), "0.35");
    }

    // ── ADR-2128: version IRI and scoped property signatures ─────────────

    /// The object of the ontology header's `owl:versionIRI`, if any.
    fn version_iri_of(g: &Graph) -> Option<String> {
        g.iter().find_map(|(s, p, o)| match (s, o) {
            (Subject::Iri(s), Term::Iri(o))
                if *s == est().iris.ontology_iri && p == format!("{OWL}versionIRI") =>
            {
                Some(o.clone())
            }
            _ => None,
        })
    }

    #[test]
    fn the_header_carries_a_content_addressed_version_iri() {
        let g = build_graph(est(), &linked_pair(), &vocab(), true);
        let iri = version_iri_of(&g).expect("owl:versionIRI is emitted");
        let digest = ontology_digest(est(), &g);
        assert_eq!(iri, format!("{}/{digest}", est().iris.ontology_iri));
        let hex = digest.strip_prefix("sha256-12-").expect("ADR-2023 grammar");
        assert_eq!(hex.len(), 12);
        assert!(hex
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    }

    #[test]
    fn an_identical_rebuild_keeps_the_version_iri() {
        let one = build_graph(est(), &linked_pair(), &vocab(), true);
        let two = build_graph(est(), &linked_pair(), &vocab(), true);
        assert_eq!(version_iri_of(&one), version_iri_of(&two));
        assert_eq!(serialise(est(), &one), serialise(est(), &two));
    }

    #[test]
    fn a_page_change_changes_the_version_iri() {
        let before = build_graph(est(), &linked_pair(), &vocab(), true);
        let mut corpus = linked_pair();
        corpus.records[0].definition = "A changed definition.".into();
        let after = build_graph(est(), &corpus, &vocab(), true);
        assert_ne!(version_iri_of(&before), version_iri_of(&after));
    }

    #[test]
    fn a_vocabulary_only_change_changes_the_version_iri() {
        let corpus = linked_pair();
        let flagged = build_graph(est(), &corpus, &vocab(), true);
        let unflagged = build_graph(est(), &corpus, &vocab_without_restrictions(), true);
        assert_ne!(
            version_iri_of(&flagged),
            version_iri_of(&unflagged),
            "same pages, different vocabulary: a different emitted graph"
        );
    }

    #[test]
    fn the_digest_excludes_the_header_itself() {
        let g = build_graph(est(), &linked_pair(), &vocab(), true);
        let mut without_header = Graph::new();
        for (s, p, o) in g.iter() {
            if *s != Subject::Iri(est().iris.ontology_iri.clone()) {
                without_header.add(s.clone(), p, o.clone());
            }
        }
        assert_eq!(
            ontology_digest(est(), &g),
            ontology_digest(est(), &without_header)
        );
    }

    #[test]
    fn version_info_stays_a_semver_string() {
        let g = build_graph(est(), &corpus_of(vec![]), &vocab(), true);
        let info = g
            .iter()
            .find_map(|(s, p, o)| match (s, o) {
                (Subject::Iri(s), Term::Literal { value, .. })
                    if *s == est().iris.ontology_iri && p == format!("{OWL}versionInfo") =>
                {
                    Some(value.clone())
                }
                _ => None,
            })
            .expect("owl:versionInfo");
        assert_eq!(info.split('.').count(), 3, "{info} is semver");
        assert!(info.split('.').all(|n| n.parse::<u32>().is_ok()));
    }

    #[test]
    fn no_owl_thing_domain_or_range_is_emitted_by_default() {
        let g = build_graph(est(), &linked_pair(), &vocab(), true);
        let thing = Term::Iri(format!("{OWL}Thing"));
        let blanket: Vec<_> = g
            .iter()
            .filter(|(_, p, o)| {
                (*p == format!("{RDFS}domain") || *p == format!("{RDFS}range")) && **o == thing
            })
            .collect();
        assert!(blanket.is_empty(), "unexpected: {blanket:?}");
        assert!(!serialise(est(), &g).contains("owl:Thing"));
        // Every vc: object property is now unsigned; `hasMaturity`'s range
        // (`ngm:MaturityLevel`) is a real scope and stays.
        let signed: BTreeSet<String> = g
            .iter()
            .filter(|(_, p, _)| *p == format!("{RDFS}domain") || *p == format!("{RDFS}range"))
            .filter_map(|(s, _, _)| match s {
                Subject::Iri(i) => Some(i.clone()),
                Subject::Blank(_) => None,
            })
            .collect();
        assert_eq!(signed, BTreeSet::from([format!("{}hasMaturity", vc())]));
    }

    #[test]
    fn a_declared_domain_and_range_emit_scoped_signatures() {
        let vocab = Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:     { owl: "rdfs:subClassOf" }
  requires: { owl: "vc:requires", domain: a, range: b }
  has-part: { owl: "vc:hasPart", domain: owl:Thing }
"#,
        )
        .unwrap();
        let g = build_graph(est(), &linked_pair(), &vocab, true);
        let has = |s: &str, p: &str, o: &str| {
            g.iter().any(|(subj, pred, obj)| {
                *subj == Subject::Iri(s.to_owned()) && pred == p && *obj == Term::Iri(o.to_owned())
            })
        };
        let requires = format!("{}requires", vc());
        assert!(has(
            &requires,
            &format!("{RDFS}domain"),
            &format!("{}a", ngm())
        ));
        assert!(has(
            &requires,
            &format!("{RDFS}range"),
            &format!("{}b", ngm())
        ));
        let has_part = format!("{}hasPart", vc());
        assert!(
            !g.iter()
                .any(|(s, p, _)| *s == Subject::Iri(has_part.clone())
                    && (p == format!("{RDFS}domain") || p == format!("{RDFS}range"))),
            "owl:Thing is the absence of a signature, not one"
        );
        assert_ne!(
            version_iri_of(&g),
            version_iri_of(&build_graph(est(), &linked_pair(), &self::vocab(), true)),
            "declaring a signature is a vocabulary change the version IRI sees"
        );
    }

    /// Defect: a signature on an emitted relation outside the fourteen
    /// hard-coded `vc:` properties was accepted by the vocabulary and then
    /// silently dropped. Every emitted relation that declares one emits it;
    /// an unemitted relation emits nothing.
    #[test]
    fn a_signature_on_any_emitted_relation_is_emitted() {
        let vocab = Vocabulary::from_yaml_str(
            r#"
version: 1
namespace: "urn:ngm:class:"
relations:
  is-a:    { owl: "rdfs:subClassOf" }
  governs: { owl: "vc:governs", domain: a, range: b }
  ext:     { owl: "https://example.org/onto#ext", range: b }
  drafts:  { owl: "vc:drafts", emitted: false, status: provisional, domain: a }
"#,
        )
        .unwrap();
        let g = build_graph(est(), &linked_pair(), &vocab, true);
        let signature = |s: &str| -> BTreeSet<(String, Term)> {
            g.iter()
                .filter(|(subj, p, _)| {
                    **subj == Subject::Iri(s.to_owned())
                        && (*p == format!("{RDFS}domain") || *p == format!("{RDFS}range"))
                })
                .map(|(_, p, o)| (p.to_owned(), o.clone()))
                .collect()
        };
        assert_eq!(
            signature(&format!("{}governs", vc())),
            BTreeSet::from([
                (format!("{RDFS}domain"), Term::Iri(format!("{}a", ngm()))),
                (format!("{RDFS}range"), Term::Iri(format!("{}b", ngm()))),
            ])
        );
        assert_eq!(
            signature("https://example.org/onto#ext"),
            BTreeSet::from([(format!("{RDFS}range"), Term::Iri(format!("{}b", ngm())))])
        );
        assert!(
            signature(&format!("{}drafts", vc())).is_empty(),
            "not emitted"
        );
    }

    #[test]
    fn serialisation_is_deterministic() {
        let corpus = corpus_of(vec![record("B"), record("A")]);
        let one = serialise(est(), &build_graph(est(), &corpus, &vocab(), true));
        let two = serialise(est(), &build_graph(est(), &corpus, &vocab(), true));
        assert_eq!(one, two);
    }
}
