# Estate temporal contract (`estate-temporal-v3`)

The single meaning of a time-qualified ontology fact across the estate
(VisionFlow ADR-2022 P1; VisionClaw ADR-2219). The executable reference is the
test described under "Executable check". Any consumer that records or queries
history, including ontomark's typed model (ADR-2015) and VisionClaw's
provenance writer, uses these terms and this rule rather than its own.

`estate-temporal-v3` is the v2 rule with a new RDF binding. The versions,
cases and answers are v2's, unchanged. One thing moved in the file: v2's v1
version carried an inline `validTo`, a shorthand for a valid-time closure, and
v3 has no shorthand, so that close is the explicit closure `c13` (13 closures,
not 12) and every end in the file is a closure. What changed otherwise is the
vocabulary: the clocks and the closing record are now
[memory-ontology](https://github.com/eljeffeg/memory-ontology) by eljeffeg,
licensed [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/), used as
released at tag `v0.4.0` (commit `f548c91`) under its registered namespace
`https://w3id.org/agent-memory/`. Up to v2 the estate defined its own closure
record in `dl:` and used the author's placeholder IRIs; both are retired.
Upstream adopted a closing record that reifies no triple (its PR #5, after our
comment on it) and merged our bitemporal test cases (its PR #6), so the estate's
own closure terms are not needed.

## Model

Two clocks, never merged:

- **Valid time**: when a fact holds in the world.
- **Recorded time**: when the system held the record.

A **version** states one fact (subject, predicate, object) from `validFrom`,
recorded at `generatedAt`. A version never carries an end and is never edited.

A **closure** is a separate record that ends a version on one or both clocks.
A closure on valid time is a world change ("it stopped being true at X"). A
closure on recorded time is a correction ("the record was wrong"). Closures are
themselves never closed. A wrong correction is undone by asserting a new
version, which must carry a later `generatedAt` and so has a different identity.

## RDF binding

Namespaces: `temporal:` is `https://w3id.org/agent-memory/temporal#`; `prov:` is
`http://www.w3.org/ns/prov#`; `dl:` is `https://narrativegoldmine.com/ns/dl#`.
Every `temporal:` term below is defined in memory-ontology's
`ontologies/temporal.ttl`. That vocabulary is version 0.3.0 (its own
`owl:versionInfo`), byte-identical in the tags `v0.3.0` and `v0.4.0`; the
repository release used here is `v0.4.0`, commit `f548c91`.

| Term | IRI | Meaning |
|---|---|---|
| Version | `prov:Entity` and `temporal:TemporalAssertion`, reified classically with `rdf:subject`, `rdf:predicate`, `rdf:object` | One fact, as asserted. The triple is not asserted by the version. A version is recognised by its `rdf:subject`, never by its time predicates. |
| Valid-time start | `temporal:validFrom` | When the fact became true. Inclusive. On the version. |
| Recorded time | `temporal:recordedFrom` | When the version, or the closure, was recorded. Required on every version and every closure by this contract, although upstream's shapes make it optional: the state rule and upstream's reference query need it. A version carries no `prov:generatedAtTime`. |
| Closure | `temporal:Closure`, also typed `temporal:TemporalAssertion` (never `prov:Entity`) | A record that ends a version on at least one clock. It reifies no triple: no `rdf:subject`, `rdf:predicate`, `rdf:object` or `rdf:reifies`. |
| Closed version | `temporal:supersedes` | The version a closure ends. Only a `temporal:Closure` carries it. |
| Clock closed | `temporal:closes` | `temporal:ValidTime` and/or `temporal:RecordedTime`. One or both, never neither. |
| Closure `temporal:validFrom` | on every closure | When the closure closes `temporal:ValidTime`: the valid-time end, when it stopped being true (exclusive). When it closes only `temporal:RecordedTime`: the closed version's own `validFrom`, repeated, as upstream's own data does. Whether a closure closes valid time is read from `temporal:closes` alone, never from whether a `validFrom` is present. |
| Generating activity | `prov:wasGeneratedBy` | The activity that recorded the version or closure. |
| Agent | `prov:wasAttributedTo` | Who is responsible. Every version and closure has one (`agent` in the JSON). |
| Reason | `dl:reason` | Optional free text for application policy. No effect on state. Upstream has no such term. |
| Replacement | none | `replacedBy` in the vector file only: names the version that supersedes a closed one. Informative; no effect on state. |

A closure is the record that *ends* a version, and upstream defines it that way:
the end is read from the closing record, never stored on the earlier one. So a
version never carries `temporal:validUntil` or `temporal:recordedUntil`, which
upstream allows only as a stored copy of the end. A correction that has a
replacement stays a closure plus a separate new version; the new version does
not carry `temporal:supersedes`.

The JSON keys map to RDF as follows.

| JSON key | RDF |
|---|---|
| version `validFrom` | `temporal:validFrom` on the version |
| version `generatedAt` | `temporal:recordedFrom` on the version |
| closure `version` | `temporal:supersedes` on the closure |
| closure `closes` (`"valid"`, `"recorded"`) | `temporal:closes` (`temporal:ValidTime`, `temporal:RecordedTime`) |
| closure `validUntil` (present iff `closes` has `"valid"`) | `temporal:validFrom` on the closure; a recorded-only closure writes the closed version's `validFrom` there instead |
| closure `recordedAt` | `temporal:recordedFrom` on the closure |
| closure `reason` | `dl:reason` |
| closure `agent` | `prov:wasAttributedTo` |

What the writer builds passes memory-ontology's temporal shapes at `v0.4.0`
(this is the claim; it is not made for data read back from a store, because
Oxigraph 0.4 returns `xsd:dateTimeStamp` literals as `xsd:dateTime`, which the
shapes reject). It uses classic reification (`rdf:subject`, `rdf:predicate`,
`rdf:object`) because the estate's stores have no RDF 1.2 triple terms. The
shapes read asserted types only, so a version is typed `temporal:TemporalAssertion`
and a closure is typed both `temporal:TemporalAssertion` and `temporal:Closure`,
and a superseded version must be in the data being validated. The claim is
checked on [`fixture-v3.ttl`](fixture-v3.ttl) (below).

Versions and closures share `temporal:validFrom` and `temporal:recordedFrom`, so
a reader must not count versions by those predicates: it recognises a version
by `rdf:subject` (and `prov:Entity`), and a closure is never a `prov:Entity`.
A replacement for a closed version is a separate new version that does not carry
`temporal:supersedes`: upstream reads a supersession with no `temporal:closes` as
a valid-time close, which would double-close the version.

The temporal terms are for assertion-versions and closures only. Upstream gives
`temporal:validFrom` and `temporal:validUntil` the domain
`temporal:TemporalAssertion`, so ontomark's published ontology and JSON-LD
context use its own `vc:validFrom` and `vc:validUntil` for a page's or an
axiom's authored time, and never the `temporal:` pair.

Identity does not change. A version id hashes subject, predicate, object,
`validFrom`, `generatedAt` and agent; a closure id hashes the version, the clock
short names (`valid`, `recorded`), `validUntil` and `recordedAt`. No
memory-ontology IRI is an input, so the move left every id as it was.

Every temporal literal (`temporal:validFrom`, `temporal:recordedFrom`, on
versions and on closures) is `xsd:dateTimeStamp`, as upstream's shapes require.
All are canonical UTC, second precision, `Z` suffix. The JSON keys
(`validFrom`, `generatedAt`, `validUntil`, `recordedAt`) are names in the vector
file, not RDF terms.

In the JSON, `closes` lists `"valid"` and/or `"recorded"`, standing for the two
`temporal:` clocks.

## The state rule

Let `t` be a valid-time instant and `r` an optional recorded-time cut
(`recordedAsOf`). A version `v` is in `state(t, r)` if and only if all of:

1. `v.generatedAt <= r`, or `r` is absent;
2. `v.validFrom <= t`;
3. no closure of `v` that closes recorded time has `recordedAt <= r`;
4. no closure of `v` that closes valid time has `recordedAt <= r` and
   `validUntil <= t`.

When `r` is absent, every closure applies (`recordedAt <= r` is taken as true).
Several valid-time closures on one version each exclude independently, so the
effective end is the earliest `validUntil` among those that apply; a later
closure cannot extend an interval. The `validTo` reported in an API row is that
effective end.

Consequences the vectors exercise: a close recorded after the cut is invisible
to it; a recorded-time close removes the version at every valid instant; a
closure on both clocks applies each part by the same clause as a closure on one;
both boundaries are inclusive for recorded time (`<=`) and the valid end is
exclusive (`validUntil <= t` excludes).

## Writer rules

1. **Half-open intervals.** A version is valid from `validFrom` inclusive to the
   effective end exclusive. Ending one version and starting its successor at the
   same instant leaves exactly one current, never zero or two.
2. **Append only in operation.** Ending a version adds a closure. There is no
   runtime path that edits or deletes a version or a closure, and a closure is
   never closed. Expiry and retraction are closures, not a second mechanism.
   The two named exceptions are an operator-approved refit of the contract
   itself, recorded in the decision record and not in the data, and erasure
   (VisionClaw ADR-2102).
3. **Two clocks, never merged.** As-of queries filter on valid time, and
   optionally on recorded time for a knowledge cut. Replication and sync order
   use recorded time (or their own sequence), never valid time. An as-of answer
   can change later, when a late edit or a backdated close is recorded.
4. **Reasoning sees one instant.** A reasoned view at `t` is built by
   projecting `state(t, r)` and saturating that projection. A reasoner is never
   run over the union of versions.

Version identity includes recorded time: it is derived from subject, predicate,
object, `validFrom`, `generatedAt` and agent, so a re-assertion or a
reinstating version never takes the identity of an earlier one. A closure's
identity is derived from the version, the clocks, `validUntil` and `recordedAt`, under the
agent.

## Out of the contract

- Federation tombstones: cache eviction of received copies, not a temporal fact.
- Erasure (VisionClaw ADR-2102).
- A page left `public: true` but `status: deprecated` receives no closure.
- Where a correction's replacement starts. The rule does not decide whether the
  replacement's `validFrom` is backdated to the original's (as `v7` is) or set
  to the correction time; that is a data choice for the writer.
- Query syntax. SPARQL, SQL or code are consumers' choice; the rule above is
  normative and the vectors are the test.

## Vectors

[`vectors-v3.json`](vectors-v3.json) holds versions, closures and expected
`state(t, recordedAsOf)` results. A conforming implementation returns exactly
the expected version ids for every case. Its first three versions and nine cases
are those of v1 and keep their answers. Further cases cover a backdated close
queried either side of the moment it was recorded; a correction with and
without a replacement; a closure on both clocks; two valid-time closures on one
version; a wrongly corrected fact reinstated by a new version with the same
subject, predicate, object and `validFrom` but a later `generatedAt`; an absent
`recordedAsOf`; and the boundary instants.

Three further groups pin readings that the first cases left open:

- **Versions are not keyed.** Two concurrently valid versions with the same
  subject and predicate (`rdfs:subClassOf` is multi-valued) are both in state;
  an implementation that keeps the latest version per subject and predicate
  fails. A re-assertion of the same subject, predicate and object is a second
  version, and both are in state; an implementation that deduplicates by triple
  and keeps the latest `generatedAt` fails.
- **The reported end.** A case may carry `expectValidTo`, a map from version id
  to the `validTo` the rule above reports (`null` for none); only the ids it
  lists are pinned. The end is the earliest `validUntil` among the valid-time
  closures that apply at the cut, so an implementation that reports the
  first-recorded or the last-recorded closure's end fails one case each. Files
  and harnesses that predate `expectValidTo` may ignore it, but then do not pin
  the reported end.
- **Both clocks need no vector of their own.** A closure on both clocks
  removes the version at every cut that sees it (`recordedAt <= r`), and at
  every other cut neither part applies, so the version is out of `state(t, r)`
  either way and the valid part's `validUntil` is never reported for it. An
  implementation that treats a both-clocks closure as recorded-only is
  therefore indistinguishable in this contract, and none is required to
  differ; the executable check proves this over every instant the file names.

Consumers vendor the file and pin its SHA-256:

```
f3a4b310de46cdf678a898958e9486584a48daf86d170046c9764ee78282b0ca  vectors-v3.json
```

Changing the file is a contract change: bump `contract`, record why, and update
every consumer's pin in the same release. The earlier files, v1
(`vectors.json`) and v2 (`vectors-v2.json`), are deleted and not kept: their
rule is unchanged and their answers are v3's.

### Executable check

`cargo test -p ontomark-reason --test temporal_contract` (run by the `check` job in
`.github/workflows/ci.yml` through `cargo test --workspace`) loads the vector
file, verifies its pin and that this README quotes it, checks that the
superseded files are gone, validates the closure records, and asserts every
case against a short reference evaluator of the rule above. Negative tests show
the check can fail: the v1 rule, a rule with a strict `<` on recorded time,
"latest version per subject and predicate wins", "deduplicate by triple", and a
first- or last-closure reported end are each rejected by named cases. The test
is in `ontomark-reason`'s test directory because that crate already has both
`serde_json` and `sha2` as dev-dependencies, so it adds no dependency and edits
no manifest. Closure records are also validated: at least one clock, `validUntil`
iff valid time is closed and after `validFrom`, recorded no earlier than the
version, an agent named, and no subject, predicate or object.

| Consumer | Check |
|---|---|
| ontomark | `cargo test -p ontomark-reason --test temporal_contract` |
| VisionClaw | vendors `vectors-v3.json` and its pin (VisionClaw ADR-2219) |

### Re-running the conformance check

[`fixture-v3.ttl`](fixture-v3.ttl) renders seven of the versions and six of the
closures in the binding above: a valid-time closure with a replacement
(`c1`, `v4` replaced by `v5`), a recorded-time closure with a replacement (`c2`),
a both-clocks closure (`c4`), two valid-time closures on one version (`c6`,
`c7`), and v1's close (`c13`). The recorded-only closure `c2` repeats the closed
version's `validFrom`. The fixture is validated against upstream's temporal and
memory shapes at commit `f548c91` (tag `v0.4.0`;
`ontologies/temporal-shapes.shacl.ttl` SHA-256
`35aa66f563cae14ffdccf19e63fc6cd253ba0d05761dc1b4574993a5247707f7`,
`ontologies/memory-shapes.shacl.ttl` SHA-256
`9d9c11a09049b147077671cdf53f1616633f25e9caedf66fef88027969f848e7`, merged with
`riot` as upstream's `tests/run.sh` does) with Apache Jena's `shacl` command
(6.3.0 when last run, 4 December 2026):

```
git clone https://github.com/eljeffeg/memory-ontology && cd memory-ontology
riot --output=turtle ontologies/temporal-shapes.shacl.ttl \
    ontologies/memory-shapes.shacl.ttl > /tmp/shapes.ttl   # at tag v0.4.0
shacl validate --shapes /tmp/shapes.ttl \
    --data <ontomark>/conformance/temporal/fixture-v3.ttl
```

The report must read `sh:conforms true`. It is a manual check and is not in
ontomark's CI, which carries no Jena. A fixture that conforms proves nothing if
no node is targeted, so the check was also run against three damaged copies, each
of which fails with the shape's own message: a closure with no `temporal:closes`,
a closure carrying `rdf:subject`, and a valid-time closure with no
`temporal:validFrom`. Upstream's reference query `tests/vectors/held.rq` was also run over the
fixture (with `memory:kind memory:Belief` added to the versions, which that
query requires, and a few `vec:Case` nodes): the corrected version `v6` is not
reported as held at any cut that sees the correction `c2` and is held at a cut
before it, and the replacement `v7` is held. With `c2`'s `temporal:validFrom`
removed, the query reports `v6` as held again, which is why a recorded-time-only
closure repeats the version's `validFrom`. The test in `temporal_contract.rs` also reads the fixture
and checks that its versions are the records with an `rdf:subject`, that its
closures' clocks, `validFrom` and `recordedFrom` follow the table above for the
vectors they render, and that counting versions by `temporal:validFrom` would
be wrong.

