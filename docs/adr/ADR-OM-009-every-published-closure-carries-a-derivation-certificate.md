---
id: ADR-OM-009
title: "every published closure carries a derivation certificate an independent checker re-verifies"
date: 2026-10-20
decision_status: accepted
implementation_status: partial
activation_status: live
supersedes: []
superseded_by: []
verified_commit: "96d318973d45be7ec2d57643a478c26f32d1c0fc"
verified_paths: []
owner: jjohare
review_trigger: "a change to the oo-cert/1 format, to the certificate parity rule, or to the public contract of the rdfs-certificate crate"
repo: ontomark
---

# ADR-OM-009: every published closure carries a derivation certificate an independent checker re-verifies

## External findings repair — 2026-11-03

Certificate files now enter the same Staged bundle and generation manifest as the ontology, and share its promotion point. --certificate-out must name a directory below --out (for example site-data/certificate); external, traversing and symlink destinations are refused before publication work. This is an intentional CLI tightening: callers previously using a temporary external certificate directory must use a bundle child. Tests cover actual certified/stamped output and failed promotion preserving both old bundle and old certificate. Consequence comparison now excludes owl:versionIRI generation labels while retaining named semantic differences. No new independent Lean checker run or release is claimed.

## External review reconciliation — 2026-11-02

Source reconciliation at `4b9d15d` confirms the conditional named-closure parity gate (`crates/ontomark-compile/src/build/mod.rs:700-711`). It is a certificate for that defined fragment when requested; neither a proof of factual corpus truth nor an unconditional certificate on builds without the flag. The historical 351,421/731,141/9.5 s receipt above is not a fresh benchmark.

Two external concerns remain. Certificate files are written directly to the requested directory (`build/mod.rs:724-727`) before the bundle's `Staged::promote` (`:1026`); certificate and bundle are not one promotion transaction. Also `crates/rdfs-certificate/src/lib.rs:611-622` excludes blank-node-bearing triples but does not exclude `owl:versionIRI` from consequence comparison. Acceptance needs interrupted promotion/rollback receipts and a version-header-only change control, while retaining genuine named-consequence changes.

- Status: Accepted (owner request of 20 October 2026)
- Implementation: active from v0.6.0. `crates/rdfs-certificate` (published to crates.io as `rdfs-certificate` 0.1.0: the RDFS engine, the `oo-cert/1` writer, the consequence delta), `crates/ontomark-compile/src/certificate.rs` (`spell`, `certify`, `parity`), `build/mod.rs` (`Options.certificate_out`, `CertificateParity`, `CertificateReport`, `Report.certificate`), `crates/ontomark-cli/src/main.rs` (`ontomark build --certificate-out`, exit 2 on parity loss). Tests: `rdfs-certificate` unit and `tests/oo_cert.rs` (runs the checker when `OO_CERT_BIN` is set), `certificate.rs` Whelk-parity test.
- Related: ADR-OM-005 (one producer), VisionClaw ADR-2147 (the same decision for the consumer side: `vault propose` carries the consequence delta; both now consume the one crate), agentbox ADR-2136.

Status mapping 2026-10-31: the record has no date line; 2026-10-20 is taken from its status text ("owner request of 20 October 2026"). the record's `Implementation: active from v0.6.0` is not a checker value. `activation_status: live` follows its word "active"; `implementation_status: partial` is the conservative reading because the record does not say "complete". Owner to confirm.

Verification 2026-10-31: `verified_commit` is this record's own last-modified commit, recorded when the record was moved onto the estate ledger format. It is not a re-verification of the code the record describes, and `verified_paths` is empty, so the staleness gate is not yet armed for this record.

## Context

`ontomark build` publishes `ontology-inferred.ttl`, the EL closure its classifier computes (81,396 subsumptions on visionGraph `1ec5774ad`). Loom serves it, VisionClaw lays it out, agents ground on it, and all of them take it on the classifier's word. Open Ontologies (fabio-rovai/open-ontologies v2.0.1, MIT) showed a cheaper warrant: a derivation certificate, two TSV files naming the rule and premises of every inferred triple, that a Lean 4 checker with a soundness theorem re-derives with no engine and no network. VisionClaw ADR-2147 (20 October 2026) internalised the engine for `vault propose` and measured, on the published corpus, that an RDFS certificate reproduces the classifier's named closure exactly, because this compiler emits restrictions only on the superclass side of `rdfs:subClassOf`. ADR-OM-005 makes ontomark the only producer of published bundles, so a warrant that only `vault` can write guards a path the corpus repository no longer builds with.

## Decisions

