# Golden captures

Reference outputs of VisionClaw's `vault build` at tag `ontomark-census-baseline`
(`1044b0722`), the producer ontomark-compile replaces. Captured by
`capture.sh <vault-binary> <source> <out> [knowledge|working|all]`.

| Directory | Source | Stored |
|---|---|---|
| `corpus-visiongraph/` | visionGraph `5ba194ae3`, `--vault all`, ontomark 0.8.0 | `MANIFEST`, `out.sha256`, `publish.sha256`, `build-stats.json`. Hashes and counts only; no corpus bytes and no page names (`scripts/golden-names.sh` checks this in CI). Bulk directories (`api/pages`, `api/markdown`, `okf/concepts`, staging `pages`/`working`) are one aggregate line: sha256 of the sorted `sha256  bytes  path` listing, and the file count. |
| `../fixtures/estate-small.golden/` | `../fixtures/estate-small` (50 public pages from VisionClaw's golden fixture, plus synthetic pages) | Hashes and the complete `expected/` outputs |

Both goldens are captured on the flat root layout; `corpus-visiongraph/` was
re-captured with ontomark 0.8.0 on 2026-11-04 (vocabulary v2).

`generated_at` and the snapshot commit are recorded in each `MANIFEST`. The
build is deterministic apart from those two values (two builds of the same
tree differ only in `.generation.json`, `data/.generation.json`,
`ontology-inferred.ttl`, `prose-index.json` and `scaffold-index.json`, all
through `generated_at`), so ontomark is run with the recorded clock and commit
and compared byte for byte.

## The layout's trigonometry

The graph layout (`crates/ontomark-compile/src/build/ngg1.rs`) places nodes with
sine and cosine, and rounds coordinates to three decimals. Up to 0.16.0 it called
the host's C library. glibc releases differ in the last bit, so a coordinate on a
rounding boundary changed a digit between hosts, and with it the hashes of
`data/graph/overview.json` and of the markers that list it (measured 2026-10-19
and again in CI on 2026-12-22).

Since then the layout uses the pure-Rust `libm` crate, so a build gives the same
bytes on every host. The goldens here were captured with glibc and are not
re-captured: against `estate-small.golden` one coordinate differs by 0.001, which
`conformance.rs` admits, and `parity.sh` over the full corpus can report
`data/graph/overview.json` and its marker entries for the same reason.
