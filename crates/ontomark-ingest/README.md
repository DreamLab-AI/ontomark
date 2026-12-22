# ontomark-ingest

Assisted ingest for Ontomark: a pure, host-driven `plan`/`accept` contract
that turns a model's proposed names and values into evidence-bearing, guarded
Markdown patch candidates. Specified by
[ADR-OM-003](../../docs/adr/ADR-OM-003-native-assisted-ingest.md).

No model is called from here and no I/O happens. A host (the Obsidian
plugin, Loom or another caller) owns transport, credentials and the user's
confirmation; this crate owns everything deterministic in between.

```mermaid
sequenceDiagram
    participant H as Host (plugin, Loom, or another caller)
    participant I as ontomark-ingest
    participant M as Model (host-supplied)
    participant P as ontomark-parse

    H->>I: plan(note, profile, model)
    I-->>H: ModelRequest {instructions, keys, chunks, schema, digest}
    H->>M: request as JSON
    M-->>H: ModelResponse[] {key, name or literal, evidence quote}
    H->>I: accept(note, request, responses)
    Note over I: digest check · locate evidence · ground names<br/>(exact → lexical tiers → suggestions) · XSD checks · kind guard
    I->>P: Patch::new(digest).set(key, value) then apply once to prove it
    P-->>I: Applied (discarded) or PatchError
    I-->>H: Candidates {patch?, accepted[], withheld[reason], diagnostics[]}
    H->>H: show diff preview · on confirm apply patch · undo stays available
```

```rust
use ontomark_ingest::{Ingest, ModelResponse, Options, ProposedAssertion};
use ontomark_model::{DeclarativeProfile, DocId, Model, ProfileSpec};
use ontomark_parse::Document;

let spec: ProfileSpec = serde_json::from_value(serde_json::json!({
    "id": "demo/1",
    "kinds": { "Class": "class" },
    "predicates": { "is-a": { "iri": "rdfs:subClassOf", "form": "sub_class_of" } }
})).unwrap();
let profile = DeclarativeProfile::new(spec).unwrap();

let graph = Document::parse("---\ntype: Class\niri: urn:x:Graph\n---\n");
let kg = Document::parse("---\ntype: Class\niri: urn:x:KG\n---\nA knowledge graph is a graph.\n");
let model = Model::build(&profile, [
    (DocId::new("Graph.md"), &graph),
    (DocId::new("Knowledge graph.md"), &kg),
]);

let ingest = Ingest::new(&profile, &model, Options::default());
let request = ingest.plan(&DocId::new("Knowledge graph.md"), &kg).unwrap();

// The host's model answers with names and verbatim evidence, never identifiers.
let response = ModelResponse::new(0, vec![ProposedAssertion::new("is-a", "graph", "is a graph")]);
let out = ingest.accept(&kg, &request, &[response]).unwrap();
assert_eq!(out.accepted[0].written, "[[Graph]]");
let patched = kg.apply(out.patch.as_ref().unwrap()).unwrap();
assert!(patched.document.source().contains("is-a:\n- '[[Graph]]'\n"));
```

## Evidence from outside the vault (0.2)

`Ingest::plan_source` and `Ingest::accept_source` take a target note and an
external `SourceText` (an id plus text whose version is its SHA-256). Chunks
and quotes come from the source; the patch lands on the target, bound to its
digest; every `EvidenceSpan` carries `source`, and `Candidates::counts` says
how many values each grounding tier decided and why others were withheld.
Note-only ingest serialises exactly as in 0.1.

Below `SharedLabel`, the fuzzy grounding tiers never alias two names whose
numeric tokens differ (`ISO 9001`/`ISO 14001`, `Llama 3.1 8B`/`70B`,
`Web 2.0`/`3.0`, `IEEE 802.11`/`802.3`).

0.2 marks the wire and API types `#[non_exhaustive]`; build
`ModelResponse` and `ProposedAssertion` with `new`, and set `Options` fields
on `Options::default()`.


## What `plan` produces

A `ModelRequest` is plain, serialisable data:

- `instructions`: the prompt contract, carried as a versioned data file
  ([`prompts/facts-v1.md`](prompts/facts-v1.md)), not code;
- `keys`: the frontmatter keys the model may fill, derived from the profile's
  declared predicates, each with its predicate IRI, form, value kind (`name`
  or `literal` with datatype) and the values already present;
- `chunks`: the note body cut at headings, merged below `min_chunk_chars`
  and split above `max_chunk_chars`, each the exact byte slice of its span;
