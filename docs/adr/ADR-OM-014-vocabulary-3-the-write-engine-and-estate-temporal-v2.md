---
id: ADR-OM-014
title: Vocabulary 3 behind a version switch, one validated write path for the CLI, and estate-temporal-v2
date: 2026-11-25
decision_status: accepted
implementation_status: partial
activation_status: staged
supersedes: []
superseded_by: []
amends: [ADR-OM-012]
verified_commit: 834cd6b314ad4c2f2488d0a74dfcd08ee7c9d380
verified_paths: [crates/ontomark-compile/src/input/vocabulary.rs, crates/ontomark-compile/src/input/time.rs, crates/ontomark-compile/src/input/principal.rs, crates/ontomark-compile/src/input/okf.rs, crates/ontomark-compile/src/check/v3, crates/ontomark-compile/src/check/validate.rs, crates/ontomark-compile/src/build/attribution.rs, crates/ontomark-compile/src/build/turtle.rs, crates/ontomark-compile/src/build/okf.rs, crates/ontomark-compile/src/build/page_api.rs, crates/ontomark-compile/src/build/redact.rs, crates/ontomark-compile/src/build/mod.rs, crates/ontomark-compile/src/ir/model.rs, crates/ontomark-compile/src/migrate, crates/ontomark-write, crates/ontomark-cli/src/main.rs, crates/ontomark-cli/src/memory_cmd.rs, crates/ontomark-cli/tests/vocab_v3.rs, crates/ontomark-cli/tests/vocab-v3-vault, crates/ontomark-cli/tests/conformance.rs, crates/ontomark-wasm/Cargo.toml, conformance/fixtures/estate-small.golden, conformance/temporal/vectors-v3.json, conformance/temporal/fixture-v3.ttl, conformance/temporal/README.md, crates/ontomark-reason/tests/temporal_contract.rs, NOTICE]
owner: jjohare
review_trigger: the owner tags 0.10.0 or a consumer pins it; the Obsidian plugin is wired to ontomark-write; a vault other than visionGraph adopts vocabulary 3; VisionClaw vendors vectors-v3.json; memory-ontology changes a term or IRI used here after v0.4.0
repo: ontomark
evidence_class: source+test
acceptance_boundary: implemented on release/v3 and tagged v0.10.0 (the pin of visionGraph, ontomark-obsidian and agentbox), verified at cda3c5f with manifests at 0.16.0 (0.16.0 adds the `al` alias key to the scaffold index; 0.15.0 moves the `temporal:` terms to memory-ontology's w3id namespace and the contract to estate-temporal-v3, see the amendment of 2026-12-04; 0.11.0 adds owl:Class declarations for page-less is-a parents, 0.12.0 the DEPENDENCY_CYCLE conflict, 0.13.0 withdraws data/ontology-dl.ttl; 0.14.0 adds the optional `working_private_store` vocabulary key, which lifts PRIVATE_UNSUPPORTED under `git`); visionGraph runs vocabulary 3; the Obsidian plugin is not wired to the write engine
---

# ADR-OM-014 — Vocabulary 3 behind a version switch, one validated write path for the CLI, and estate-temporal-v2

## Context

visionGraph's design records ADR-VG-010 to ADR-VG-013 define a third vocabulary
for its two vaults. The new vocabulary adds:

- authored valid time and supersession on pages;
- typed sources;
- stamps that name a principal key and the instrument it directed;
- shared working memory with visibility and a review lifecycle.

The estate settled them as one specification, with rulings B1 to B13 and later
amendments, in a locked plan of 2026-11-25. In the same pass the estate moved
its temporal contract from `estate-temporal-v1` to v2, with closure records
replacing bare end dates. VisionClaw ADR-2219 and VisionFlow ADR-2022 record
that move for their side. This record covers ontomark's part: the decisions the
code at 32b3aac takes. A plan or report is cited only where the code bears it out.

The forces:

- **Every published visionGraph build and every consumer runs vocabulary 1 or
  2 today.** A release that changes their output without an opt-in would move
  the published corpus and its corpus history (VisionFlow ADR-2022) by accident.
- **Certification had a hazard.** It counted only `human:` stamps (ADR-OM-012).
  The migration rewrites those stamps to `did:nostr:` keys. If certification
  stayed as it was, the one certified page (*Fungible Token*) would have
  reverted to `pending`, and ingest would have stopped protecting its keys.
- **The swarm keys are filed under the operator's principal in the roster.**
  A naive principal lookup would therefore let a swarm's stamp count as a
  person's review. The final review found exactly this, and it was fixed
  before merge.
- **Writes were scattered.** Before this release `edit` re-serialised
  frontmatter and validated nothing. `create` and `apply` validated in their
  own preparation, but without the other vault or the roster, and each wrote
  files its own way. None of these writes stamped who wrote, and v3's review
  lifecycle needs both stamping and full validation.
- **memory-ontology (eljeffeg, CC BY 4.0) already names the two clocks.** The
  operator chose to use its IRIs where the meaning is the same.

## Decision

Vocabulary 3 is opt-in per vault through `ontology/vocabulary.yaml`'s
`version`. Below 3 the tool's validate, build, conflicts and repair output is
what 0.9.0 produced, except for three changes named under Consequences. At 3 or
above, ontomark enforces ADR-VG-010 to ADR-VG-013 as ruled:

- the stamp grammar, with humanness taken from the roster principal's own key;
- supersession that closes one named clock per reason;
- typed sources;
- working-page visibility.

It emits the new facts with memory-ontology's time terms. Migration m0002
rewrites a vocabulary 2 vault to version 3 losslessly, or refuses. The CLI's
page writes (`edit`, `create`, `apply` and the new `memory` verbs) go through
one engine, `ontomark-write`. Under vocabulary 3 that engine validates every
write and stamps working-page writes. ontomark carries estate-temporal-v2 as
its executable contract, and keeps v1 byte-identical until its last consumer
leaves.

### 1. The version switch

- `Vocabulary::is_v3` (`input/vocabulary.rs:573`, `V3 = 3` at `:374`) is the
  only switch. Every v3 rule, emission and roster read checks it. Under version
  2 the roster is not read for rules, certification or emission.
- The v3 knowledge keys (`valid-from`, `valid-to`, `supersedes`,
  `superseded-by`, `statements`) are known keys only under version 3. Below
  that they remain `UNKNOWN_KEY`.
- Guard: the estate-small golden (`conformance/fixtures/estate-small.golden`, a
  vocabulary 1 fixture) is checked by
  `conformance.rs::build_retains_legacy_bytes_except_versioned_provenance_additions`
  and `verbs_print_the_same_bytes_and_exit_codes`. The fixture and the test are
  unchanged since 59e3099 and pass at 32b3aac. (0.16.0, 2026-12-18: the test
  also strips the scaffold index's additive `al` alias key before comparing;
  the fixture is unchanged.) `vocab_v3.rs` has two tests:
  `the_fixture_vault_exercises_every_v3_code` asserts the 43 v3 codes fire, and
  `the_same_vault_under_version_2_reports_none_of_them` asserts that no v3 code
  except `INVALID_STAMP` fires under version 2. It allows `INVALID_STAMP` but
  does not require it.

### 2. Stamps and the roster rule

- Under version 3 the `by` of a stamp (`generated`, `verified[]`,
  `contributors[]`, and entries of `supersedes` and `statements`) is
  `did:nostr:` followed by 64 lowercase hex characters. `Actor::Did` parses it
  (`input/okf.rs`).
- A `human:` value in `by` is an `INVALID_STAMP` error that names the migration
  (`check/v3/stamps.rs:225-235`). `via` names an `agent:` or `process:`
  instrument.
- `npub` and hex convert losslessly through `bech32`, pinned `=0.11.1`
  (`input/principal.rs`).
- Codes: `INVALID_STAMP` (a warning under version 2, an error under version 3),
  `NON_CANONICAL_PRINCIPAL` (warning), `VERIFIED_NOT_HUMAN` (error) and
  `VERIFIED_PRINCIPAL_UNKNOWN` (warning).
- **Roster rule.** `Roster::resolve_principal` (`build/attribution.rs:219`) is
  the one place a key's kind is decided:
  - A registry principal's own keys (its canonical `did`, or one listed under
    `also`) carry the principal's `kind`.
  - A generator entry gives only the canonical DID it acts for. Its kind is its
    own stated `kind`, so a swarm, generator or process key filed under a human
    is never human.
- The roster rule feeds `VERIFIED_NOT_HUMAN`, certification (`is_human_actor`,
  `is_human_by`, `:247` and `:294`), ingest's key list (`human_dids`, `:264`)
  and the write engine's approver check. m0002 builds its own list of human
  keys from the roster file. It is consistent with the rule but separate code.
- Certification under version 3 therefore counts a `verified` stamp by such a
  key as human, and counts nothing else: the old `human:<npub or label>`
  spelling does not certify (it is an `INVALID_STAMP` error), with a roster or
  without one. Under version 2 the `human:` prefix rule is as released. This
  amends ADR-OM-012 Decision 1; that record carries the note and the details.

### 3. Supersession and the two clocks

- `input/time.rs::clocks_closed` (`:74`) is the only reason-to-clock function
  (ruling B1):
  - `world-changed` closes valid time, and the superseded page carries
    `valid-to`;
  - `corrected` and `withdrawn` close recorded time, so every withdrawal closes
    a clock;
  - `merged` and `renamed` are identity curation and close neither.
- `check/v3/temporal.rs` enforces the rest:
  - strict `YYYY-MM-DDTHH:MM:SSZ` times;
  - `valid-to` only with a closing status;
  - `deprecated` needs a successor or its own withdrawal entry;
  - no supersession cycles;
  - no live relation to a deprecated page;
  - closed `statements` absent from the live list.
- Known gaps in `temporal.rs`:
  - A `world-changed` entry whose target has no `valid-to` is only a warning
    (`SUPERSESSION_CLOCK`).
  - Cycles and superseded targets are reported by `validate`, not by
    `conflicts`.

### 4. Typed sources and `BRIEF_AS_EVIDENCE`

- Under version 3 a `sources` entry may carry `rel` (one of `origin`,
  `episode`, `evidence`, `derived-from`, `standard` or `reference`), `at` and
  `locator`. Fields the type does not model are preserved
  (`input/okf.rs`, `Source`).
- The four resolving rels need a `resource` that resolves. A wikilink and a
  page `urn:visionflow:page:` id get the same checks (`DANGLING_SOURCE` is an
  error when both vaults are loaded).
- A journal is a page for this purpose. The sibling index holds journals, so
  one resolves by its `page_resource` urn and by wikilink (`[[2026-11-25]]`,
  or `journals/2026-11-25`), for every `rel`. ADR-VG-010 section 5 has one
  target-type rule, which is the Brief rule below, so a journal may be the
  `origin`, `evidence` or any other `rel` of a source; a Proposal's `origin` is
  the motivating case. The locator checks apply to `Episode` ledgers only and
  `EVIDENCE_NOT_APPROVED` to memory kinds, so a journal gets neither.
- A journal is never public. Under version 3 the staged copy of a public page
  drops a whole `sources` entry (its `id`, `rel`, `at` and `locator` as well as
  the `resource`) when the target is private or names no page the build can
  see, and removes that `id` from every `statements[].sources` list (the list
  goes when it empties). `ontology.ttl`, the page API, `history.ttl` and the context omit it
  (`build/redact.rs`, `PrivateLinks::source_withheld`;
  `v3_sources.rs::a_public_page_citing_a_journal_publishes_none_of_it`).
