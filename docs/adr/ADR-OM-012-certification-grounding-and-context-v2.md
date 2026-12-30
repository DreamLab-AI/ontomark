---
id: ADR-OM-012
title: Certified keys are never patched, questions are graded for coverage, and the v2 context is generated and closed over the page API
date: 2026-11-04
decision_status: accepted
implementation_status: complete
activation_status: live
supersedes: []
superseded_by: []
verified_commit: 82351dc3eb49071a2f03355fa74e603555de183d
verified_paths: [crates/ontomark-ingest/src/certification.rs, crates/ontomark-ingest/src/accept.rs, crates/ontomark-ingest/src/judge.rs, crates/ontomark-ingest/src/coverage.rs, crates/ontomark-ingest/tests/certification.rs, crates/ontomark-ingest/tests/coverage.rs, crates/ontomark-cli/src/ground_cmd.rs, crates/ontomark-cli/tests/conformance.rs, crates/ontomark-compile/src/input/okf.rs, crates/ontomark-compile/src/ir/model.rs, crates/ontomark-compile/src/build/page_api.rs, crates/ontomark-compile/src/build/okf.rs, crates/ontomark-compile/src/build/mod.rs, crates/ontomark-compile/src/write/edit.rs, conformance/fixtures/estate-small.golden/MANIFEST, crates/ontomark-compile/src/build/attribution.rs, crates/ontomark-parse/src/certification.rs, crates/ontomark-cli/src/ingest_cmd.rs, crates/ontomark-compile/src/ir/projection.rs, crates/ontomark-ingest/src/lib.rs, crates/ontomark-compile/src/check/v3/stamps.rs, crates/ontomark-write/src/actor.rs]
owner: jjohare
review_trigger: the first `verified` stamp written with `keys`; a release that the visionGraph publisher pins; a second actor kind admitted as human; a page API consumer that cannot take the added `certification` field
repo: ontomark
evidence_class: source+test+runtime
acceptance_boundary: released as ontomark v0.8.0 (GitHub release assets built by CI; crates ontomark-compile 0.7.0, ontomark-ingest 0.2.1, ontomark-profile-estate 0.8.0, ontomark 0.8.0 on crates.io), pinned by the visionGraph publisher and served by narrativegoldmine.com on 2026-11-04; corpus-visiongraph golden re-captured at the release
amends: [ADR-OM-003, ADR-OM-010]
---

# ADR-OM-012 — Certified keys are never patched, questions are graded for coverage, and the v2 context is generated and closed over the page API

## Context

NVIDIA's auto-ontology (Apache-2.0) compiles database metadata into business
terms that people then certify. Two of its ideas carry over to ontomark (VisionFlow
ADR-2023 records the full comparison):

1. **Certification per field.** `name_certified`, `description_certified` and
   each attribute's `certified` flag survive recompilation (`dal/terms.py`, the
   upsert keeps a certified field). The term's state is derived:
   `certified` / `partial` / `pending`.
2. **An answerability check.** `check_answerable` grades a question by the share of
   its entities that the ontology covers and names the uncovered ones, so an agent
   asks for clarification instead of guessing.

Ontomark records human review only as page-level `verified` stamps (OKF trust
block). Ingest starts every value at `CONFIDENCE = 0.5` and `METHOD = "inferred"`
(ADR-OM-003), but nothing records which keys a reviewer confirmed. A re-ingest can
therefore extend a reviewed key.

Separately, the JSON-LD context drifted. `ontomark build` writes one document to
`context/v1.jsonld`, `api/schema/context.jsonld` and `ns/v2.jsonld`. That document
maps relation keys, but leaves most page API keys unmapped (`id`, `classIri`,
`definition`, `subClassOf`, `entityType`, `qualityScore`, `wikilinks`, …). It also
coins `vc:<key>` for every scalar, even one whose vocabulary property is something
else (`domain` is `vc:sourceDomain`). visionGraph's publisher covered this by
copying a stale hand-written `ns/v2.jsonld` over the generated file, so two
different contexts carried one name (visionGraph ADR-VG-009).