1. **The engine is one crate, consumed by both producers.** `rdfs-certificate` takes triples as three N-Triples-spelled terms and depends on no graph library, so it is the same code in ontomark (MIT OR Apache-2.0) and in VisionClaw (AGPL). The upstream format and rule table are kept so that the upstream checker re-checks what the crate writes; the upstream MIT notice travels in the crate as `LICENSE-UPSTREAM.txt`. The checker itself is never vendored, never a build dependency and never built from this repository: its independence from the engine is the warrant. CI and reviewers fetch it as a pinned release asset by tag and sha256.
2. **`ontomark build --certificate-out <dir>` certifies the graph it publishes**, from the very `Graph` that is reasoned and serialised, before any artefact is written. The report gains `certificate` (files, counts, `asserted.sha256`, timing, how to re-check). Without the flag nothing is written and nothing is checked, so the goldens and the bundle contract are byte-identical.
3. **Parity is enforced, not reported.** The certificate's named `rdfs:subClassOf` closure must equal the classifier's `inferred` set or the build is refused with `CertificateParity` (exit 2, the same refusal class as an unsatisfiable class): a generation is never published with a closure its warrant does not cover. Parity is structural today; the review trigger is the emitter placing a restriction or an equivalence on the subclass side, or a definition class whose EL consequences exceed subsumption transitivity. When that day comes the certificate table widens or the invariant narrows to the RDFS fragment, by a new record.
4. **The consequence delta ships in the crate but has no ontomark verb.** Proposals (`propose`, the kind-31402) stay in VisionClaw's `vault` under agentbox ADR-2136's deprecation window, and that is where the delta is shown to the signer. If `propose` moves into the governance adapter, the delta moves with it, by crate dependency and no port.

## Verification (2026-10-20, visionGraph `1ec5774ad+dirty`, checker `oo-cert` v2.0.1 sha256 `68223b4d…`)

- `ontomark build --vault all --certificate-out`: 25.9 s end to end; 351,421 asserted, 731,141 derivations (rdfs11 688,010; rdfs7 43,131); `certified_named_subsumptions` 81,396 = `classifier_inferred` 81,396; certify and write 4.5 s (the 305 MB `derivations.tsv` dominates).
- `oo-cert` on that directory: `{"ok":true,"asserted":351421,"derivations":731141,"theorem":"OOCert.certificate_sound"}` in 9.5 s.
- `cargo test --workspace` with `OO_CERT_BIN` set: all green, including the checker accepting a genuine certificate and refusing a forged line (`first_rejected: 0`), and `whelk_and_the_certificate_agree_on_the_named_closure`. clippy pedantic, rustdoc `-D warnings` and fmt clean. Goldens unchanged.
- The crate's delta was audited cross-vendor under ADR-2147 (one defect, derived-only comparison, fixed before this port and pinned by `asserting_what_was_already_entailed_is_conservative_and_dropping_an_assertion_is_not`).

## Alternatives considered

- A separate `ontomark certify` verb that rebuilds the graph. Rejected: it would reconstruct the projection a second time and could drift from what `build` published; certifying inside the build is the only way the warrant is for the bytes that shipped.
- Vendoring the Lean checker or writing one. Rejected: a checker that shares code or authorship with the engine warrants nothing.
- Keeping the engine inside each repository. Rejected on the owner's question of 20 October: the same code under two licences in two places is the shape that drifts; a permissive crate is consumed by both and attributed once.

## Note — 2026-12-20: one fixture, certified by both producers

The certificate is now checked in this repository's CI rather than skipped. CI fetches `oo-cert` v2.0.1 by tag and digest (`68223b4d…3e532`, the pin visionGraph's publish workflow uses) and runs the tests with `ONTOMARK_REQUIRE_OO_CERT=1`, under which a missing checker fails (`.github/workflows/ci.yml`, `crates/rdfs-certificate/tests/oo_cert.rs`).

`conformance/dual-producer/` records the certificate VisionClaw's legacy `vault` build writes for `conformance/fixtures/estate-small` (VisionClaw `3105227a6`). `crates/ontomark-cli/tests/dual_producer_certificate.rs` certifies the same fixture with `ontomark build` and fails on an `oo-cert` refusal of either certificate or on a digest mismatch: the two `derivations.tsv` must be byte-identical, and the asserted graphs may differ only by the recorded delta. On 20 December both certificates pass `oo-cert`, the 276 derivations are byte-identical, and ontomark asserts 65 more triples than the legacy build (declarations of classes that pages name only as targets), recorded in `only-ontomark.tsv`. Census item 11 (VisionClaw ADR-2147). The header is unchanged: activation of the warrant in visionGraph's publication is that repository's evidence, not this test's.