- `response_schema`: the JSON schema one `ModelResponse` must satisfy;
- `note.digest`: the source digest everything is bound to.

## What `accept` guarantees

- **Stale revisions are refused.** If the note changed since `plan`, the
  result is `IngestError::StaleRevision`, not a patch against the wrong bytes.
- **Only `plan`'s own request is accepted.** Keys, chunks and the note
  reference are recomputed from the note and must equal the request
  (`IngestError::RequestMismatch`), so a request altered by the host cannot
  name a key the profile does not grant or a span outside the note.
- **Names are grounded, never trusted.** Following SPIRES, the model gives
  names; the core resolves them against the vault's labels, aliases and note
  names, then the lexical tiers adapted from OntoCast's merge guards (exact,
  shared label, initials, label Jaccard, sequence ratio, token Jaccard). The
  strongest tier wins; a tie is `Ambiguous`; a name that differs from an
  entity's only by a conflicting initial (`Company S` against `Company T`) is
  an `InitialsConflict`; anything else is `Ungrounded` with Jaro-Winkler
  suggestions for the host to re-prompt with.
- **Every accepted value has evidence.** The model's quote is located in the
  chunk (exactly, then whitespace-collapsed, then ASCII case-insensitively)
  and reported as a byte span and a UTF-16 span, and it has to mention the
  value: the proposed name or a name of the grounded entity, or the literal
  as proposed or as written (`EvidenceDoesNotMention` otherwise). No quote,
  no value; a one-letter quote licenses nothing.
- **The link written resolves back to the entity.** The bare note name is
  used when it resolves to the grounded entity alone, else the vault path
  (`[[a/Twin]]`); if neither does, the value is `Unlinkable`. Candidates are
  keyed by IRI, so two entities sharing a note name never merge and a re-run
  finds the link already present.
- **Deterministic checks guard the write.** Literals are checked against
  their XSD datatype after trimming, unquoting and removing thousands
  separators, only where every comma groups three digits so `3,5` is refused
  rather than read as `35` (each repair is a diagnostic). A grounded entity
  must have the kind the predicate form needs. Self-references, values
  already present, a differing single value on a data key, and several
  differing values proposed for one single-valued key (`CompetingValues`)
  are withheld with the reason. A key present with no value counts as absent.
- **One patch, already proven.** Accepted values become one
  `ontomark_parse::Patch` bound to the digest, keys in profile order,
  existing lists extended rather than replaced. The patch is applied once in
  memory to prove it before it is returned. Applying it a second time is
  refused by the parser's own digest guard.
- **Confidence starts low.** Every candidate carries `confidence: 0.5` and
  `method: "inferred"`, the retired RDF-to-Logseq adapter's starting
  provenance. Only a reviewer raises them.

## Scope of this slice

Facts only, against the vocabulary the vault already has: no new classes or
properties are proposed. A second model pass (the critic), ontology growth,
numeric and unit repair and long-document preprocessing are deferred in
ADR-OM-003, not rejected.

## Portability

No filesystem, clock, network or threads. Builds for
`wasm32-unknown-unknown` unchanged; CI compiles it for that target. Native and
WASM parity of `Candidates` is a byte-equality property over recorded
`ModelResponse` fixtures.

## Attribution

Methods are adapted from [OntoCast](https://github.com/growgraph/ontocast)
(growgraph, Apache-2.0, reviewed at `abb8d7b8d6db1a765d4f091a7423937c2cbc5d78`)
and from SPIRES (Caufield et al., *Bioinformatics* 2024; OntoGPT,
BSD-3-Clause). No upstream code is copied; see [NOTICE](NOTICE) and the
workspace [UPSTREAMS](../../docs/UPSTREAMS.md). Dependencies: `strsim` (MIT)
and `unicode-normalization` (MIT OR Apache-2.0).

## Licence

MIT OR Apache-2.0.

## Jev option (hooks)

`Ingest::accept_judged`, `Ingest::select_responses` and
`Ingest::suggest_fields` take an optional host-supplied judge, selector or
suggester ([`FactJudge`], [`CandidateSelector`], [`FieldSuggester`]). Their
defaults ([`NoJudge`], [`NoSelector`], [`NoSuggester`]) are always
unavailable, so a call with a default returns what the call without a hook
returns. This crate still performs no I/O: the typed-decision client lives in
[`ontomark-jev`](../ontomark-jev), off by default. Hooks can only withhold or
narrow what `accept` would have produced, or propose a field for review; every
existing check runs after them. Proposed research candidates; no measured
uplift.