## Decision

1. **A key is certified when a human `verified` stamp covers it.** A stamp without
   `keys` covers the whole page. A stamp with `keys: [..]` covers only those keys.
   Only `human:<npub>` actors certify, and the stamp must carry `at`.
   `ontomark-ingest`'s `is_human_actor` and `ontomark-compile`'s `Actor::is_human`
   are pinned together by a conformance test over a shared table of actors.

   > **Amended 2026-11-25 by ADR-OM-014; this text is kept as decided.** Under
   > vocabulary 3 only a `verified` stamp by `did:nostr:<64 hex>` certifies,
   > provided the attribution roster resolves that key to `kind: human`. A key
   > resolves to a principal's kind only when it is the principal's own key
   > (its canonical `did` or one listed under `also`). An instrument, swarm or
   > process key filed under a human principal keeps its own kind, so it never
   > certifies. The old `human:<npub or label>` spelling does not certify under
   > vocabulary 3 at all: it is an `INVALID_STAMP` error, and with no roster
   > nothing certifies. Under vocabulary 2 the roster is not read and this
   > paragraph's rule stands unchanged. The conformance table now pins only the
   > `human:` prefix rule, which is the vocabulary 2 rule. See
   > "Re-verification — 2026-11-25".

2. **Ingest never adds a value to a certified key.**
   - `accept` reads certification from the note itself, never from the host's
     request. It runs the check before the unknown-key check and withholds the
     proposal with the new reason `certified`.
   - `accept_source` and `accept_judged` go through the same path.
   - `suggest_fields` never offers a certified key.
   - A certified key is still offered to the model in `plan`. Its proposals are
     withheld, which shows where the model disagrees with reviewed content.
   - The key name comes from `Options::verified_key` (default `verified`).
3. **The page API reports certification.** Every page document gains
   `certification: {state: certified|partial|pending, keys}`.
4. **Coverage grading.**
   - `Vocabulary::coverage` / `Ingest::coverage` and `ontomark ground <NAME>...`
     ground each distinct name a question mentions with ingest's own tiers.
   - Each name lands in exactly one bucket: grounded, unclear (ambiguous or an
     initials conflict) or uncovered (with near-miss suggestions).
   - `coverage` is grounded / distinct names. It is `null` when no names are
     given, because `0.0` would read as "the corpus has nothing".
   - Name extraction is the host's job.
   - `ground` reads the knowledge vault only.
5. **Context v2 is generated and closed.**
   - `okf::context_v2` is written to `context/v2.jsonld` and to `ns/v2.jsonld`.
   - Every page API key has a term, enforced by a test. Scalars use their
     vocabulary `owl:` property and datatype. Link objects `{id, label}` are
     nodes. `certification` and `provenance` have scoped contexts.
   - `context/v1.jsonld` and `api/schema/context.jsonld` keep their exact bytes,
     because a versioned URL does not change.

## Consequences

- **Page API bytes change for every page.** The legacy-parity golden was
  re-blessed in a targeted way (MANIFEST `reblessed_note_3`): only page documents,
  `ns/v2`, `context/v2` and the generation markers changed. `ontology.ttl`,
  `context/v1`, `publish/` and the verbs are byte-identical.
- **No triple changes, measured two ways over the 9,609-page visionGraph
  corpus.**
  - Same vault: this branch, ontomark `main` and v0.7.3 produce the same
    `ontology.ttl`, and the same inferred, scaffold and prose indexes once
    `generated_at` is masked.
  - Same binary (v0.7.3): visionGraph `main` (vocabulary v1) and the v2 branch
    produce the same file set. Only the two generation markers and `okf/index.md`
    differ, by `vocabulary_version` 1 → 2 and the content digest. No artefact names
    the `context/v2` URL.

  So VisionFlow ADR-2022's corpus history records nothing from this change.