- `BRIEF_AS_EVIDENCE` is an error for `rel: evidence` or `origin` pointing at a
  `Brief` (`check/v3/sources.rs:196-200`): a brief summarises evidence and is
  not itself evidence.
- Pins are ontomark's own `sha256-v1:` page digest, the value `review-binding`
  prints. A stale `derived-from` pin is a warning, and so is an Episode without
  `rel: origin` (`MISSING_ORIGIN`, until the migration lists no unmatched
  ledgers).

### 5. Visibility

- `check/v3/state.rs::is_public_under` (`:89`) is the publish test:
  - under version 3, a working page is public only when it says
    `visibility: public`;
  - knowledge pages, and every page under version 2, are public by
    `public: true`.
- The publisher, redaction, SHACL, the link graph, migration planning and the
  projection all call it.
- `visibility: private` is an error (`PRIVATE_UNSUPPORTED`) unless the
  vocabulary declares `working_private_store: git` (ADR-VG-012 §5 as amended
  2026-12-01; 0.14.0). Under `git`, `private` is accepted and is the default for
  created and adopted pages and the dispute rule's missing-key case, and `shared`
  draws the warning `SHARED_IN_PRIVATE_STORE`. `pod` is declared but not yet
  available, so `private` stays refused under it.
- Under version 3 a working page must carry `page_resource`, `visibility` and
  `generated`, unless the vocabulary names other required keys. Journals are
  included.

### 6. Emission under version 3

The terms emitted:

- **`data/ontology.ttl`:**
  - a page's authored start and end as memory-ontology's `temporal:validFrom`
    and `temporal:validUntil` (`http://nova.dev/temporal#`,
    `xsd:dateTimeStamp`; `build/turtle.rs:45`, `:865-933`);
  - `owl:deprecated`, `dcterms:isReplacedBy`, and `prov:wasRevisionOf` with the
    reason as an `owl:Axiom` annotation;
  - `prov:wasAttributedTo` for the principal;
  - `prov:actedOnBehalfOf` from each instrument the roster resolves to its
    principal;
  - sources by rel (`prov:wasDerivedFrom`, `prov:hadPrimarySource`,
    `dcterms:source`).
- **The reasoner and certificate input:** a deprecated class and its axioms
  leave it (`build/mod.rs:822`).
- **`data/history.ttl`:** closed statements are written here as non-asserting
  `rdf:Statement` records, never into the ontology the reasoner reads
  (`build/mod.rs:936-948`, `build/turtle.rs:1104`). The file is always written
  under version 3, as a prologue only when no page has a closed statement.
- **`context/v4.jsonld` and `ns/v4.jsonld`:** *(amended 2026-12-04: these are no longer built; the context is `context/v5.jsonld` and `ns/v5.jsonld`, see "Amendment" below)* written under version 3 only
  (`build/okf.rs:203`, `build/mod.rs:1019-1025`). They map the `api/v3/pages`
  keys `validFrom`, `validUntil`, `recallable`, `sources` and `provenance.via`.
  For a version 2 vocabulary, contexts v1 to v3 keep their bytes.

*(Amended 2026-12-04: the clock concepts are `temporal:ValidTime` and `temporal:RecordedTime`, and conformance to memory-ontology's shapes is now claimed for the contract's data; see "Amendment" below.)* The two clock concepts `memory:ValidTime` and `memory:RecordedTime` are not
emitted by the compiler. They appear by IRI only in the temporal contract
(§9). `NOTICE` credits the memory-ontology terms under CC BY 4.0 and states
that no text or axioms are copied. No conformance to memory-ontology's shapes is
claimed: its records reify with RDF 1.2 `rdf:reifies`, and none of ontomark's
output does.

### 7. Migration m0002-vocabulary-v3

`ontomark migrate` now has two migrations, m0001 and m0002, in that order
(`migrate/mod.rs:175`). m0002 (`migrate/m0002/`):

- **Dry run first.** `migrate plan` writes nothing to the vault. It reports a
  classified diff and lists what it would not migrate. m0002 is
  `Kind::Semantic`, so `migrate apply` needs `--accept-semantic`.
- **Lossless.** Every page edit is a guarded `ontomark-parse` patch. Unnamed
  keys, unknown keys and key order are kept, and the body is never touched. The
  vocabulary and roster are edited as text, with comments kept. Both are
  planned, journalled and rolled back like pages.
- **Idempotent.** A migrated page transforms to `Unchanged`.
- **Refuses on an invalid result.** The plan validates the whole migrated tree
  under the migrated vocabulary and roster, and refuses on any error
  (`migrate/plan.rs:632`, `:708`). A page it cannot derive is refused with the
  reason and left alone; it never guesses.
- **Supersessions input.** The list of merged losers comes from
  `ontology/m0002-supersessions.yaml`, or from the file named by
  `ONTOMARK_M0002_SUPERSESSIONS`. That file must lie outside the repository,
  and when the variable is set the in-tree file is neither read nor listed.
  Its SHA-256 is bound into the plan, and `apply` refuses a different or
  missing input (`migrate/apply.rs:140-146`).
- A `verified` entry keeps its absent review binding: m0002 rewrites its `by`
  and adds no digest.

### 8. The write engine

- `crates/ontomark-write` is a new, publishable crate (0.1.0). Its core does no
  I/O, reads no clock and draws no randomness, and it builds for `wasm32` with
  `--no-default-features`.
- Under vocabulary 3 a write goes through these steps:
  1. refuse engine-owned keys and illegal transitions;
  2. build the new text through a lossless patch;
  3. on working pages only, stamp `contributors` (one entry per write) and the
     clocks;
  4. validate before and after with siblings and roster;
  5. refuse any error the page did not already carry.
  A knowledge-page `patch` under vocabulary 3 is therefore validated, and
  `generated` and `page_resource` cannot be changed once present, but it is not
  stamped. The gate in `ops/patch.rs:237-242` is keyed on `is_v3()` alone. The
  method's doc comment (`ops/patch.rs:95-101`) still says a knowledge page gets
  "no new validation". The code wins; the comment is stale.
- `Plan::commit` writes through a root-confined `FsStore`. Each file is written
  atomically; a plan is ordered, not crash-atomic.
- **CLI.** `edit` takes its bytes from the engine (`main.rs`, `Command::Edit`),
  and under version 3 a working-page edit needs `--by` or `ONTOMARK_PRINCIPAL`.
  `create` and `apply` keep their own preparation, validation
  (`prepare_with`, now given the other vault and the roster under version 3)
  and errors. Only their final write is committed through the engine's store
  (`memory_cmd.rs:422`, `:446`); they are not stamped. The
  `memory` verbs (`create`, `adopt`, `approve`, `reject`, `confirm`,
  `send-back`, `withdraw`, `archive`, `dispute`, `complete`, `resource`) call
  the engine directly.
- **Version 2.** `patch` is a lossless pass-through: no stamps and no new
  validation. Every other operation is refused with `VOCABULARY_V2`.
- **Not routed, on purpose:**
  - `migrate apply` and `rollback` have their own journal, digest guard and
    rollback. Wrapping them would duplicate that recovery path.
  - `repair bodies` and `repair fences` rewrite bodies in place under their own
    report.
  - `ingest` writes a proposal bundle under `.ontomark/ingest/`, outside the
    vaults, never a page.
- **The Obsidian plugin is not wired to it.** `ontomark-wasm` does not depend
  on `ontomark-write` (`crates/ontomark-wasm/Cargo.toml`). Editor writes
  therefore still bypass the engine's stamps and validation.

### 9. estate-temporal-v2 in `conformance/temporal/`

