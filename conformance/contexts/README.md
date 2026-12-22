# Pinned JSON-LD contexts

`v3.jsonld` is the exact byte content of the version 3 JSON-LD context that
`ontomark build` writes at `context/v3.jsonld` and `ns/v3.jsonld`.
`SHA256SUMS` publishes its sha256 in `sha256sum` format:

```
c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  v3.jsonld
```

## One producer

ontomark is the single producer of the estate's versioned contexts. A context
URL carries a version number so that its bytes never change: a consumer that
caches or vendors `context/v3.jsonld` must be able to rely on getting the same
document from every site and every build. Version 3 is the version 2 context
(ADR-OM-012) plus the `reviewBinding` term and nothing else
(`crates/ontomark-compile/src/build/okf.rs`, `context_v3`).

No other build may write a file at `context/v3.jsonld` or `ns/v3.jsonld`.
VisionClaw's legacy `vault` build (`crates/vault/src/build/mod.rs` in
DreamLab-AI/VisionClaw) still writes both paths, but derives v3 from the
version 1 context, and writes version 1 bytes at `ns/v2.jsonld`, so its files
differ from these under the same URL paths. That build is deprecated
(`docs/DEPRECATION.md`); until it is retired, a pod or site built by it does
not serve the estate's v3 context.

A context changes only by adding a new version. Changing what ontomark writes
for an existing version is a breaking change, and
`crates/ontomark-cli/tests/context_v3_pin.rs` fails if it happens.

## What the test checks

`cargo test -p ontomark --test context_v3_pin` builds the `estate-small`
fixture and requires that:

- `context/v3.jsonld` and `ns/v3.jsonld` hash to the digest in `SHA256SUMS`, and
  so does `v3.jsonld` here;
- the v3 context equals the v2 context plus `reviewBinding`, and is not the
  v1 context plus `reviewBinding`.

The context depends only on the profile's IRI prefixes and the vocabulary's
relation and scalar keys, not on page content. The fixture's v1 and v2 contexts
are byte-identical to visionGraph's, so its v3 is the published one.

## What this pin does not guarantee (21 December 2026)

Because the bytes depend on the corpus's vocabulary, this pin guards **the
producer for one vocabulary**, the fixture's. It cannot see a corpus whose
vocabulary changes: visionGraph adding one relation would change the bytes at
the versioned URL and nothing here would fail
(the adversarial fixture's own vocabulary builds a v3 context with sha256
`dea14b49…`, not `c98f55c7…`).

The check that binds is the corpus's own. A corpus commits
`ontology/contexts.sha256`, in `sha256sum` format, listing the digest each
published context path must keep:

```
c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  context/v3.jsonld
c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac  ns/v3.jsonld
```

`ontomark build` compares every listed path with the bytes it is about to
write and refuses with `CONTEXT_PIN_MISMATCH`, writing nothing, when one would
change or is not written (`crates/ontomark-compile/src/build/context_pins.rs`;
tests at the end of `context_v3_pin.rs`). A corpus makes the pins binding by
writing `context_pins: required` at the top level of its
`ontology/vocabulary.yaml`: from then on an absent pin file, or one that pins
nothing, refuses the build with `CONTEXT_PINS_MISSING`. Without
the marker an absent file means nothing is compared; the digests are still
recorded in `.generation.json`'s `artifacts` for a consumer to compare with
what it already serves. visionGraph commits neither the file nor the marker
yet, so its published contexts are not yet bound.

## Evidence, 20 December 2026

| Source | sha256 of `context/v3.jsonld` |
|---|---|
| `estate-small` fixture, ontomark at this commit | `c98f55c7…e683ac` |
| visionGraph `29d6a86dc`, `ontomark build --profile ontology/profile/profile.yaml --vault all`, released ontomark 0.16.0 binary (asset sha256 `e6270b71…c30ed`) | `c98f55c7…e683ac` |
| `https://narrativegoldmine.com/context/v3.jsonld` and `/ns/v3.jsonld`, fetched 2026-12-20 | `c98f55c7…e683ac` |

## For consumers

Check a served or vendored copy with:

```bash
curl -sf https://narrativegoldmine.com/context/v3.jsonld | sha256sum
# must print c98f55c7fcec50cc2fd74e88d1371f0a105c7536d3b0f0de1270387166e683ac
```

A consumer that builds its own contexts should instead take them from
`ontomark build` at a released tag and compare them with `SHA256SUMS` at that
tag.