- **Day-one effect: one page.** *Fungible Token* already carries a whole-page
  human stamp, so it becomes fully certified:
  - `accept` withholds every proposal for it as `certified`;
  - its page API document reports `state: certified`.

  No page carries `keys` yet. The only write path is
  `ontomark edit --set 'verified+={by: human:…, at: …, keys: [..]}'`, run by a
  human. No bulk certification is possible or intended.
- **`ground` costs a vault load:** about 3.7 s cold over visionGraph. An agent
  should batch a question's names into one call.
- **Consumers that build `ClassRecord` with a struct literal must add
  `certification`.** This is a breaking change for a 0.x minor release.
- **Activation needs:**
  - an ontomark release;
  - the visionGraph publisher bumping `ONTOMARK_RELEASE_TAG` and
    `ONTOMARK_SHA256`;
  - `context/v2.jsonld` added to the publisher's required-artefact gate and to
    `quartz/scripts/check-urls.sh`.

  Until then v0.7.3 serves `ns/v2.jsonld` as a copy of v1, because the stale
  static override is gone.
- **`corpus-visiongraph` golden hashes** must be re-captured at that release.

## Open questions

- Review freshness is now specified by ADR-OM-013: changed bound values become stale; historical protection remains. The original v2 certification field continues to describe that protection.
  The explicit `review-binding` command prepares a digest without recertifying or writing a stamp.
- `ground` grades names lexically. An embedding tier (RuVector, already in the
  estate) would catch paraphrases. It would also make the grade
  non-deterministic, which this ADR avoids.

## Verification

- `cargo test --workspace`, `cargo clippy --workspace --all-targets -D warnings`,
  `cargo doc --no-deps` (ingest, compile) with `-D warnings`, and
  `cargo build -p ontomark-ingest --target wasm32-unknown-unknown`: all pass at
  `ef48510`.
- visionGraph (vocabulary v2 branch), with a page carrying
  `verified: [{by, at, keys: [is-a, enables]}]`:
  - v0.7.3 and this branch both validate with 0 errors and 28,805 warnings,
    unchanged.
  - Both build.
  - `api/pages/fungible-token.json` gives `certification: {state: certified,
    keys: [enables, is-a]}`.
  - No page API key is unmapped in v2.

## Activation (2026-11-04)

- **Released** as `v0.8.0` (`1176316b0`). The release workflow built the static CLI;
  its sha256 is `a1dfb1e913d5fe38b7b694dac82c8e2b44b00699382999a08cf56933c6c10d64`.
  On crates.io: `ontomark-compile` 0.7.0 (the new `ClassRecord` field is breaking),
  `ontomark-ingest` 0.2.1, `ontomark-profile-estate` 0.8.0 and `ontomark` 0.8.0.
- **Pinned and served.** visionGraph's publisher pins v0.8.0 (ADR-VG-009). On
  narrativegoldmine.com, `context/v1.jsonld` keeps its bytes (`452d5ce0…`), and
  `context/v2.jsonld` and `ns/v2.jsonld` serve the same generated document
  (`4da97d77…`, 84 terms including `certification`), byte-identical to a local
  build with the release binary. Fungible Token's page document reports
  `certification: {state: certified, keys: []}`. Of 9,595 page documents, 9,594
  report `pending` and 1 reports `certified`.
- **Golden.** `corpus-visiongraph` was re-captured with the v0.8.0 release build at
  visionGraph `5ba194ae3`.
- **Agentbox** pins v0.8.0 (agentbox ADR-2136). Agents get `ontomark ground` at
  the next image rebuild.


## Re-verification — 2026-11-15

ADR-OM-013 adds explicit freshness without changing v2 context meanings. Keyed,
whole-page, stale and unbound ingest protection pass the certification controls;
CLI export tests confirm legacy API separation and public projection boundaries.

## Re-verification — 2026-11-25

Re-verified at `32b3aacdd9531d06c8c7b256828601364dd34034` (release/v3, 0.10.0)
against `git diff 59e3099..32b3aac` over the governed paths, claim by claim.