*(Amended 2026-12-04: the contract is now `estate-temporal-v3`, the same rule and vectors with the memory-ontology binding, in `vectors-v3.json`; `vectors.json` and `vectors-v2.json` are deleted. The terms below are v2's and are kept as the record of what was decided on 2026-11-25.)*

`vectors-v2.json` holds 17 versions, 12 closures and 41 cases; its first 9 cases
and 3 versions are v1's, verbatim. The README defines:

- **Versions**: a version never carries an end. It has `temporal:validFrom`,
  and `temporal:recordedFrom` as its recorded time.
- **Closure records**: `dl:Closure`, `dl:closesVersion`, and `dl:closes` with
  one or both of `memory:ValidTime` and `memory:RecordedTime`. A closure
  carries `dl:validUntil` if and only if it closes valid time, and its own
  `prov:generatedAtTime`. A closure is never closed.
- **The state rule**: a version is in `state(t, r)` if and only if all four
  clauses hold. A recorded-time closure applies once recorded; a valid-time
  closure applies once recorded and once its end has passed. The effective end
  is the minimum.

`v1` (`vectors.json`, `estate-temporal-v1`) is kept byte for byte and marked
superseded, because VisionClaw still pins it. Both pins are checked against the
files and against the README by `temporal_contract.rs::pins_match_files_and_readme`:

```
334425f34523d63224fff92cde1c4268c18cdb989b479c731d271516c905a873  vectors-v2.json
6973aeef35e538412375dd6e4a9d9539f12f88fa7513d237371098da3bc46f75  vectors.json
```

Negative tests show the evaluator can fail (`the_check_can_fail`,
`the_added_vectors_kill_the_wrong_readings`).

## Consequences

**Easier.**

- A vault opts in by changing one number, and the migration that gets it there
  can be planned, reviewed, applied and rolled back.
- Who is answerable is a key, not a spelling. Certification, validation, ingest
  and approval all take humanness from one function.
- The CLI's page writes are lossless, stamped and validated in one place.

**v2-visible changes (the exceptions to §1).** Each is deliberate:

- `INVALID_STAMP` is a new warning for a `generated` or `verified` value that
  0.9.0 silently dropped. visionGraph has none.
- `edit` output is lossless instead of re-serialised: comments, odd YAML styles
  and key order now survive.
- `edit`, `create` and `apply` refuse to write through an in-vault symlink,
  which 0.9.0's `edit` followed.

**Harder or foreclosed.**

- Under version 3 the legacy `human:` spelling, `visibility: private` (in a
  vault with no git private store) and a dangling source are errors, so a vault
  cannot carry them through.
- `ClassRecord` gains `v3: Option<Box<V3Facts>>`: a struct-literal consumer must
  add it.
- Under version 3 every published page's `provenance.wasAttributedTo` becomes
  the principal, not the instrument's DID. A consumer keyed on swarm DIDs must
  read `via` or `prov:actedOnBehalfOf`.

**Known limits at 32b3aac.**

- The plugin is not wired to `ontomark-write` (§8).
- `create::write`, `apply::write` and `edit::apply`'s rendered output remain
  public and unused by the CLI.
- `Engine::patch`'s doc comment misdescribes knowledge-page validation under
  vocabulary 3 (§8).
- The CLI depends on `ontomark-write`, so publishing the CLI to crates.io
  needs `ontomark-write` 0.1.0 published first, after `ontomark-compile` 0.10.0.
- A `repair` of a working memory page bypasses `contributors` and
  `content-updated`.
- Who writes is asserted, not proved. With no roster, anyone may approve.
- Ingest's vocabulary 3 inputs (`human_dids`, `legacy_human_prefix`) are set
  only by the CLI. A host that embeds `ontomark-ingest` or the WASM engine and
  does not pass them keeps the vocabulary 2 rule (ADR-OM-012 re-verification).
  Every entry point that takes no vocabulary keeps the prefix rule too:
  `Certification::from_verified`, `for_page`, `for_page_with`,
  `OkfBlock::is_human_verified` and `is_human_verified_with` (the readings
  VisionClaw's oracle called, which is why the vocabulary-aware `_under` forms
  exist), parse's `assess`, ingest's `Certification::of`, `of_with` and
  `is_human_actor(&str)`, the WASM `review_binding` counts and
  `input/promotion.rs`. No non-test caller on a version 3 path uses one.
- The source IRIs differ between surfaces: `context/v4.jsonld` maps `sources`
  to `vc:source*`, while `ontology.ttl` uses `dcterms:source`,
  `prov:wasDerivedFrom` and `prov:hadPrimarySource`.
- `via` has no SHACL shape.
- Revalidation intervals (ruling B10) are implemented nowhere. Per-type status
  sets are built-in defaults unless the vocabulary states them.
- m0002 is estate-specific. It hard-codes the canonical principal
  (`CANONICAL_PRINCIPAL`), and reads its context at fixed visionGraph paths
  before the layout check (ADR-OM-011 re-verification).
- Episode `merged` and `renamed` curation is not offered by the engine.
- *(Resolved 2026-12-04: v1 and v2 are deleted once VisionClaw vendors `vectors-v3.json`; see "Amendment".)* VisionClaw's adoption of estate-temporal-v2 is pending, so `vectors.json`
  cannot yet be deleted.

**Revisit if:**

- the plugin is wired;
- a second vault adopts vocabulary 3, since m0002's estate constants would then
  need to come from configuration;
- receipts or signatures arrive, since "asserted" would then become "proved";
- memory-ontology changes an IRI;
- VisionClaw moves to v2.

### Amendment — 2026-12-04: the memory-ontology IRIs moved (0.15.0)

The pending move noted on 2026-11-26 has happened, and this section replaces
that note. As first written it said the `temporal:` and `memory:` IRIs were
under the placeholder `http://nova.dev/`, which memory-ontology's author does
not own, and that his open change (eljeffeg/memory-ontology#5) would register a
namespace at w3id.org, move the two clock concepts from `memory:` to
`temporal:`, make a closing record the source of an end, and accept classic
reification in its shapes.

**What upstream did.** PR #5 was merged on 2026-11-27, the day after our comment
on it asked for a domain record that ends with nothing replacing it. Release
`v0.4.0` (commit `f548c91`; its `temporal.ttl` still reads `owl:versionInfo
"0.3.0"`) has the namespace `https://w3id.org/agent-memory/`, the clocks
`temporal:ValidTime` and `temporal:RecordedTime`, `temporal:closes` and
`temporal:supersedes` on any `temporal:TemporalAssertion`, and
`temporal:Closure`: a closing record that reifies no triple and, when it closes
valid time, ends the statement at its own `temporal:validFrom`. Its shapes
accept classic `rdf:subject`/`rdf:predicate`/`rdf:object` reification. Our
bitemporal cases were merged as its PR #6.

**What changed here (0.15.0):**

- *Emission, vocabulary 3 only.* The compiler no longer uses memory-ontology's
  `temporal:validFrom` and `temporal:validUntil`. Upstream gives both the domain
  `temporal:TemporalAssertion` (and declares them datatype properties), so a
  reasoner that read them on a published class, an `owl:Axiom` annotation or a
  `data/history.ttl` statement would type each as an assertion record, and a
  merge with upstream's ontology would use one IRI as an annotation and a
  datatype property, which is not OWL 2 DL. A page's authored time is
  `vc:validFrom` and `vc:validUntil` in the vocabulary namespace, declared in
  `data/ontology.ttl` as annotation properties with a label and a comment
  (version 2 output is byte-identical). `temporal:` terms are used only on
  assertion-versions and closures, in the contract. This revises the first
  draft of this amendment, which kept the `temporal:` pair on classes.
- *Context.* `context/v4.jsonld` published the placeholder IRIs and cannot
  change its bytes, so version 5 (`context/v5.jsonld`, `ns/v5.jsonld`) is the
  only context a version 3 vocabulary builds; it maps `validFrom` and
  `validUntil` to the `vc:` terms and has no `temporal` prefix. Version 4 is no
  longer built: nothing in this repository reads it after the move, and keeping
  it would keep the placeholder IRI in code. A copy of a page that cites it can
  no longer dereference it once the site is redeployed. `m0002` writes v5 into a
  migrated vocabulary. No `http://nova.dev/` string remains in ontomark's
  code, output or fixtures; none is needed for detection here.
- *Contract `estate-temporal-v3`.* The v2 rule, versions, cases and answers,
  unchanged, with memory-ontology's binding. v2's inline `validTo` shorthand is
  gone: the v1 version's close is the explicit closure `c13` (17 versions, 13
  closures, 41 cases), so no v3 reader supports the retired form. A version is a
  `prov:Entity` and `temporal:TemporalAssertion` with classic reification and is
  recognised by `rdf:subject`. A closure is a `temporal:Closure` (never a
  `prov:Entity`) that names the version with `temporal:supersedes` and the clock
  with `temporal:closes`, and always carries `temporal:validFrom` and
  `temporal:recordedFrom`: `validFrom` is the end when it closes valid time and
  otherwise repeats the closed version's `validFrom`, as upstream's own data
  does, because upstream's reference query only sees closures that have one.
  Whether a closure closes valid time is read from `temporal:closes` alone.
  `recordedFrom` is required by the contract though upstream's shapes make it
  optional. A replacement is a separate version that does not carry
  `temporal:supersedes` (upstream would read it as a valid-time close). Retired
  terms: `dl:Closure`, `dl:closesVersion`, `dl:closes`, `dl:validUntil` and every
  placeholder IRI; `dl:reason` stays. Ids do not change: the closure hash key
  `validUntil` is our own JSON key and stays, and no IRI is a hash input.
- *Conformance.* The README claims that what the writer builds passes upstream's
  temporal shapes at v0.4.0, shown by `conformance/temporal/fixture-v3.ttl`
  validated with Jena `shacl` against the temporal and memory shapes merged as
  upstream's `tests/run.sh` does, with three damaged copies failing as they
  should. It does not claim this for data read back from a store: Oxigraph 0.4
  returns `xsd:dateTimeStamp` as `xsd:dateTime`, which the shapes reject. The
  check is manual and not in CI; a test reads the fixture and checks it against
  the vectors.
- *Upstream.* Temporal vocabulary version 0.3.0, repository release v0.4.0,
  commit `f548c91`.
- *Files.* `vectors-v3.json` replaces `vectors.json` and `vectors-v2.json`,
  which are deleted. Its pin is in the README and in
  `temporal_contract.rs::pin_matches_file_and_readme`.

## Rejected alternatives

- **Leaving certification prefix-only and treating any `Did` as human.**
  Rejected: an organisation's or a swarm's key would certify.
- **Taking the principal's kind for a generator filed under it.** This was the
  first implementation and was rejected in review: it launders an instrument's
  stamp into a person's review.
- **Writing closed statements as `owl:Axiom` in `ontology.ttl`.** Rejected: an
  OWL parser reads an annotated axiom back as asserted, re-asserting the closed
  fact.
- **Typing principal DIDs as `prov:Person` or `prov:SoftwareAgent`.**
  Rejected: a class assertion makes each DID an individual in a corpus that is
  pure TBox by design. `prov:actedOnBehalfOf` separates them instead.
- **Putting `temporal:validUntil` on versions in the temporal contract.**
  Rejected: an end on the earlier record, with no recorded time of its own, is
  the v1 defect. The published `ontology.ttl` may carry `temporal:validUntil`
  because it is a static projection with no recorded-time query.
- **Routing `migrate`, `repair` and `ingest` through the engine.** Rejected for
  now (see §8).
- **Minting `page_resource` from a title slug.** Rejected: a rename would
  change identity. m0002 derives it from the page id (journals too), and
  `memory create` draws it from host-supplied entropy.

## Verification

At `32b3aacdd9531d06c8c7b256828601364dd34034`, with
`CARGO_TARGET_DIR=wt/.target-om-release`:
`cargo test --workspace --offline --no-fail-fast` gave 1,363 passed, 1 failed
and 9 ignored. The failure is `ontomark-wasm`'s `transcript_matches_golden`.
Its golden transcript (`crates/ontomark-wasm/tests/fixtures/transcript.golden.jsonl`)
records version `0.9.0`, and 32b3aac bumped the crate to `0.10.0` without
re-blessing it. Apart from that string (7 occurrences) the transcript is
identical. The test does not exercise anything in this record, but it fails the
release's `cargo test --workspace` until the golden is re-blessed.

The run covers the tests cited above, including `conformance`, `vocab_v3`,
`m0002`, `m0002_external_input`, `migrate`, `layout_contract`,
`certification_freshness`, `review_binding_cli`, `memory_cli` and
`temporal_contract`.

Evidence from the implementers that this record relies on but did not re-run
(2026-11-25, out of repository):

- v2 golden: `validate`, `conflicts` and `repair` byte-identical to released
  0.9.0 on the live visionGraph tree.
- v2 build parity: 38,584 files, identical except for timestamp lines.
- A trial migration of a copy of visionGraph: 0 errors after apply, and a
  second plan with 0 changes.
- The real-vault lossless walk: 11,658 pages, 0 lossy.

### Re-verification — 2026-12-04 (0.15.0, the IRI move)

With `CARGO_TARGET_DIR=wt/.target-move-ontomark`: `cargo fmt --all -- --check`,
`cargo clippy --workspace --all-targets -- -D warnings` and
`RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps` are clean;
`cargo test --workspace` gave 1,379 passed, 0 failed and 9 ignored; both wasm32
release builds and the two `ontomark-compile` feature runs CI makes pass (829 and
706 tests). `temporal_contract` pins `vectors-v3.json`, checks that v1 and v2 are
gone, and checks `fixture-v3.ttl` against the vectors. The fixture validates
against upstream's temporal and memory shapes at v0.4.0 with Jena `shacl`
(`sh:conforms true`), and three damaged copies fail with the shapes' own
messages. On the live visionGraph tree, `validate --vault all`,
`conflicts --vault knowledge` and `repair bodies --vault all --check` give
byte-identical output from the 0.14.0 and 0.15.0 builds. A full build of that
vault with both differs in six files: the two generation files, the two index
files that carry a timestamp, `data/ontology-inferred.ttl` (a timestamp) and
`data/ontology.ttl` (the two annotation-property declarations, now `vc:` terms
with a label and a comment, and the ontology digest that follows);
`context/v4.jsonld` and `ns/v4.jsonld` are replaced by `context/v5.jsonld` and
`ns/v5.jsonld`, which differ only in the `temporal` prefix and the two
`validFrom`/`validUntil` mappings (now `vc:`). `conformance/fixtures/estate-small`
built as vocabulary 1 and as vocabulary 2 with both binaries differs only in the
`"version"` line of the two generation files.

## Re-verification — 2026-12-20

Re-verified. The only governed path changed since `d96037d` is `crates/ontomark-cli/tests/conformance.rs`, which now strips the alias key through `ontomark_compile::bundle::ALIAS_KEY` rather than the literal `"al"`; the comparison is unchanged and passes (4 of 4). Correction to the acceptance boundary above: "the pin of … agentbox" is history. Agentbox is retired and its repository private since 2026-12-19; Stratum, the agent runtime now, bundles the `ontomark` CLI in its `workspace-tools` layer (`deploy/workhorse/tools.toml:54-55` at stratum `1cef320`) without naming a version, so it pins no release. On 2026-12-20 visionGraph's live build was ontomark-compile 0.16.0 on vocabulary 3 (`https://narrativegoldmine.com/data/.generation.json`).

## Re-verification — 2026-12-20 (estate audit)

Re-verified. Governed paths changed since the previous verification:

- `crates/ontomark-compile/src/check/v3/sources.rs`, `check/v3/temporal.rs` and `ir/model.rs`: a `sources`, `statements` or `supersedes` value written as a URL is percent-encoded into a valid IRI by one function, `iri::encode_iri`, instead of being written with `[` or `]` (which made `ontology.ttl` unloadable for a strict parser, the Loom's among them) or dropped.
- `crates/ontomark-compile/src/migrate/plan.rs` and `build/mod.rs`: ADR-OM-011's note of the same date.

Two defects in this record's vocabulary 3 rules were found by the new adversarial fixture (`conformance/adversarial/`) and fixed in `ir/projection.rs`, which this record does not govern:

- Held back but public. A page in a held-back folder (`misc/` at any depth) was made private by writing `public: false`, but under version 3 a working page is public by `visibility` (ruling B9, `check/v3/state.rs` `is_public_under`). A `working/misc/` page with `visibility: public` was therefore published by `--scope machine`. The hold now also writes `visibility: private`.
- A private name in a source locator. Vocabulary 3 `sources` entries were published without the marker redactor (ADR-OM-012's note of the same date).

The fixture's contract (`expected/inclusion.json`) states which identities each scope publishes; `cargo test -p ontomark --test adversarial_bundle` checks it, and consumers vendor the bundle by its `SHA256SUMS`.

## Ruling — 2026-12-20: visibility fails closed

Applied under the owner's general instruction of 2026-12-20 to follow the recommendations made to them (the owner did not choose this in their own words and may reverse it), it was decided that a page is public only if no field says otherwise. This amends ruling B9 above: under version 3 a working page was public by `visibility: public` alone, so a page with `public: false` and `visibility: public` was published, while VisionClaw's `visibility.rs` read it as private. Now `check/v3/state.rs` `is_public_under`, the one place every projection, the page API and every emitted artefact ask, returns false when `public` is present and is not the YAML boolean `true`, or `visibility` is present and is not `public`. A version 3 working page must also state `visibility: public`; `public: true` alone does not publish it, as before. The rule applies to every page kind and both vocabularies, so under version 2 a page with `public: true` and `visibility: shared` is now private too (VisionClaw ignores `visibility` under version 2, so it may serve such a page ontomark withholds, which leaks nothing).

`ontomark validate` warns `VISIBILITY_CONFLICT`, naming the page, when the two fields disagree. The adversarial fixture's expected outputs changed with the rule (it is unreleased, so this is a correction, not a break): "Visibility Split" is private, "Open Note" (both fields public) is the published working page, and the `SHA256SUMS` digest moved from `32e9f6ea…07ad` to `b2b15f3c…97a1`. On visionGraph at `origin/main` (11,989 pages under `knowledge/` and `working/` with frontmatter) no page states both fields: knowledge pages carry `public` only (9,915) and working pages `visibility` only (2,065), so none changes. A page with disagreeing fields in any vault leaves the public site at the first release that carries this change. `api/census.json` counts the `public` flag alone and was not changed.

Verified: `cargo test -p ontomark-compile -p ontomark -p ontomark-write` and the adversarial bundle pass.

## Re-verification — 2026-12-21 (census follows the visibility rule)

Re-verified. The ruling note above recorded that "`api/census.json` counts the `public` flag alone and was not changed". It now follows the rule: it counts a page as public by `is_public_in` (`crates/ontomark-compile/src/ir/projection.rs`, `inspect_walk_under`), so `public: true` beside a `visibility` that says otherwise is counted private. The test is `crates/ontomark-compile/tests/register_sev3.rs` `census_counts_public_by_the_fail_closed_visibility_rule`. `build/page_api.rs`, `build/okf.rs`, `build/turtle.rs` and `ir/model.rs` changed only to carry `ClassRecord.aliases` and to map alias links in the page API. Vocabulary 3, the write path and estate-temporal-v2 are untouched. Header otherwise unchanged.

## Note — 2026-12-21: one redaction rule for every published string

Header unchanged. The locator fix of 2026-12-20 (the second bullet of the note above of that date) covered every artefact except the one the public site is built from: `publish/pages/Public Anchor.md` still carried `locator: the passage on Hidden Prototype, p. 4`, because the staged Markdown rewrote only wikilinks, and the fixture test skipped name checks for the whole of `publish/`. Fixed in `ir/projection.rs`, `build/redact.rs`, `build/publish.rs` and `build/mod.rs`, which this record governs in part:

- One function masks private text: the projection's marker redactor. Its markers now include every private page's aliases, and the IRIs of private pages in both vaults (`PrivateLinks::private_markers`). It is applied to every string of every staged page's frontmatter, at any depth, on the parsed YAML (`Staging::redact_frontmatter`), to the alias table the scaffold and search indexes read, to the aliases a record carries, and, as before, to every record the Turtle, JSON-LD, page APIs, indexes, OKF and graph tiers are built from, and to the mirror's prose.
- Whose names: an artefact built from a knowledge page masks the names of private knowledge pages and the IRIs of all private pages; one built from a working page masks both vaults' names, as the machine scope's working records already did. A word the vocabulary controls (`Vocabulary::controlled_terms`) is never masked, whatever any page is titled: masking one would change what a published page's own fields mean.
- The exemption: the Markdown body of a staged page is the author's prose and keeps its plain text (its links are redacted as before). Stated for authors in `crates/ontomark-cli/README.md` ("What a public page publishes about a private one"). With redaction switched off explicitly (`--no-redact-private-links`, the legacy mode the conformance golden pins) the staged tree keeps its legacy bytes, frontmatter included.
- The fixture's contract is bundle contract 2: `text_exempt: ["publish/"]` is replaced by an exact list of (file, body, name) exemptions, every published file is checked for every name and identity, and an unused exemption fails. New traps: a private alias, a source `at`, a stamp's `via`, a text scalar, a list scalar, a nested `statements` entry, and a working page's text naming private working pages.

On visionGraph at `origin/main` (`29d6a86`) the change alters what is published for one knowledge page and three staged working pages.

## Note — 2026-12-21: a page's own identifier is checked, and the Turtle is parsed strictly before it is written

Header unchanged. The note above of 20 December says that note's change made cited URLs valid IRIs "so the Turtle is always valid". That was not true: `encode_iri` ran only on `sources`, `statements` and `supersedes` values, and a page with `resource: urn:ngm:class:bad[1]` passed `validate` and `build`, writing `<https://narrativegoldmine.com/class/bad[1]>` into `ontology.ttl` (reproduced again here with the branch tip before this change).

- The IRI-valued fields of a page, from the vocabulary and the projection: its own identifiers `resource`, `page_resource`, and the class IRI its `slug` forms with the namespace when it has no `resource`; and the cited `sources[].resource`, `statements[].value` and `replaced-by`, and `supersedes[].target`. Relation targets are wikilinks resolved to an identifier or to `namespace + slugify(target)`, which is always valid; `tail_iris` is the vocabulary's, not a page's.
- An own identifier is never rewritten: `ontomark validate` reports `INVALID_IDENTITY_IRI` (error; `check/validate.rs` `identity_iri_checks`, `iri::identity_iri_error`), naming the field and suggesting the encoded spelling, and the build refuses. A cited URL is still encoded by `encode_iri` and refused only when it cannot be (`INVALID_SOURCE_IRI`). The SHACL rule table lists the new code as procedural.
- `build` parses `data/ontology.ttl`, `data/history.ttl` and `data/ontology-inferred.ttl` with oxttl's strict parser before anything is written and refuses with `TURTLE_INVALID` (`build/turtle.rs` `check_strict`), so "always valid" is enforced. A vocabulary `tail_iris` entry with a space is now refused there; before, it was published.
- Tests: `crates/ontomark-compile/tests/identity_iri.rs` (each failed first: validate reported no error, and the `tail_iris` build succeeded); the adversarial fixture gains `refused/Bad Identity.md` (`INVALID_IDENTITY_IRI`).

visionGraph at `origin/main` (`29d6a86`), read-only: `ontomark validate --vault all` reports no `INVALID_IDENTITY_IRI`, so **no corpus page is refused**; the full `build --vault all` passes the strict Turtle check and its output is byte-identical to the same build without the check. (The six `working/templates/` pages whose `page_resource` is a Templater expression are not pages: `templates/` is excluded from the walk.)

## Note — 2026-12-21: one rule for "is this page published", and the other publicness rules

Header unchanged.

- **Census.** The re-verification note above made `api/census.json` count by `is_public_in`, but the walk never applied the held-back folder rule, so `ontomark build --vault working` on the adversarial fixture counted 2 public pages where 1 (`Open Note`) is published (`working/misc/Held Scratch.md` was counted). `check/v3/state.rs` now has `is_published_in` (public by `is_public_in` **and** not held back), and the census (`ir/projection.rs` `inspect_walk_under`), the publish staging (`build/publish.rs`) and the private-link resolver (`build/redact.rs`) all ask it. Test: `crates/ontomark-cli/tests/adversarial_bundle.rs` `the_census_counts_as_public_exactly_what_is_published` (failed first: census 2 against 1 published). Under `--vault all` the census still counts the knowledge vault only: that is its documented contract (`api/census.json` stays `knowledge/`'s), not a second rule.
- **`Vault::public()`** (`input/page.rs`), the flag-only rule with no caller, is deleted.
- **`ontomark-model`'s `DeclarativeProfile::is_public`** cannot call the compiler's rule: `ontomark-compile` depends on `ontomark-model` (feature `model-projection`), not the reverse. It now implements the same fail-closed rule: a new `visibility_key` (set to `visibility` for the generic profile and for the CLI's ingest profile) makes any value but `public` private, and the ingest profile no longer accepts the string `"true"` (`lenient_booleans: false`). `ingest` and `ground` read the knowledge vault only, so the version 3 working-page rule does not arise there. Test: `crates/ontomark-cli/src/ingest_profile.rs` `the_ingest_profile_reads_publication_as_the_compiler_does`, which holds both rules to one table of cases (failed first: `public: true` with `visibility: private` read public).
- **Found beside it:** the WASM engine's estate profile (`crates/ontomark-wasm/src/profile.rs`) read `public` alone too; it now also requires a `visibility` it finds to be `public` (test `the_estate_gate_fails_closed_on_visibility`, which failed first on the old rule). The Obsidian plugin pins its engine by release tag, so this reaches the editor only when the plugin is repinned.

## Re-verification — 2026-12-21 (publication rule and identifier fixes)

Re-verified after the three notes above. `cargo test -p ontomark-compile -p ontomark -p ontomark-model -p ontomark-wasm` and the adversarial bundle pass. Header otherwise unchanged.

## Note — 2026-12-21: structural redaction replaces the private-name masker. A recommendation; the owner has not ruled

Header unchanged; `verified_commit` is not re-stamped by this note. **The design below is a recommendation, made on privacy and correctness grounds. The estate's owner has NOT ruled on it and may reverse it.** The notes of 21 December above, the masking note included, are left as written; this note records what replaces that design.

An independent review on 21 December reproduced on visionGraph `origin/main` (`29d6a86`) that the masker described above rewrote public content and revealed private names by the mask: an ordinary word that is also a private page's name was masked in public titles and tags; the staged body (plain) beside every other artefact (masked) decoded what the mask hid; and plurals, case, hyphenation and decomposed Unicode escaped it anyway.

- **The rule.** No published artefact contains a *reference* to a page that is not public, and free text is never rewritten. A reference is a wikilink, a Markdown link, image or autolink, a link reference definition, an inline HTML `href`/`src`, a private page's identity IRI (`resource`, `page_resource`, the namespace-and-slug IRI, the machine page IRI, every published web form) or an IRI minted under one, wherever it is written; an entry of a frontmatter field whose vocabulary type is a page reference (every `relations:` key, `links`, and under vocabulary 3 `superseded-by`, read from the vocabulary definition); and the structured vocabulary 3 entries (`sources[].resource`, `statements[].value` and `replaced-by`, `supersedes[].resource`). Each is removed, or replaced by `(private link)` or by its own visible text where removal would break the sentence; the table, construct by construct, is the module documentation of `crates/ontomark-compile/src/build/redact.rs` and `crates/ontomark-cli/README.md`. An embed of a private page is removed entirely. A public page's title, aliases, label and slug are never rewritten, and every other free-text byte is published as written, a private page's name in plain words included.
- **One record.** `PrivateLinks::clean_page` is the only function that applies the rule. The staged `publish/` page is rendered from its output and the corpus every other artefact is built from (Turtle, JSON-LD, both page APIs, search, scaffold and prose indexes, OKF, graph tiers, certificate, the `api/markdown` mirror, which now uses the record's own body and definition) is built from the same cleaned pages, so a sentence reads the same in every artefact. `ir::projection` keeps only structural filtering of record references by identity. The marker redactor and its API are deleted. The explicit legacy mode (`--no-redact-private-links`) keeps the staged tree's legacy bytes only; records are cleaned in every mode (estate-small golden, MANIFEST `reblessed_note_6`).
- **Authors are told.** `ontomark validate` reports `PRIVATE_NAME_IN_PUBLIC_TEXT` (warning) at each line of a public page whose free text contains a private page's exact title or alias as a whole word (case-sensitive, at least four characters, never a slug, never a vocabulary word, never a name a public page also carries). The message gives the public page, the line and a count, never the name, because validation output can be public (a public repository's CI log; `api/validation-report.json` publishes the count per code). `ontomark validate --show-private-names` lists the names on a local checkout (`check/private_names.rs`).
- **Publishing working pages**. Every build that publishes `working/` (`--vault all`, `--scope machine`) validates it and refuses what `validate --vault all` refuses, and adds its census, under the working vault's rule, to `api/census.json`; under `--scope machine` a public working page that yields to its knowledge twin is counted under `included_public_yielded`, not as published (MANIFEST `reblessed_note_7`).
- **The other rules**. `ontomark-model`'s `DeclarativeProfile` gains `visibility_required` and `held_back_dirs` and the `Profile::is_public_at` hook, the CLI's ingest profile is built per vault (`ingest_profile::build_for`), and the WASM estate profile applies the held-back folders and the working rule by path. One table, `conformance/visibility/cases.json` (both vaults, held-back folders), holds all three implementations; `ingest` and `ground` read the knowledge vault only, so the working-page difference had no exposure, while a knowledge page under `misc/` was read as public by the model and no longer is.
- **The fixture** is bundle contract 3 (`conformance/adversarial/`): the cases an independent review raised, and a test that walks the whole output tree of both scopes and parses every format to assert no reference, byte-identical free text in exactly the files that carry it, no private content, and one reading of each sentence. `SHA256SUMS` digest `d3771558…cf8f` → `9f6dcc4a…91bc3` (structural rule) → `14bd0614…2b36` (census and refusal cases) → `2912658d…8bc8` (the warning's count in `api/validation-report.json`).

On visionGraph `origin/main` (`29d6a86`), read-only, compared with the released 0.16.0 (the live site's producer): the three staged public pages the masker had altered are byte-identical to 0.16.0's again; no file carries `[private]`, and every file carries exactly the `(private link)` replacements the branch tip did. `validate --vault all` reports `PRIVATE_NAME_IN_PUBLIC_TEXT` warnings. Measured on the visionGraph corpus; the counts are held privately.

Still the owner's: whether to adopt this design (or return to some form of masking); what, if anything, to do about the private names already written in public prose that the warnings list; and when to release (the API removals make the next release a minor version).

## Re-verification — 2026-12-21 (structural redaction fixes)

Re-verified after the note above. Governed paths changed since the previous verification: `build/redact.rs`, `build/mod.rs`, `check/validate.rs`, `input/vocabulary.rs`, `crates/ontomark-cli/src/main.rs` and the estate-small golden (MANIFEST `reblessed_note_6` and `_7`). `cargo test -p ontomark-compile -p ontomark -p ontomark-model -p ontomark-wasm -p ontomark-ingest` and the adversarial bundle pass. The re-verification records that the code matches the note above; it is not a ruling on its design, which the owner has not made. Header otherwise unchanged.

## Note — 2026-12-21: the redactor reads the page as a tree. A recommendation; the owner has not ruled

Header unchanged; `verified_commit` is not re-stamped by this note. **What follows is a recommendation, applied under the owner's general instruction of 21 December ("keep pushing on, follow your own recommendations and re-engineer around the design toward best utility"). The owner has not ruled on it and may reverse it.** The earlier notes of 21 December are left as written; where they say more than the code does, this note corrects them.

An independent review on 21 December showed that the first structural redactor read Markdown one line at a time, so the claim above that a reference is removed "wherever it is written" was false: a line that starts with backticks but is not a fence switched redaction off for the rest of the page (eight corpus files carry one), and split links, definitions in quotations and lists or with the destination on the next line, unquoted and spaced HTML attributes, `xlink:href`, path-qualified wikilinks, IRIs not at a token start, `obsidian://` URLs and labels spelling the name all passed through.

- **The parser.** `pulldown-cmark` 0.13.6 (pinned `0.13.6`, default features off), chosen because it gives the byte range of every event, of every link reference definition (`RefDefs`, `LinkDef::span`) and parses Obsidian wikilinks and embeds (`ENABLE_WIKILINKS`, 0.12 and later), GFM tables, footnotes, task lists and blockquote tags; `comrak` gives line and column positions and consumes definitions without a span. Raw HTML is read by `html5ever` 0.38's WHATWG tokenizer (the version `htmd` already locks), every attribute in every quoting style; private IRIs are found by one `aho-corasick` automaton.
- **How it works** (`build/redact/tree.rs`, `html.rs`, `iri.rs`). The body is read twice: as Obsidian reads it (CommonMark, GFM, wikilinks) and as the site reads it (Quartz 4.5.2's `ofm.ts` `textTransform` emulated with a byte map back to the source: comments deleted outside Quartz's own fence test, callout titles split, table wikilink pipes escaped; then CommonMark with GFM; then Quartz's `wikilinkRegex` over the parsed text and the raw non-code source). Each reference found is rewritten in the source by byte range; every other byte is as written. The output is read again both ways; a page that would still hold a reference after four rounds (`REDACTION_RESIDUAL`), or that leaves an HTML tag open where a reader reading on could complete it into one (`REDACTION_UNTERMINATED_HTML`), is refused: `build` writes nothing and `validate` reports `REDACTION_REFUSED`.
- **What it guarantees, by construction, for these constructs:** inline, reference, collapsed and shortcut links and images, links split across lines, in tables, footnotes and callouts; link reference definitions wherever CommonMark allows them, duplicates included; autolinks; wikilinks and embeds with headings, block anchors, aliases and path-qualified targets; wikilinks written inside a link destination or an HTML attribute; HTML start tags with any URL-bearing attribute (`href`, `src`, `xlink:href`, `srcset`, `data`, `poster`, `action`, `formaction`, `cite`, …, CSS `url()`, a refresh `content`, `srcdoc`); `obsidian:` URLs; a private page's IRI or one minted under it as a substring anywhere outside code, case-insensitively in scheme and authority (URN namespace identifier), percent-encoded or inside another URL; a label that spells the target's name with other case, spacing or punctuation. Code is what the parser says is code; a fence left open to the end of its container is read as prose.
- **What it does not guarantee:** a private page's name written as plain words (free text; `validate` warns, without the name). Measured on the visionGraph corpus; the counts are held privately. Nor a reference written inside closed code, nor a construct neither renderer reads as a link (a page path in prose).
- **Real corpus** (visionGraph `origin/main` `29d6a86`, read-only, publish flags): no page refused. The staged `content/` tree is byte-identical to 0.16.0's except two files: `index.md` (below) and one public working page, two references to private pages that the old redactors missed. The real-corpus differential test (`real_corpus_differential`) reads every staged and mirror page as a tree and finds none.
- **Published counts.** `api/census.json` now publishes `policy_version`, `public_pages`, `rejected` and `balanced`; `api/validation-report.json` publishes `public_pages`, `errors` and an empty list; the staged `index.md` lists published counts only. This corrects the note above that `validation-report.json` publishes the count per code and that the census counts private pages. The whole census is in `build --stats`. The generation markers' `content_digest` still digests every source page, private ones included: a digest, not a count, and it moves when a private page changes.
- **One function.** The publication rule is one function, `ontomark_parse::visibility::is_published`, which the compiler, `ontomark-model`'s `DeclarativeProfile` and the WASM engine call; the compiler reads the two fields through the same parser and ANDs that reading with its own frontmatter (so a held page stays held). A tagged value (`!!str public`) is never public; the WASM engine now applies the journals, templates, assets and dot-folder exclusions. This corrects the note above that three implementations are held to one table.
- **Tests:** the fixture page `working/Reference Syntax.md` carries every construct the review listed; `the_{public,machine}_build_read_as_a_tree_names_no_private_page`, `every_reference_syntax_is_removed_and_code_is_kept`, `adding_a_private_page_changes_no_published_file` (failed first on `index.md` and the markers), `every_entry_point_reads_publication_alike` (property test, 4,096 generated YAML forms) and `the_reviews_cases_agree_and_fail_closed`. Run against the first structural redactor's build of the same fixture, the differential check found 86 private references in the reference page.

Parked for the owner, with options:
1. **Structural redaction at all**: keep it (recommended); return to masking names in prose; or publish references and rely on page privacy only.
2. **Distinctive private names in public prose**: leave them (they are free text); rewrite the sentences by hand; or make the warning blocking for distinctive names.
3. **The `content_digest` of private pages in the generation markers**: keep (consumers compare it); or digest public pages only, a change to the generation contract.
4. **visionGraph opting in to context pins** (ADR-OM-012 note of this date).

## Re-verification — 2026-12-21 (tree redactor fixes)

Re-verified after four changes: one publication rule in `ontomark_parse::visibility`; required context pins list exactly the published contexts; redaction by parsed tree, with the published census, validation report and staged index carrying public counts only (estate-small golden `reblessed_note_8`); and documentation. `cargo test -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`, the adversarial bundle and the conformance goldens pass. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Note — 2026-12-21: the renderer is the specification. A recommendation; the owner has not ruled

Header unchanged; `verified_commit` is not re-stamped by this note. **What follows is a recommendation, applied under the owner's instruction of 21 December ("keep pushing on, follow your own recommendations and re-engineer around the design toward best utility"). The owner has not ruled on it and may reverse it.** Earlier notes of 21 December are left as written; where they say more than is true, this note corrects them.

**The principle.** What counts as a reference to a private page is whatever a public reader's software turns into a link, embed, index entry or identifier: Quartz as vendored and configured by the corpus, the site-root explorer, and Obsidian for collaborators. The redactor (`build::redact`) models those readers, and a model can be wrong. The check that decides runs the real reader on the real output: the corpus's post-render scan (visionGraph `scripts/private_link_scan.py`, run by `publish.yml` after the Quartz build and before the deploy), fed by `ontomark private-set`.

**Corrections.**
- The note above says "The output is read again both ways"; the compile and CLI READMEs said the published text, read again both ways, holds no reference. An independent review on 21 December rendered this branch's earlier output with the corpus's own Quartz 4.5.2 and found three classes the redactor passed and Quartz linked: math (`remark-math` is loaded; a math span split a code span, a `$$` block swallowed a fence line), Quartz's text-transform step 4 (the anchor rewrite of every wikilink, which removes a backtick before parsing), and Quartz's slugifier (whitespace, `?`, `.html`, `.MD`). "Read again both ways" was true of the redactor's own readings only. The READMEs and the module documentation now say so.
- The two references on one public working page that 0.16.0 leaves in place reveal nothing private on the live site: each target name is also a name a public page carries. Removing them is still correct by the Obsidian reading (own vault first), which is why the branch removes them.

**Findings and what this branch does:**
- **What the site links and the model missed: fixed.** Math is parsed in both views, with and without math and once more with `$$` blocks read as blocks; math hides nothing. Quartz's step 4 is emulated. The resolver also resolves by Quartz's `sluggify`/`slugifyFilePath` (any whitespace to `-`, `?` and `#` dropped, `.md`/`.html` in any case stripped, no case), in bodies and frontmatter. A wikilink or private IRI is now removed wherever it is written, code included, because readers disagree about where code ends; measured on visionGraph `origin/main` `29d6a86` this changes no published byte (staged `content/` and `site-data` identical to the earlier output). Tests: `math_hides_no_reference`, `quartzs_anchor_rewrite_opens_no_code_span`, `a_spelling_quartz_slugifies_to_a_private_page_is_a_reference`, `a_frontmatter_value_quartz_slugifies_to_a_private_page_is_removed`, `a_reference_in_code_is_removed_and_other_code_is_as_written` (each failed first on the earlier redactor), and the fixture's new constructs (0.16.0 publishes 18 of 18, the earlier redactor 17, this one 0). The construct where the branch was worse than 0.16.0, the one-line heading-backtick form, is fixed: alone on a page, 0.16.0 and this branch redact it and the earlier redactor did not.
- **Retired pages: fixed in code; the corpus's list is the owner's.** `ontology/retired-pages.yaml` (`build::retired`; private data, never staged) lists retired non-public pages; the resolver treats each as private; any `urn:visionflow:page:` IRI that is not a public page's is private. `ontomark retired propose` drafts entries from git history for a human to review. No list is committed for the real corpus. Run on `29d6a86`'s history, it proposes pages still referenced by a current public page, none of them by IRI (the counts are held privately). They left in normalisation, taxonomy and quarantine commits of January to June 2026, before the explicit publication gate, and none said `public: false`; like the independent review, I read them as old stubs and renames rather than deliberately private pages. Whether to list them is the owner's choice. Tests: `a_retired_page_is_private_and_a_name_a_current_page_carries_is_not`, `any_page_iri_that_is_not_a_public_pages_is_private` (failed first).
- **The explorer: covered by the scan, not by ontomark.** The explorer's own normalisation (`vaultMarkdown.ts`) and Markdown pipeline are run over the `api/markdown` mirror by the corpus's scan. The raw wikilink pass above removes what the explorer's naive code split would have linked.
- **Errors on non-public pages: fixed.** Validation, gate and build output name no non-public page unless `--show-private-names` is given. An error on a non-public page does not stop `build`, `validate --publication` or `gate --publication`: the page is not published and nothing published is built from it. A frontmatter that does not parse still stops everything (fail closed: its visibility cannot be known), and its path is printed only on request. The corpus's publish gate is switched to `--publication` on the corpus branch.
- **Edit mapping: fixed.** An edit's end maps to the end of its last byte; runs are aligned through escapes and entities. The property test `redaction_removes_references_only_and_settles` (3,000 generated bodies) failed first on the earlier redactor with the comment case. My fixed examples of the escape and entity case did not reproduce there, and the generator without comments found no counterexample either: that half of the fix is defensive.
- **One reading of publication: fixed** (ADR-OM-012 note of this date).
- **The generation marker: fixed; a contract change.** The published markers' `content_digest` covers the staged published pages and the vocabulary only; the full-source digest is `source_digest` in the build report, never in the bundle. Consumers: the Loom stores it as the declared digest and requires only that it be present and hexadecimal (no action needed); visionGraph's `vault.toml` lists the field (no action). A consumer that compared it across builds to detect a source change now sees only published changes.

**End to end** (visionGraph `origin/main` `29d6a86`, exported read-only; this branch's release build with `publish.yml`'s flags; the corpus's vendored Quartz 4.5.2 installed by `npm ci` from its lock file with its own `quartz.config.ts` and `quartz.layout.ts`, `assets` linked as the workflow does; the explorer's own `vaultMarkdown.ts` and Markdown pipeline over the mirror; the corpus's new scan):
- 10,072 staged pages; Quartz emitted 15,402 files. The scan parsed 70,163 files (the notes, and every text artefact of the site swept for private IRIs), checked 1,289,602 links and 10,193 explorer rows, and found none. Its first run found 86 places, all of one false-positive class that the scan now treats as public by right (a spelling a public page carries in another form: a private working page titled like a public knowledge page; a public page's own ontomark slug that Quartz leaves dangling); `ontomark private-set` leaves such spellings out too.
- The private set matches the independent review's independent count: 1,910 non-public pages (14 knowledge, 618 working, 1,278 journals) and 10,071 public.
- The staged `content/` trees: 0.16.0 and this branch differ in two files (`index.md`: 0.16.0 published counts that include private pages; one public working page: the two references described above). The tree redactor and the renderer-as-specification fixes above publish the same `content/`; their `site-data` differs only in the two generation markers.
- The adversarial fixture plus one probe page per construct, rendered the same way: with the earlier redactor's build the scan refuses on each of the 16 probes (11 body constructs, 2 in frontmatter, a retired page, an unclaimed page IRI, and the explorer's two-line anchor form), naming only the public page; with this branch's build it passes.

**Not fixed here:** Quartz itself crashes on some generated pages (a callout marker in a table cell); a private name in plain prose (free text, by design); a Markdown link or HTML in closed code (text to every reader).

Parked for the owner, with options: 1. the tombstone list for the real corpus (list them all, list none, or list a reviewed subset); 2. whether code may be rewritten for wikilinks to private pages (keep, recommended; or revert to code as written and rely on the scan); 3. whether a private page's validation error should stop publication (not, recommended; or stop as before).

## Re-verification — 2026-12-21 (renderer-as-specification fixes)

Re-verified after these changes: the redactor reads as the public readers do (math, Quartz's anchor rewrite and slugifier, wikilinks and private IRIs removed in code too, exact edit mapping, retired pages, page-IRI rule, the private set); `private-set` and `retired propose`, non-public validation errors named only on request and not blocking publication, and the published marker's digest over published content; two YAML readings in the model and the WASM engine, with the WASM host stating the vault kind; the adversarial fixture, tests and the `estate-small` golden `reblessed_note_9`; and the private set leaving out every spelling a public page carries. `cargo test --no-fail-fast -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`: 79 test binaries, 1,252 passed, 0 failed; after the last of them, the `ontomark-compile` library (650), `adversarial_bundle` (18) and the CLI tests for non-public pages (4) pass; clippy `-D warnings` clean on the touched crates; the wasm32 release build succeeds. The re-verification records that the code matches the notes of this date; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Note — 2026-12-21: own-origin addresses, invisible characters, unreadable pages that are never published, and where an IRI ends. A recommendation; the owner has not ruled

Header unchanged except `verified_commit`. An independent review on 21 December found four places where the rule of the notes above was not yet met. Nothing here is decided for the owner.

- **An absolute address on the site's own origin is a link within the site**. A full URL to a private page passed the redactor, because it was read as another site's. The profile gains `publication.site_origins`, a list that is empty by default; with it set, an `http`, `https`, protocol-relative or bare `www.` address on one of those hosts is read as the page path it holds, whatever its port, trailing dot, `www.` prefix, user information, letter case or backslashes. A profile that sets the key is refused by ontomark 0.16.0 and earlier (`deny_unknown_fields`).
- **Invisible characters in a target hide nothing**. A target is also read without its Unicode format characters (category Cf: zero-width, byte-order and bidirectional marks), and U+FEFF counts as white space, as it does in the JavaScript the site's slugifier is written in.
- **An unreadable page that is never published does not stop publication**. This amends "a frontmatter that does not parse still stops everything" above. A page under a journal, held-back, template or dot folder, by the one visibility rule (`ontomark_parse::visibility`), cannot become public whatever its frontmatter says, so it is reported by code, class of place and count, without its name, and the public pages are built. In a place where a page could be published, an unreadable frontmatter still stops everything.
- **What is removed for an IRI is the IRI**. The whole token around it used to go, words included. The rule is now exact: from the first character of the IRI, over the ASCII characters RFC 3987 allows and letters and digits beyond ASCII, less trailing `. , ; : ! ? ' * _ ~` ending before a `)` that was not opened in the IRI. A word joined to the end of an IRI by a character an IRI may hold (`…:name/word`, `…:name#word`) cannot be told from the IRI and is removed with it: where the text is ambiguous the longer reading goes, because the other error publishes part of a private identifier. In an HTML tag only the private value changes (to `"#"`); the rest of the tag stays as written, unless its source does not line up with the tokenizer's reading of it, when the tag is written out again whole.
- **Tests.** `an_absolute_url_on_the_sites_own_origin_is_a_reference_in_every_spelling`, `a_format_character_inside_a_link_target_hides_no_reference`, `a_full_address_on_the_sites_own_origin_is_a_reference_once_the_profile_names_the_site`, `an_unreadable_page_that_is_never_published_does_not_stop_publication`, `an_unreadable_page_in_a_publishable_place_stops_the_publication`, `rewrite_in_place_changes_only_the_named_values`, and the property `no_word_outside_a_reference_is_lost_and_no_reference_survives` over generated bodies.
- **The fixture.** The digest of `conformance/adversarial/SHA256SUMS` is now `06ed5b3a…`: invisible characters inside targets, the exact end of an IRI, invented names and addresses throughout, and wording. Bundle contract 3 is unchanged.
- **The layout.** The baked graph coordinates no longer depend on the host's C library: `crates/ontomark-compile/src/build/ngg1.rs` takes sine, cosine and hypotenuse from the `libm` crate. A coordinate can differ by 0.001 from what 0.16.0 wrote.

## Re-verification — 2026-12-21 (own-origin addresses, unreadable pages, the bound of an IRI)

Re-verified after the changes in the note above, the property test and the fixture. The `ontomark-compile` library (654), `adversarial_bundle` (18) and `non_public_pages_cli` (7) tests pass, and the property over 200,000 generated bodies. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made.

## Re-verification — 2026-12-22 (0.17.0 version numbers)

Re-verified. The governed paths changed since the previous verification are two manifests, `crates/ontomark-wasm/Cargo.toml` and `crates/ontomark-write/Cargo.toml`, in their version numbers only. The WASM transcript golden changed in its version strings only. The re-verification is not a ruling on the design described in the notes above, which the owner has not made.

Two corrections to the note of 2026-12-21 on own-origin addresses:

- It says a layout coordinate can differ by 0.001 from what 0.16.0 wrote. That is the difference on the `estate-small` fixture. The layout is iterated, so a last-bit difference grows with the graph: on the visionGraph corpus, the same commit built with the host's maths functions and with `libm` differs in 91 of 95 overview nodes, by at most 1.722 units in a layout that reaches 2,191 from its centre.
- The digest of `conformance/adversarial/SHA256SUMS` changes with every release, because a generation marker records the compiler's version and its hash is in the list. With the allow list of the next note added, it is now `314304c2…`.

## Note — 2026-12-22: a private name in public text stops the gate and the build unless the corpus allows it

Header unchanged except `verified_commit`. A recommendation, applied under the owner's general instruction of 21 December; the owner has not ruled and may reverse it. It changes two statements in the notes above: that `validate` only warns about private names in free text, and that making the warning blocking is left open. The rest of the design stands: free text is still published as written, or not at all.

Measured on the visionGraph corpus; the counts are held privately. Counts of private names, and of retired pages, that notes of 21 December gave were removed from them on 22 December; nothing else in those notes changed.

- **The rule.** `ontomark gate` fails, at every tier, and `ontomark build` refuses and writes nothing, in every scope, when a public page's free text holds the exact title or an alias of a page that is not public: letter case kept, whole words, four characters or more. Free text includes the target and the shown text of the links that are left, tags, code and the page's path, which the warning did not read before.
- **The allow list.** `ontology/allowed-private-names.yaml` in the corpus lists exact names, each with a reason and a date. A list that is malformed, or has an entry without either, stops both. No build reads or publishes the list and no message quotes it (`the_allow_list_is_never_published_or_printed`: both scopes of the adversarial fixture, and the output of `validate`, `gate`, `build`, `conflicts` and `private-set`).
- **What is printed.** Counts by number and by public page. A page whose own path holds a private name is counted without its path. `validate --show-private-names` gives the names and their numbers, and is refused when standard output is not a terminal or a CI variable is set.
- **What it does not catch.** Another letter case (counted as the warning `PRIVATE_NAME_OTHER_CASE`), inflections, other spellings, a name broken across lines, and shorter names.
- **One implementation.** `check::private_names::check_corpus` serves both commands, so a user who never runs `gate` is covered.
- **Local preview.** `build --allow-private-names-local-preview` builds in spite of the names. Both generation markers then say `"publishable": false`, and the corpus's scan of the rendered site refuses such a bundle. The flag is refused in CI and with `--publish-out`. No other marker has the field.
- **What 0.16.0 did.** It masks some private names in machine outputs and none in the staged note pages (`publish/`). In the text of the Turtle, the JSON-LD, the page APIs, the search and scaffold indexes, the OKF pages and the `api/markdown` mirror, it writes `[private]` for the exact title, label or identifier of a private or held-back page in `knowledge/`, unless a public page has the same name. It does not mask that page's aliases, the names of private `working/` pages, another letter case, or text in vocabulary 3 fields such as a source's locator. Under `--scope machine` the records of `working/` pages, and only those, are also masked for the names of private `working/` pages. Read in 0.16.0's `ir/projection.rs` and `build/mod.rs`, and checked by building a small invented vault with the tagged source. Whoever has published with 0.16.0 or earlier should run `ontomark gate` from 0.17.0 on that corpus.
- **An upgrade can refuse.** A corpus that 0.16.0 built may be refused by 0.17.0 with no change of its own. For each name: rename the private page or reword the sentence, make the page public, or allow the name with a reason.
- **Tests.** `crates/ontomark-cli/tests/private_names_cli.rs`: ten tests, each of which failed before the part of the change it covers.

## Note — 2026-12-22 (second): the check covers every name as it is read, and machine outputs mask again

Header unchanged except `verified_commit`. A recommendation, applied after an independent review of the unreleased 0.17.0; the owner has not ruled and may reverse it. It corrects the note above and one decision of 21 December. No text above is changed.

The review found that 0.17.0 had lost a protection: the note of 21 December withdrew the mask of machine outputs, and the check that replaced it read only titles and aliases of four or more characters. A private page's file name, label, slug, three-letter title, and a title that is also a vocabulary word were each masked by 0.16.0 and published by 0.17.0.

- **The mask is back, as a second layer** (`ir::projection`). It writes `[private]` for the names 0.16.0 masked, in the same fields, and also in vocabulary 3 text and inside a longer alias. The staged pages are not masked, as in 0.16.0. An allowed name is not masked. The objections of 21 December to masking stand (it alters public text, and shows where a name was); they weigh less here, because a name that blocks never reaches the mask.
- **Every identifier is checked** (`check::private_names`): title, aliases, label, file name, slug and IRIs, of private pages, journals, retired pages, and the Markdown files the loader leaves out. A name a public page also carries, as any of these, is public. The text read now includes keys, nested values and identifiers.
- **Text is read as it will be read** (`check::published_text`): rendered, with entities decoded, invisible characters removed, Unicode in form NFKC and white space collapsed. `_`, `-` and punctuation separate words. Beside a script without spaces between words, no boundary is asked for.
- **Block or warn.** Names of fewer than four characters, vocabulary words, one-word slugs and one-word names of files that are no page warn (`PRIVATE_NAME_COMMON_WORD`), as other letter cases do. On the visionGraph corpus blocking on them would stop every build. Both kinds are counted, and `validate --show-private-names` lists them.
- **The written files are checked last.** `build` reads back what it wrote before it swaps it in, and refuses on a name that the check of the pages did not report (`PRIVATE_NAME_IN_OUTPUT`).
- **An allow entry is for one page**, by its IRI or path. A shorter private name inside an allowed one is checked. A reason that is empty or null is refused. The markers record the list's digest and number of entries; the list needs a random `key`, so that the digest confirms no guess.
- **One rule for builds that are not for publication** (`Options::not_publishable`). `--no-redact-private-links`, and a profile that turns redaction off, defeated the check, in CI and with `--publish-out` too. They are now marked and refused as the local preview is, and `gate` fails under such a profile.
- **`publish/` has its own marker.** `ONTOMARK_CI` marks a run as CI where no known service does.
- **`validate` quotes no private page** in any format without `--show-private-names`; `PUBLIC_LINKS_PRIVATE` did.
- **What a passing gate still does not prove** is listed in `crates/ontomark-cli/README.md`. The marker is a guard against mistakes: whoever can edit it defeats it.
- **Tests.** `crates/ontomark-cli/tests/private_names_cli.rs`; those for the points above failed on the code before them.

## Re-verification — 2026-12-22 (after the second note)

Re-verified. The governed paths changed for the second note of 22 December 2026 above, and its tests pass. Of ten faults put into the check on purpose, the tests caught nine; the tenth (a wider exemption for identifiers) now has a test and is caught.

## Re-verification — 2026-12-22 (addresses that are not ASCII)

Re-verified. One governed change: with `publication.site_origins` set, a link address with a non-ASCII character among its first bytes stopped the build with a panic. It is now read like any other. The decision is unchanged.

## Note — 2026-12-22 (third): what the check still let through

Header unchanged except `verified_commit`. Applied after a second independent review, before 0.17.0 is tagged; the owner has not ruled and may reverse it. No text above is changed.

- **The last scan has a narrower exception.** A mention of a private name in another letter case is a warning, and it used to excuse the exact name in every written file. It now excuses it only in a slug or label the build makes from that same frontmatter value, path part or page id. The slug of a public page is excused too, and the slug the build makes from its title for a link. A mention in prose excuses nothing. A corpus that built before can therefore be refused, with `PRIVATE_NAME_IN_OUTPUT`.
- **Withheld names include their regular English plural or singular** (`-s`, `-es`, `-y`/`-ies`), in messages and in paths. Other endings, irregular plurals and other languages are not covered. The check of public text is unchanged: a plural there still does not block.
- **What may be quoted is decided over the whole corpus** (`private_names::Withholder`). `validate`, `gate` and `build` withheld the names of the vaults they had been given; a finding could quote a private page of the vault that was not selected, or a retired page. `gate` also withholds what its conflict and reasoner checks quote. When the other vault or the retired list cannot be read, everything is withheld.
- **A reason must say something, and a key must be the corpus's own.** Fillers (`x`, `ok`, `just a test`) and the name itself are no reason. A key that repeats a block or counts up or down is refused, and with it the key that the README showed until now. A key copied from anywhere else cannot be recognised; the README says not to.
- **New random cases weekly.** `scripts/redactor-search.sh` prints its seed, and the workflow `redactor-search` runs it. The property in the test suite keeps its fixed cases.
- **Declaring CI** has its own section in `crates/ontomark-cli/README.md`: `ONTOMARK_CI=1` where a service sets none of the known variables.
- **Tests.** `private_names_cli.rs`. Those for the last scan, the plurals, the gate and the reasons failed on the code before them. The tests for the pages of `--publish-out` and for a public page's path cover code that had none, and each fails when that code is taken out.

## Re-verification — 2026-12-22 (the private-name check, third round)

Re-verified. The governed paths changed for the third note of 22 December 2026 above, and its tests pass. Five faults put into the changed parts on purpose were each caught.

## Note — 2026-12-22 (fourth): the last scan's exception was too wide

This corrects the third note, before any release had it. As first written, the exception skipped a whole text for every private name when one part of an address in it was the slug of any public page. Nearly every note page has such an address, so the last scan no longer read them. The check of the pages, which comes first, was not affected.

- **An excuse is for one name in one place.** The slug, or the value the build re-cased, is taken out where it holds the name, and the rest of the text is read again. Nothing with fewer letters and digits than the shortest name that blocks can excuse a name; a title in a script a slug cannot keep makes an empty one.
- **What the scan reads is tested.** `the_last_scan_reads_nearly_every_text_it_is_given` puts a private name into every text of a built bundle whose public pages are called what addresses are made of. It fails when more than one per cent of them hide it, or any note page does. It fails on the exception as first written.

## Note — 2026-12-23: a private name across the edge of a public slug

The exception of the fourth note takes a public slug out of a text and reads the rest again. That also broke a private name that is partly in the slug and partly beside it, as `wharf pier` is in `/wharf-pier-old-wharf pier`, so the last scan missed it. The check of the pages was not affected.

- **The name is now counted too.** The scan compares how often it finds the name in the text with how often it finds it when a separator stands at both edges of each slug. More in the text means a name across an edge, and the build is refused. Each reading of the text is compared by itself, and the separator is a character that the name does not have.
- **A slow second opinion is kept.** `check/private_names/crossing.rs` decides the same question without the scan's code and compares the two over random texts, in the test suite and, over new ones, in the weekly `redactor-search`.

## Re-verification — 2026-12-23 (a name across the edge of a slug)

Re-verified. The only governed change since the previous verification makes a test module in `crates/ontomark-compile/src/build/redact.rs` visible to the test described in the note above.

## Note — 2026-12-23 (second): one edge must not make up for another

This corrects the note above, before any release had it. Two things were wrong with counting the name. A slug that is followed directly by a link, by bold text or by a character that is not seen can hide its own match; the separator brought that match back, and the gain made up for a name lost at another edge, or at the same one. And a label that is the whole text was refused when its private name had all three separators in it.

- **The place decides, not the number.** The scan puts a separator at the edges and finds where each of them stands in the text as it is read. A name with one inside it lies across an edge, and the build is refused. Where a separator changes the reading in another way, as between a letter and its accent, the edges are tried in smaller groups, and the number of matches decides only for one edge alone.
- **The separator is a private-use character.** It ends a word as a slash does, but it is not punctuation and so does not make or end emphasis. A slug or label that is the whole text has no edge, and is let through.
- **The slow second opinion now reads markup.** Half of its random texts are made of emphasis, tags, links, entities, `%XX` and characters that are not seen. No crossing was missed and nothing was refused without cause in 2,000,000 random texts of both kinds (seeds 42 and 43), of which 76 were left out for the known limit below. That is a search and no proof.
- **Cost.** The edges of a name's slugs go into one copy of the text, so most texts are read twice more for each excused name: once without its slugs, as before, and once with the separators. On a real corpus the CPU time of a build does not measurably change. On one page with 300 excused slugs of 300 private names, the scan took 22 s of CPU before edges were looked at, 60 s with the count of the note above and 41 s now; with one slug 300 times it took 0.15 s, 0.28 s and 0.23 s (debug build).
- **Known cost: slugs each followed directly by an accent.** There every separator changes the reading, so the smaller groups go down to single edges. With the count of the note above and now, in CPU seconds of a debug build: 20 lines 0.03 and 0.8, 100 lines 0.12 and 20, 300 lines 0.37 and 197. In a release build 300 lines take 0.01 and 5.3. It slows the scan and changes no result. When one text needs 200 groups, the build warns on stderr with the file and that number, and goes on.
- **Known limit, not changed here.** The `0` that is read in place of a slug can join the word behind it when the slug's part of the address ends in a hyphen and markup follows, and a name that begins with that word is then not found.

## Note — 2026-12-23 (third): one edge alone is judged by place too

This corrects the second note of this date, which is on `main` and in no release. That note said that the place decides and not the number, but for one edge alone the number still did. With a private `café old cafe`, a public title `Zinc Café Old Cafe` and the text `/zinc-café-old-cafe` + U+0301 + ` old cafe`, the accent makes one letter with the end of the slug. The separator parted the two, the match across the edge was lost, the slug's own came back, and the name passed.

- **Accents are taken apart before the two readings are compared.** A separator between a letter and its accent then has a place of its own, inside that letter, and a name that has the letter lies across the edge. No smaller groups are needed for it.
- **Where the reading changes in another way, the change has a place.** It runs from the first difference to the last. A match that reaches into it is refused for one edge alone, and sends several edges into smaller groups. No number of matches decides anything now.
- **The random texts have accents.** A third of them have letters with an accent, written as one character or as two, and an accent directly behind a slug. Over 3,000,000 texts (seeds 42, 43 and 44) there were 21,719 names only across an edge, 12,253 of them in a text with a combining accent. None was missed and nothing was refused without cause; 71 texts were left out for the `0` below. The rule of the second note fails on each of the three seeds.
- **Cost.** This replaces the known cost of the second note. In a release build, 300 lines with an accent behind a slug took 5.2 s of CPU and take 0.01 s; 600 lines took 21.8 s and take 0.02 s.

**Known limits.**

- The `0` that is read in place of a slug, as the second note has it. Not changed.
- Smaller groups are still slow where many are needed: a slug with a hyphen and a character that is not seen in front of it, as in `x-` + U+200B + `old-wharf-pier.md`. In a release build 300 such lines take 6.4 s and 600 take 25 s; before this note, 5.7 s and 24 s. The build warns, as the second note says.
- Where a separator changes a reading in two places, a name that lies between them is refused, though it may cross no edge. The random texts showed no such case.
- The search is no proof. It covers the shapes that its generator makes.

## Note — 2026-12-23 (fourth): two known limits, stated in full

This corrects the known limits of the second and third notes of this date. Only the text changes; the scan does not.

- **The `0` hides more than those notes say.** The scan reads a `0` in place of a slug, and a `0` is a digit: a name directly beside it, with nothing that is read in between, looks like a part of a longer word and is not found. The notes named only a slug's part of an address that ends in a hyphen, with markup behind it. No hyphen is needed, and it happens in front of a slug as well as behind it. In a script that is written without spaces, a neighbouring letter does not hide a name, but the `0` that replaces that letter does. With a private `wharf pier` and a public title `Zinc 港 Wharf Pier 港`, the text `/zinc-港-wharf-pier-港**wharf** pier` passes. So does `wharf pier` + U+200B + `港-wharf-pier-zinc.md`, where the public title is `港 Wharf Pier Zinc`. With a space in between, both are refused.
- **That name stands beside the slug, not across its edge.** The rule for edges of the second and third notes does not look for it.
- **A second shape needs many smaller groups:** a slug followed directly by two combining marks that change places when they are read, as U+0301 and then U+0316. In a release build 300 lines of it take 4.4 s of CPU and 600 take 18 s. It stands beside the shape with a hyphen and U+200B in the third note. The build warns about both, and the result is the same.

## Re-verification — 2026-12-26 (clippy 1.101)

Re-verified. The only governed change since the previous verification replaces a closure in `crates/ontomark-compile/src/build/page_api.rs` with the value it gave, as clippy 1.101 asks. No output changes.

## Note — 2026-12-27: a name is judged by its place in the text as it is read

This is the rule by which the last scan excuses a name inside a public page's slug. It stands in place of the rules for edges, separators and neighbours in the notes of 23 December 2026. One rule for every kind of text is easier to reason about than several with special cases: a name has a place, a slug has a place, and the one is inside the other or it is not.

**The rule.** A private name is excused only where the text itself, as it is read, shows it wholly inside a public slug. The scan knows where a slug stands in the text as written (`known_places`). To learn where it lies in what the text reads as, it reads one marked copy, in which the first and the last letter of each slug are swapped for another of the same kind: an ASCII letter for an ASCII letter, a digit for a digit, any other letter for one that is not ASCII. All else stays, every hyphen, full stop and `_` included, and the slug is as long as before. (A letter with an accent becomes a letter and an accent. The two limits on length, 32 for a link's scheme and 63 for a part of a mail address, are for ASCII alone, so they never meet one.)

- **The copy says where, and nothing else.** The two readings line up when, with accents taken apart, they have the same characters in the same places but for a start mark and an end mark in turn, each for a letter. From the one to the other the original must then spell a slug that was marked, with only a space or the slug's own marks between its words. If the readings do not line up, the slugs are tried in halves; one that does not line up alone excuses nothing.
- **No name is looked for in the copy.** `check/private_names/places.rs` keeps the copy's text to itself (`Marked`) and gives out places in the original only. So a letter that is swapped in cannot complete a private name. It can change how the copy is read, and with that where a slug is placed: see the first known limit.
- **Without a place there is no excuse.** A place can only take a name off the list of those that are refused. No place, or places that disagree, take none off.

**Several slugs in one text.** One copy marks them all. A slug's place in the source ends where the address part ends, so two places never overlap there: a public slug inside a longer part is no place, and a longer slug that holds a shorter one is one place. In a reading two slugs can touch. A start mark is never an end mark and they must come in turn, so touching slugs keep their own edges, and what lies between a start and an end must spell one slug. A name that lies in two slugs is in neither. Where two slugs of a text have the same letters and it is not clear which one stands there, the shorter place counts.

**The whole text.** A text of one line that is itself a public value, or a slug, with or without `.md`, `.json` or `.html` behind it, needs no copy: all that a reading shows in front of that extension is the text's own.

**Edges.** The marks are on the first and the last letter or digit. A hyphen, a full stop or a `_` outside them is not in the place, so a private name that begins or ends with that very mark is refused. A slug in which a code leaves one letter has no place. Nor has one that begins or ends with a character read as more than letters, as `½`. The accents of the last letter are in the place when they are the slug's own; a letter that an accent from outside is read into is not.

**A code in front of a slug.** `%3a-old-pier`, `&#58-old-pier` and `&copy-old-pier` take the slug's first characters. Not every reading decodes them, so there is one copy with the mark behind such a code and one with a letter, `j` or `k`, in place of its first character. Neither letter is a hexadecimal digit, and none of the HTML names that are read without a `;` begins with one or goes on with one from another such name. A test runs all of them, and every name with its `;`, through both copies: with the mark on the first letter nothing is a reference, and with the mark behind a reference it stays the same one. Where a `;` ends a longer name, as in `&gtcir;`, the copy does not line up. A slug that is all code, as `&#xfacade;`, shows no letter where it is decoded, so nothing is excused there; where it is not decoded it lines up.

**What the copy keeps: an argument, not a proof.** Length, punctuation and the kind of each character decide most of what Markdown, HTML and `%XX` make of a text, and the copy keeps all three. What depends on the letters themselves is the name of an HTML element, a reference, a link's label and the letters of a code. Where one of them changes the reading, the two normally differ in more than the marks, and nothing is excused. They need not: the first known limit is a class of texts in which they line up all the same. What bounds it is the spelling check, which takes nothing for a slug but the words of one that stands in the same text.

**Tests.**

- `places/tests.rs` tests the placing step alone. Over random texts, each place it gives is the one that a slow search finds for that slug, or it gives none.
- `crossing.rs` keeps the slow check of the whole scan, and leaves no text out. A second search puts 48 slugs into 86 kinds of surroundings with 26 neighbours. What it wants comes from the same text with the name inside the slug spoilt: a name that is still found stands outside the slug.
- A third test makes copies by hand and asks for each condition of "line up" alone.
- With seeds 42, 43 and 44, 3,000,000 texts for each of the three searches: no name was missed and no slug had a wrong place. In the slow check of the whole scan, 15,592 texts had a name only across an edge and 25,202 only directly beside a slug whose edge is a hyphen or an unspaced letter. In the search over surroundings 828,936 texts had a name outside the slug, and each was refused. The placing step gave 12,720,080 places. In that last search every copy lined up; the tests with named cases cover a copy that does not.
- This is a search and no proof. It covers the shapes that its generators make.

**Cost.** Most texts are read once more for each excused name. With a code in front of a slug they are read twice more, or three times where both kinds of code are there. A text that is a slug or a value as a whole is not read again. In a release build, in seconds of CPU at 300, 600 and 1,200 lines:

| Each line has a slug | 300 | 600 | 1,200 |
|---|---|---|---|
| in an end tag, `<i></old-wharf-pier>` | 0.02 | 0.03 | 0.05 |
| behind `%`, `x%2d-wharf-pier.md` | 0.02 | 0.03 | 0.05 |
| behind a hyphen and U+200B | 0.02 | 0.03 | 0.05 |
| that is an element's name, `<b>x</strong>` | 2.2 | 8.7 | 35 |
| in a label defined in another letter case, `[x][old-wharf-pier.md]` | 2.2 | 8.6 | 35 |

**Known limits.**

- **Nested reference links.** Where reference links stand inside one another and their labels resolve differently in the text and in the marked copy, the two can line up although the slug is not what the text shows in that place. The words shown there are then excused. They can only be the words of a public slug that stands in the same text, because a place must spell that slug; a name with any other word is not excused. The build's first check, which reads the pages and excuses no slug, refuses such a text in a page.
- **Slow pages.** Hundreds of slugs that cannot be placed make a page slow: a public slug that is also the name of an HTML element inside a line, as in `<b>x</strong>`, or a link's label that is defined in another letter case. Each is tried alone in the end, so the time grows with about the square of their number, with or without a private name that nothing excuses. The build warns after 200 readings, and the result is unchanged.
- A name inside a slug that cannot be placed is refused, though nothing stands outside it. The way out is a line of the allow list.
- A part of an address that begins or ends with a character read as more than letters, such as a vulgar fraction or an enclosed number, is not excused. Slugs that are made from titles are ASCII, so no page is affected.
- A slug that `known_places` excuses and should not, and a reading that differs from what the site shows, are outside this rule.

## Re-verification — 2026-12-30 (the embedding endpoint)

Re-verified. The only governed change since the previous verification is in `crates/ontomark-cli/src/main.rs`: `ontomark build --help` no longer shows the value of `ONTOMARK_EMBED_ENDPOINT`. The version switch, the write path and the private-name check are unchanged.
