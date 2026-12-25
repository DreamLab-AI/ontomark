# Dual-producer certification

Two programs build the estate's ontology today: `ontomark build` and
VisionClaw's legacy `vault build` (`crates/vault`, deprecated by
`docs/DEPRECATION.md`). Both write an RDFS derivation certificate in the
`oo-cert/1` format (ADR-OM-009, VisionClaw ADR-2147). This directory holds the
legacy producer's certificate for one fixture, so ontomark's tests can certify
the same fixture with both producers and fail when they part (VisionFlow
audit, 20 December 2026, census item 11).

## The fixture and the recording

The fixture is `conformance/fixtures/estate-small` (vocabulary 1, which both
producers read). `estate-small/vault-legacy/` is the output of the legacy
producer, recorded on 20 December 2026:

- VisionClaw `3105227a63aa4f6ce8226af5844e504ad4e14bb1` (`dreamlab-github/main`),
  crates `vault`, `vault-core` and `visionclaw-jev` exported unchanged with
  `git archive` under a scratch workspace root, built with rustc 1.99.1
  (`cargo build -p vault`; OpenSSL headers from the host, no manifest edited);
- run in a copy of the fixture outside git as
  `vault --repo <copy> certify --out <dir>`, which printed
  `2297 asserted, 276 derivations (rdfs11 19, rdfs7 257)` and
  `named closure: 14 certified, 14 from Whelk — identical`;
- `oo-cert.json` is the independent checker's verdict on those files
  (`oo-cert` v2.0.1, asset sha256 `68223b4d…3e532`, the original recording).
  CI replays the same inputs with the digest-pinned v2.2.0 checker. The
  archived verdict stays with its original binary identity.

## What must hold

`cargo test -p ontomark --test dual_producer_certificate` builds the fixture
with `ontomark build --certificate-out` and requires:

1. `oo-cert` accepts both certificates (set `OO_CERT_BIN`; CI sets
   `ONTOMARK_REQUIRE_OO_CERT=1`, under which a missing checker fails rather
   than skips);
2. the two `derivations.tsv` files are byte-identical: both producers warrant
   the same RDFS consequences;
3. every asserted line of the legacy certificate is in ontomark's, apart from
   the `owl:versionIRI` line (it addresses each producer's own graph), and
   ontomark's extra lines are exactly `estate-small/only-ontomark.tsv`;
4. the recorded files still match their own `asserted.sha256`.

`only-ontomark.tsv` is the known difference: ontomark declares every class
that a page names only as a target (`rdf:type owl:Class`, and an
`rdfs:label` where the name is known), 65 triples, which the legacy build
leaves undeclared. Neither producer's closure depends on them. When the
legacy build is retired this directory goes with it.