1. **Who certifies: amended (see the note under Decision 1).** Humanness is
   now a test the host supplies. `ontomark_parse::certification::assess_with`
   (`crates/ontomark-parse/src/certification.rs:74`) takes it, and `assess`
   still passes the `human:` prefix test (`:38`, `:50`), the vocabulary 2 rule.
   The compiler's `Certification::for_page_under` (`input/okf.rs:481`) and
   `OkfBlock::is_human_verified_under` (`:592`) take the vocabulary. Under
   vocabulary 2 they are `for_page_with` (`:456`) and `is_human_verified_with`,
   the prefix *or* the roster, as released. Under vocabulary 3 they ask
   `Roster::is_human_by` alone, with no roster meaning no certification, and
   `Roster::is_human_actor` is false for a `human:` actor. That resolves through
   `Roster::resolve_principal`
   (`build/attribution.rs:219`), where a registry principal's own keys carry its
   `kind` and a generator keeps its own stated `kind` whatever principal it is
   filed under. The build passes a roster only under vocabulary 3
   (`build/mod.rs:673-677`), on every projection path
   (`ir/projection.rs:647-868`). `Roster::human_dids`
   (`build/attribution.rs:264`) lists every principal of kind human with its
   `also` keys. It also lists any generator that states `kind: human` itself
   and that no principal lists.
   Limits at this revision:
   - Only the CLI sets ingest's vocabulary 3 inputs (`ingest_cmd.rs:537-545`):
     `Options::human_dids` from the roster, and `Options::legacy_human_prefix`
     to `false`. Both default to the vocabulary 2 reading (no roster keys,
     prefix on). The WASM engine accepts both in the options its host passes
     (each has a serde default), but nothing in this repository fills them
     there. A host that does not pass them gets the prefix rule only: a
     `human:` stamp still protects its keys, and a `did:nostr:` stamp does not.
     Whether the Obsidian plugin passes them was not checked; that code is in
     another repository.
   - Under vocabulary 3 a `human:` stamp is an `INVALID_STAMP` error
     (`check/v3/stamps.rs:225-235`) and does not certify: not in the page API,
     not for `UNVERIFIED_STABLE`, not in the roster's own test, and, through
     the CLI, not for ingest. The write engine never read the prefix: a
     `human:<npub>` writer is an alias for that key, judged by the roster like
     any other (`ontomark-write/src/actor.rs`). Every entry point that takes no
     vocabulary still applies the vocabulary 2 rule: `Certification::from_verified`,
     `for_page` and `for_page_with`, `OkfBlock::is_human_verified` and
     `is_human_verified_with`, parse's `assess`, ingest's `Certification::of`,
     `of_with` and `is_human_actor(&str)`, the WASM `review_binding` freshness
     counts, and `input/promotion.rs`. No non-test caller on a version 3 path
     uses one (grep at this revision); a downstream reader must call the
     `_under` forms.
   - `ingest_and_compile_agree_on_human_actors`
     (`crates/ontomark-cli/tests/conformance.rs:359`) pins only the prefix rule.
     Roster humanness is pinned by `attribution.rs`'s unit tests and by
     `vocab_v3.rs::an_instrument_key_does_not_certify_and_an_empty_stamp_is_an_error`.
2. **Ingest never adds a value to a certified key: holds.** `accept` and the
   judged path both read certification from the note, now through
   `Certification::of_under` with `Options::human_dids` and
   `Options::legacy_human_prefix` (`accept.rs:390`, `judge.rs:665`). The withheld reason is still `certified`.
3. **The page API reports certification: holds.** The field is unchanged. It
   is now roster-aware under vocabulary 3 (`ir/model.rs:696`).
4. **Coverage grading: holds.** `coverage.rs` and `ground_cmd.rs` are unchanged.
5. **Context v2: holds.** `okf::context_v2` is unchanged. Vocabulary 3 adds
   `context/v4.jsonld` beside it (ADR-OM-014). The v3-only page keys
   (`validFrom`, `validUntil`, `recallable`, `sources`, `provenance.via`)
   appear only in `api/v3/pages` documents (`page_api.rs`, `build_v3_at`), and
   context v4 maps them. `api/pages` gains no key, and
   `context_v2_has_a_term_for_every_page_api_key` (`page_api.rs:444`) passes.
   `context/v1.jsonld` and the estate-small golden `MANIFEST` are unchanged.

Consequences re-read:
- "The only write path is `ontomark edit --set 'verified+=…'`" still holds for
  adding a stamp. `verified` is not an engine-owned key in `ontomark-write`, and
  `edit` now writes through that engine. Under vocabulary 3 the command as
  recorded, `verified+={by: human:…}`, writes a stamp that fails `validate` as
  `INVALID_STAMP`. The engine's v3 gate refuses that write, because it would add
  an error, so the stamp must name the `did:nostr:` key instead.
- m0002 rewrites the `by` of existing `verified` entries to the principal's
  `did:nostr:` form. It adds no binding (`migrate/m0002/mod.rs`, module docs).
  No bulk certification exists.

Four files are added to `verified_paths` because claim 1 now depends on them:
`build/attribution.rs`, `ontomark-parse/src/certification.rs`,
`ingest_cmd.rs` and `ir/projection.rs`.

### Addendum — the `human:` spelling under vocabulary 3

The two limits recorded above (a `human:` stamp still certifying under
vocabulary 3, and ingest's roster keys coming only from the CLI) are closed as
far as the code allows, and what remains is stated in the claims above. The
vocabulary is now an input: `for_page_under`, `is_human_verified_under`,
`Certification::of_under` and `Options::legacy_human_prefix`. Version 2 is the
default everywhere and reads exactly as released. Re-verified against the
head that carries this addendum, and `verified_commit` below it is that head.

## Re-verification — 2026-12-04

Re-checked at `d5260ec8e74c328f9bb5699f4b40242ee5a2eaff` (0.15.0). `build/okf.rs`,
`build/page_api.rs` and `build/mod.rs` changed only for the vocabulary 3
context: `context_v4` became `context_v5` mapping the time keys to the estate's own `vc:` terms
(ADR-OM-014, amendment of 2026-12-04). Contexts v1 to v3 and the closed v2
context of this record keep their bytes: a full build of the live visionGraph
tree with 0.14.0 and 0.15.0 differs in none of them.

## Re-verification — 2026-12-20

Re-verified. The only governed path changed since `d96037d` is `crates/ontomark-cli/tests/conformance.rs`: the legacy-payload comparison strips the alias key through the new constant `ontomark_compile::bundle::ALIAS_KEY` instead of the literal `"al"`. The keys it strips and the bytes it compares are unchanged, and the test passes (4 of 4). Nothing this record decided about certification or the v2 context depends on it; the v2 and v3 context bytes are also pinned since 2026-12-20 by `conformance/contexts/` (v3 sha256 `c98f55c7…e683ac`, the bytes narrativegoldmine.com serves).

## Re-verification — 2026-12-20 (estate audit)

Re-verified. Three governed paths changed:

- `crates/ontomark-compile/src/ir/projection.rs`: the projection copied a record's vocabulary 3 facts without redaction, so a source `locator` naming a private page reached `ontology.ttl` (`vc:sourceLocator`) and the v3 page API as written. Free text in those facts now goes through the same marker redactor as the body, and an entry whose identity names a private page is dropped whole. The same commit makes a held-back working page private under the version 3 rule (`visibility`) as well as the version 2 rule (`public`). Tested by `conformance/adversarial/` (`crates/ontomark-cli/tests/adversarial_bundle.rs`).
- `crates/ontomark-compile/src/build/mod.rs`: one attribution roster, from the repository root (ADR-OM-011's note of the same date).
- `crates/ontomark-compile/src/ir/model.rs`: source and statement URLs are percent-encoded into valid IRIs.

Nothing this record decided about certification or the v2 context changed: `crates/ontomark-cli/tests/conformance.rs` and `context_v3_pin.rs` pass, and `estate-small`'s published bytes are unchanged.

## Re-verification — 2026-12-21 (page API wikilinks, census)

Re-verified. Governed paths changed since the previous verification:

- `crates/ontomark-compile/src/build/page_api.rs` and `src/ir/model.rs`: a page's `wikilinks` now name the public page an alias resolves to, not the alias's own slug, listed once. A link to an alias of a non-public page keeps its written slug. `ClassRecord` gains `aliases`. The page API's field set, which the v2 context is closed over, is unchanged.
- `crates/ontomark-compile/src/build/mod.rs`: census counts public pages by the fail-closed visibility rule.

Nothing this record decided about certification, grounding or the v2 context changed. The adversarial fixture's recorded hashes moved for `public-anchor` only. The `estate-small` conformance goldens are unchanged: the conformance tests pass without re-blessing. Header otherwise unchanged.

## Note — 2026-12-21: what the v3 context pin guarantees, and the check that binds

Header unchanged. The pin recorded above (`conformance/contexts/`, sha256 `c98f55c7…e683ac`) guards the producer for one vocabulary, the `estate-small` fixture's. A context's bytes depend on the corpus's vocabulary too (the adversarial fixture's v3 context hashes to `dea14b49…`), so a visionGraph vocabulary change would move the bytes at a versioned URL and no test would fail. The binding check is now the corpus's: `ontomark build` reads `ontology/contexts.sha256` when the corpus commits one and refuses with `CONTEXT_PIN_MISMATCH`, writing nothing, if a listed context would change or is not written (`crates/ontomark-compile/src/build/context_pins.rs`). The digests are also recorded in `.generation.json`'s `artifacts`, as before. Tests at the end of `crates/ontomark-cli/tests/context_v3_pin.rs`; `a_vocabulary_change_that_moves_a_pinned_context_refuses_the_build` failed first with the check disabled (the build succeeded). The test's own header now says what its pin does and does not guarantee. visionGraph does not commit the file yet, so its published contexts are not yet bound; adopting it is a one-line commit there.

## Re-verification — 2026-12-21 (publication rule and identifier fixes)

Re-verified. Governed paths changed since the previous verification: `crates/ontomark-compile/src/build/mod.rs` and `crates/ontomark-compile/src/ir/projection.rs`, for the redaction rule, the strict Turtle check and the context pins (the note above). Certification, grounding and the v2 context are unchanged: `context_v3_pin.rs` and `conformance.rs` pass, and `estate-small`'s contexts keep their bytes. Header otherwise unchanged.

## Note — 2026-12-21: a corpus can make its context pins binding

Header unchanged; `verified_commit` is not re-stamped by this note. An independent review found that the corpus pin check described above passed whenever `ontology/contexts.sha256` was absent, and visionGraph commits no such file, so the check did nothing there and deleting the file would switch it off unnoticed.

- **Opting in.** A corpus writes `context_pins: required` at the top level of its `ontology/vocabulary.yaml` (`Vocabulary::context_pins`, never serialised when absent, so no other vocabulary's content digest moves). From then on `ontomark build` refuses with `CONTEXT_PINS_MISSING`, writing nothing, when the pin file is absent or pins nothing (`build/context_pins.rs`). The marker sits in the vocabulary because the vocabulary is what moves the contexts' bytes, so removing it is a change to the very file a review of a context change reads. Without the marker the behaviour is as before. Releases up to 0.16.0 ignore the key, so a corpus can add it before it upgrades.
- **What visionGraph would need to commit:** `context_pins: required` in `ontology/vocabulary.yaml`; `ontology/contexts.sha256` listing, in `sha256sum` format, every context the build publishes (`context/v1.jsonld`, `context/v2.jsonld`, `context/v3.jsonld`, `context/v5.jsonld`, `ns/v2.jsonld`, `ns/v3.jsonld`, `ns/v5.jsonld`, `api/schema/context.jsonld`) at the digests its current release build writes; and a CODEOWNERS entry for both files.
- Tests (`crates/ontomark-cli/tests/context_v3_pin.rs`): `a_corpus_that_requires_pins_refuses_the_build_without_them` and `a_corpus_that_requires_pins_refuses_a_pin_file_that_pins_nothing`, each of which failed first (the build succeeded); the unit test `no_pin_file_is_nothing_to_compare_unless_the_corpus_requires_pins`.

## Re-verification — 2026-12-21 (structural redaction fixes)

Re-verified. Governed paths changed since the previous verification: `crates/ontomark-compile/src/build/mod.rs` and `crates/ontomark-compile/src/ir/projection.rs` (structural redaction; census; the context pin opt-in recorded in the note above) and `conformance/fixtures/estate-small.golden/MANIFEST` (`reblessed_note_6` and `_7`: the mirror's link probe and the census; every certification field of the golden is byte-identical). Certification, grounding and the v2 context are unchanged; the v3 context keeps its pinned bytes (`context_v3_pin.rs`), and visionGraph's published contexts are byte-identical between 0.16.0 and this branch. Header otherwise unchanged.

## Note — 2026-12-21: a required pin file lists exactly the published contexts 

Header unchanged; `verified_commit` is not re-stamped. A recommendation applied under the owner's general instruction of 21 December; the owner has not ruled. Under `context_pins: required` a pin file listing one path passed and left every other context unchecked. It must now list exactly the contexts the build writes: one left out refuses with `CONTEXT_PINS_INCOMPLETE`, one the build does not write with `CONTEXT_PIN_MISMATCH` (`build/context_pins.rs`; unit test `required_pins_list_exactly_the_contexts_the_build_writes`, failed first; `a_corpus_that_requires_pins_refuses_a_pin_file_that_pins_nothing` now also refuses a partial file).

Nothing in the build can stop one commit removing the marker and the file together; that is a repository setting. What visionGraph would commit (parked for the owner, who decides whether to opt in):

- `ontology/vocabulary.yaml`: a top-level line `context_pins: required`;
- `ontology/contexts.sha256`, the digests of `origin/main` `29d6a86` built by this branch:

```text
452d5ce09759911587032b30a6a4cc5270fe130c92b7f658f37631ff9a97160f  context/v1.jsonld
452d5ce09759911587032b30a6a4cc5270fe130c92b7f658f37631ff9a97160f  api/schema/context.jsonld
4da97d7789d98dfe703de43f19e6a6898134562022b3c22361c91c6f28bd3e05  context/v2.jsonld
4da97d7789d98dfe703de43f19e6a6898134562022b3c22361c91c6f28bd3e05  ns/v2.jsonld
c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  context/v3.jsonld
c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  ns/v3.jsonld
fcc787a4986f010ca93157bdd4f6dbaae706269a456dc5b2150fccddf1baf91b  context/v5.jsonld
fcc787a4986f010ca93157bdd4f6dbaae706269a456dc5b2150fccddf1baf91b  ns/v5.jsonld
```

- `.github/CODEOWNERS`: `/ontology/vocabulary.yaml @jjohare` and `/ontology/contexts.sha256 @jjohare`;
- a branch protection rule on `main` requiring a code owner's review (a GitHub setting, not a file).

## Re-verification — 2026-12-21 (tree redactor fixes)

Re-verified after four changes: one publication rule in `ontomark_parse::visibility`; required context pins list exactly the published contexts; redaction by parsed tree, with the published census, validation report and staged index carrying public counts only (estate-small golden `reblessed_note_8`); and documentation. `cargo test -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`, the adversarial bundle and the conformance goldens pass. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Note — 2026-12-21: context pins, one reading of publication, the generation marker. A recommendation; the owner has not ruled

Header unchanged; `verified_commit` is not re-stamped by this note. Applied under the owner's instruction of 21 December; the owner may reverse it.

- **Context pins: sound.** An independent review on 21 December traced the check of required pins end to end: under `context_pins: required` a written context the file does not list refuses with `CONTEXT_PINS_INCOMPLETE`, and a listed one the build does not write with `CONTEXT_PIN_MISMATCH`. visionGraph has still not opted in; that remains the owner's choice (note above).
- **One reading of publication, fixed.** The compiler reads `public` and `visibility` under two YAML readings and publishes only when both say public; the model and the WASM engine used one, so they could only be wider. `ontomark_parse::agreement` (feature `second-reading`, which adds `serde_norway` and builds for `wasm32-unknown-unknown`) is that agreement, and `ontomark-model`'s declarative profile and the WASM engine now call it. The compiler keeps its own `decide_public`, which ANDs the same two readings over the page it has already parsed. The WASM engine no longer infers the vault kind from a `working/` path prefix: the host says which vault it opened (`load`'s `vault`: `knowledge`, `working` or `repository`); with no kind a page is public only under both the knowledge rule and the version 3 working rule (fail closed). The Obsidian plugin is not in this repository: until it sends `vault`, it gets that fail-closed reading. Tests: `crates/ontomark-wasm/tests/vault_kind.rs` (8), `crates/ontomark-parse/tests/agreement.rs` (4), `crates/ontomark-model/tests/publication_agreement.rs` (2).
- **The generation marker.** Its `content_digest` covered every source page, private ones included, so an observer polling the published marker learned when a non-public page changed. It now covers the staged published pages and the vocabulary only; the full-source digest is the build report's `source_digest`. The field's name and format are unchanged; its meaning narrows. Consumers: the Loom (declared digest, presence and format only: no change needed) and visionGraph's `vault.toml` field list (no change needed). The `estate-small` golden's markers are re-blessed.
- **The principle** (ADR-OM-014 note of this date): the renderer is the specification; a reader ontomark models (Quartz, the explorer, Obsidian, the Loom's reading of the marker) is the authority, and a check that runs the real reader decides.

## Re-verification — 2026-12-21 (renderer-as-specification fixes)

Re-verified after these changes: the redactor reads as the public readers do (math, Quartz's anchor rewrite and slugifier, wikilinks and private IRIs removed in code too, exact edit mapping, retired pages, page-IRI rule, the private set); `private-set` and `retired propose`, non-public validation errors named only on request and not blocking publication, and the published marker's digest over published content; two YAML readings in the model and the WASM engine, with the WASM host stating the vault kind; the adversarial fixture, tests and the `estate-small` golden `reblessed_note_9`; and the private set leaving out every spelling a public page carries. `cargo test --no-fail-fast -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`: 79 test binaries, 1,252 passed, 0 failed; after the last of them, the `ontomark-compile` library (650), `adversarial_bundle` (18) and the CLI tests for non-public pages (4) pass; clippy `-D warnings` clean on the touched crates; the wasm32 release build succeeds. The re-verification records that the code matches the notes of this date; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Re-verification — 2026-12-21 (own-origin addresses, unreadable pages, the bound of an IRI)

Re-verified after the redaction and validation changes recorded in ADR-OM-014's note of this date. The certificate, the grounding rules and the contexts are unchanged. The `ontomark-compile` library (654), `adversarial_bundle` (18) and `non_public_pages_cli` (7) tests pass, and the property over 200,000 generated bodies. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made.

## Re-verification — 2026-12-22 (the private-name gate)

Re-verified. The governed paths changed for the gate check described in ADR-OM-014 (note of 22 December 2026). Nothing this record decided depends on it.

## Re-verification — 2026-12-22 (the private-name check, second round)

Re-verified. The governed paths changed for ADR-OM-014 (second note of 22 December 2026). The golden markers gain `publishable`, and one hash list is corrected (note 11 of the golden's manifest). The keyed certification and the generated contexts are unchanged.

## Re-verification — 2026-12-22 (a documentation comment)

Re-verified. The only governed change since the previous verification is a documentation comment in `crates/ontomark-compile/src/ir/projection.rs`.

## Re-verification — 2026-12-22 (the private-name check, third round)

Re-verified. The governed path changed for ADR-OM-014 (third note of 22 December 2026): a build that a finding stops withholds private names of the whole corpus from its message. The keyed certification and the generated contexts are unchanged.

## Re-verification — 2026-12-26 (clippy 1.101)

Re-verified. The only governed change since the previous verification replaces a closure in `crates/ontomark-compile/src/build/page_api.rs` with the value it gave, as clippy 1.101 asks. No output changes.
