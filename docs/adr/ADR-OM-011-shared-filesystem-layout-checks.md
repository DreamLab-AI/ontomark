---
id: ADR-OM-011
title: Shared filesystem layout checks precede role selection
date: 2026-11-01
decision_status: accepted
implementation_status: complete
activation_status: staged
supersedes: []
superseded_by: []
verified_commit: 834cd6b314ad4c2f2488d0a74dfcd08ee7c9d380
verified_paths: [crates/ontomark-compile/src/profile/layout.rs, crates/ontomark-compile/src/profile.rs, crates/ontomark-compile/src/input/page.rs, crates/ontomark-compile/src/input/vocabulary.rs, crates/ontomark-compile/src/build/mod.rs, crates/ontomark-compile/src/migrate/plan.rs, crates/ontomark-cli/src/main.rs, crates/ontomark-cli/src/migrate_cmd.rs, crates/ontomark-cli/tests/layout_contract.rs, crates/ontomark-compile/src/check/bodies.rs, crates/ontomark-compile/src/check/repair.rs, crates/ontomark-compile/src/migrate/apply.rs, crates/ontomark-compile/src/migrate/journal.rs, crates/ontomark-compile/tests/migrate.rs, crates/ontomark-compile/src/migrate/m0002/mod.rs]
owner: jjohare
review_trigger: a change to root discovery, role placement, exclusions or a consumer adopting these checks
repo: ontomark
evidence_class: source+test
acceptance_boundary: shared owner checks and package gates; no runtime deployment or complete producer migration
amends: [ADR-OM-007, ADR-OM-008]
---

# ADR-OM-011 — Shared filesystem layout checks precede role selection

## Context

The estate audit reproduced validation/build disagreement when a custom knowledge
folder ended in the working folder's name. Aliased or nested roots could load one
page into both roles; an empty exclusion list made journals graph pages. Relative
repository discovery missed ancestors, and migration planning silently accepted an
absent selected role. VisionClaw needs the same checks while its producer migration
retains the parity boundary in ADR-OM-005.

## Decision

- `ontomark-compile::profile::resolve_roots` owns repository-relative root checks.
  Canonical paths must stay inside the repository and must not equal or contain
  another root. Absolute paths and parent components are refused. Existing
  symlinks are resolved; optional missing roots use their nearest existing ancestor.
- `Layout::validate` applies those rules to declared roles. CLI dispatch, builds
  and migration planning check the layout before work. `kind_of_at` matches the
  complete resolved root. The old lexical `kind_of` remains for source compatibility.
  Selecting an absent role still returns `MissingVault`; the CLI refuses it with 2.
- Furniture exclusions are additive: profile entries cannot reclassify templates,
  bases, assets or journals as graph pages. Journals retain their separate tree.
- Separately selected journal roots and repair scope roots cannot be symlinks.
  Migration apply/rollback recheck target ancestors and journal/log/originals
  containment before access; a directory moved outside the repository after
  planning becomes a conflict. This extends the same owner path checks.
- Rollback refuses parent-component migration names before journal access, matching
  the existing digest guard.
- `Vocabulary::discover_path` shares canonical ancestor discovery independently
  of vocabulary parsing. Consumers use the published crate with default features
  disabled, rather than copying the checks or importing a repository path.

## Consequences

Valid disjoint estate layouts keep their role names, generation and output paths.
Previously accepted overlapping/escaping layouts are now refused. A flat `.`
knowledge root therefore requires no working root. Missing optional roots remain
permitted configuration, preserving consumers that mount only one corpus half.
These are configuration checks, not a race-safe filesystem sandbox.

This change does not expand `Role.required_keys` runtime enforcement beyond the
existing knowledge `type`/`status` rules. The broader list also feeds schema output;
full enforcement requires a separate policy and corpus migration. Neither the
producer migration nor publication/certificate findings are closed by these checks.

## Verification

Permanent CLI regressions in `crates/ontomark-cli/tests/layout_contract.rs` cover
role suffixes, aliases, nested roots, relative discovery, furniture, parent escapes,
root symlinks and missing migration roles. `profile/layout.rs` tests the public
API, including missing ancestors and non-directory repositories. Compiler feature
legs include defaults, all features and no defaults. The [verification receipt](../evidence/2026-11-01-layout-checks.md) records the
executed commands and acceptance boundary.

## Journal-root follow-up — 2026-11-01

A fresh security review after the first patch exposed a second root boundary:
`journals/` is walked independently, so child-link settings did not protect it.
Six failing probes reproduced loader/planner traversal, body-repair writes,
apply/rollback writes through replaced parents and redirected migration logs.
The repair rejects linked journal/repair roots and reuses `resolve_roots` for
migration targets and bookkeeping paths. Two further tests cover fence repair
and an existing log-file symlink. See the updated verification receipt.

The same review found that the legacy `FrontmatterGrammar.public_gate` field is
not consumed by the hard-coded `public` visibility check. This remains an open
policy finding alongside generic required-key enforcement; this filesystem
patch does not imply either has been implemented.

## Re-verification — 2026-11-04

Re-verified at `ef485105e175f17d2697a9cda0abeb4997e097f8` after ADR-OM-012 touched two governed paths:
`crates/ontomark-cli/src/main.rs` gained the `ground` subcommand's dispatch line,
and `crates/ontomark-compile/src/build/mod.rs` emits `context/v2.jsonld`. Neither
changes root discovery, role placement or exclusions. `layout_contract` and the
`migrate` integration tests pass unchanged.

## Re-verification — 2026-11-15

The new review-binding CLI dispatch and v3 build outputs preserve filesystem
root discovery and role separation. The layout, migration and machine-scope
CLI controls pass with the ADR-2024 implementation.

## Re-verification — 2026-11-25

Re-verified at `32b3aacdd9531d06c8c7b256828601364dd34034` (release/v3, 0.10.0)
against `git diff 59e3099..32b3aac` over the governed paths. The release
(ADR-OM-014) touched six of them. The diff leaves root discovery, role placement
and exclusions as they were. The Decision holds, with one qualification on
m0002, given below.

- `crates/ontomark-cli/src/main.rs` gains the `memory` subcommand and
  `V3Context`. Under vocabulary 3, `validate`, `gate`, `create` and `apply`
  also load the role that was not selected (`main.rs:609-627`), through the same
  `load`. A load failure of that role is dropped (`.ok()`), not reported: the
  rules that need the sibling vault then see none. The layout is still checked
  at dispatch, before any of this. `edit`, `create` and `apply` now make their
  final write through `ontomark-write`'s `FsStore` (`memory_cmd.rs:395`,
  `:422`, `:446`). `FsStore` refuses a symlink anywhere below the vault root and
  a resolved parent outside it (`crates/ontomark-write/src/fs.rs:1-29`). That
  is stricter than 0.9.0's `edit`, which followed symlinks.
- `crates/ontomark-compile/src/build/mod.rs` reads the roster and writes
  `data/history.ttl` and `context/v4.jsonld` under vocabulary 3 only
  (`build/mod.rs:673-677`, `:936-948`, `:1019-1025`). No path resolution
  changed.
- `crates/ontomark-compile/src/input/vocabulary.rs` gains the version switch and
  the v3 working-type rules. `Vocabulary::discover_path` is unchanged.
- `crates/ontomark-compile/src/migrate/plan.rs` and `apply.rs` gain
  `Migration::prepare`, `extra_paths`, the classified diff, whole-tree
  validation of the result and an external-input digest. `apply` runs
  `checked_path` and the symlink refusal on every plan entry, so the
  non-page files m0002 rewrites (`ontology/vocabulary.yaml`,
  `ontology/attribution.yaml`, templates) get the same target checks as pages
  (`apply.rs:174-200`). `tests/migrate.rs` changes only to list both shipped
  migrations.

Qualification (true of the code at this revision, recorded rather than fixed):

- `plan` calls `migration.prepare(repo_root)` *before* `Layout::validate`
  (`plan.rs:498-502`). For m0002 this reads the roster, the ledgers under
  `working/podcast-evidence/`, the templates, `transcripts/` and the
  supersessions input. It reads them at fixed repository-relative paths, not
  through the profile's roles, using plain `std::fs`, which follows symlinks
  (`m0002/mod.rs:85-300`). These are reads only. Page enumeration and every
  write still follow the layout check and the apply-time checks. The Decision's
  "migration planning check[s] the layout before work" therefore holds for
  pages and writes, but not for m0002's context read.
- `plan` reads each `extra_paths` file with `is_file()` and `fs::read`, so a
  symlinked vocabulary or roster is read through. `apply` then refuses to
  write it, as a conflict.
- `ONTOMARK_M0002_SUPERSESSIONS` must canonicalise to a file outside the
  repository, or the plan errors (`m0002/mod.rs:234-258`). Its SHA-256 is bound
  into the plan, and `apply` refuses a different or missing input
  (`apply.rs:140-146`).

`m0002/mod.rs` is added to `verified_paths` because the qualification depends
on it. At this revision `layout_contract`, `migrate`, `m0002` and
`m0002_external_input` pass (see the ADR-OM-014 verification section for the
run).

## Re-verification — 2026-12-04

Re-checked at `d5260ec8e74c328f9bb5699f4b40242ee5a2eaff` (0.15.0). The change to
`build/mod.rs` is the vocabulary 3 context (v4 replaced by v5); the layout
checks this record governs are untouched. `cargo test --workspace` passes
(1,378 passed, 0 failed, 9 ignored), and `validate --vault all` on the live
visionGraph tree gives byte-identical output from the 0.14.0 and 0.15.0 builds.

## Re-verification — 2026-12-20 (estate audit)

Re-verified. Two governed paths changed, both to make the layout checks this record decided apply in the right order and to the right root, and both are now tested:

- `crates/ontomark-compile/src/migrate/plan.rs`: `migrate plan` validated the layout only after `Migration::prepare` had run, so a repository whose layout is refused still had its roster, ledgers and transcripts read for m0002, and a context error could mask the layout error. The layout and each vault root are now checked first (test `crates/ontomark-compile/tests/migrate.rs`, a spy migration that fails if `prepare` runs).
- `crates/ontomark-compile/src/build/mod.rs`: the build read the attribution roster from the repository root for the vocabulary 3 rules but from the vault root's parent for the Turtle attribution and the page API. For a flat vault (the vault is the repository) the parent lies outside the repository. One roster is now discovered from the repository root and used at every site (test `the_turtle_attribution_comes_from_the_repository_roster_not_its_parent` in `crates/ontomark-cli/tests/plain_vault_cli.rs`). The standard `knowledge/` layout is unaffected: there the parent is the root.

`crates/ontomark-compile/tests/migrate.rs` also gained the test above. `cargo test -p ontomark-compile -p ontomark` passes.

## Re-verification — 2026-12-21 (census visibility)

Re-verified. The only governed path changed since the previous verification is `crates/ontomark-compile/src/build/mod.rs`. It now hands the vault kind and vocabulary to the census walk, so `api/census.json` counts a page as public by the one fail-closed visibility rule (`is_public_in`) instead of the `public` flag alone (register ONTOMARK-CENSUS-COUNTS-PUBLIC-FLAG). The layout checks this record decides, and the order in which they run before role selection, are untouched. Header otherwise unchanged.

## Re-verification — 2026-12-21 (publication rule and identifier fixes)

Re-verified. Governed paths changed since the previous verification: `crates/ontomark-compile/src/build/mod.rs` (staged frontmatter redaction, strict Turtle check, context pins), `crates/ontomark-compile/src/input/page.rs` (the unused `Vault::public()` deleted) and `crates/ontomark-compile/src/input/vocabulary.rs` (`Vocabulary::controlled_terms`). None touches the layout checks this record governs: the vault roots, excluded folders and disjointness rules are unchanged, and `cargo test -p ontomark-compile -p ontomark` passes. Header otherwise unchanged.

## Re-verification — 2026-12-21 (structural redaction fixes)

Re-verified. Governed paths changed since the previous verification: `crates/ontomark-compile/src/build/mod.rs` (structural redaction; working/ validated and counted in the census by every build that publishes it; the context pin opt-in), `crates/ontomark-compile/src/input/vocabulary.rs` (`context_pins`) and `crates/ontomark-cli/src/main.rs` (`validate --show-private-names`). The layout is still validated before any role is selected: the working vault `--vault all` now walks for its census is placed by `Layout::path_of` after `profile.layout.validate`, as the machine scope's is by `root_of`. Header otherwise unchanged.

## Re-verification — 2026-12-21 (tree redactor fixes)

Re-verified after four changes: one publication rule in `ontomark_parse::visibility`; required context pins list exactly the published contexts; redaction by parsed tree, with the published census, validation report and staged index carrying public counts only (estate-small golden `reblessed_note_8`); and documentation. `cargo test -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`, the adversarial bundle and the conformance goldens pass. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Re-verification — 2026-12-21 (renderer-as-specification fixes)

Re-verified after these changes: the redactor reads as the public readers do (math, Quartz's anchor rewrite and slugifier, wikilinks and private IRIs removed in code too, exact edit mapping, retired pages, page-IRI rule, the private set); `private-set` and `retired propose`, non-public validation errors named only on request and not blocking publication, and the published marker's digest over published content; two YAML readings in the model and the WASM engine, with the WASM host stating the vault kind; the adversarial fixture, tests and the `estate-small` golden `reblessed_note_9`; and the private set leaving out every spelling a public page carries. `cargo test --no-fail-fast -p ontomark-parse -p ontomark-model -p ontomark-compile -p ontomark-wasm -p ontomark -p ontomark-write -p ontomark-consumer-contract`: 79 test binaries, 1,252 passed, 0 failed; after the last of them, the `ontomark-compile` library (650), `adversarial_bundle` (18) and the CLI tests for non-public pages (4) pass; clippy `-D warnings` clean on the touched crates; the wasm32 release build succeeds. The re-verification records that the code matches the notes of this date; it is not a ruling on their design, which the owner has not made. Header otherwise unchanged.

## Re-verification — 2026-12-21 (own-origin addresses, unreadable pages, the bound of an IRI)

Re-verified after one change: an unreadable page in a place that is never published is reported and does not stop publication. The layout checks and what they refuse are unchanged. The `ontomark-compile` library (654), `adversarial_bundle` (18) and `non_public_pages_cli` (7) tests pass, and the property over 200,000 generated bodies. The re-verification records that the code matches the notes; it is not a ruling on their design, which the owner has not made.

## Re-verification — 2026-12-22 (the private-name gate)

Re-verified. The governed paths changed for the gate check described in ADR-OM-014 (note of 22 December 2026). Nothing this record decided depends on it.

## Re-verification — 2026-12-22 (the private-name check, second round)

Re-verified. The governed paths changed for ADR-OM-014 (second note of 22 December 2026). One change touches this record's subject: the loader now reports a file whose suffix is `.MD` in another letter case as skipped, where it passed over it in silence. Which files are pages is unchanged.

## Re-verification — 2026-12-22 (the private-name check, third round)

Re-verified. The governed paths changed for ADR-OM-014 (third note of 22 December 2026). `validate` and `gate` now also read the vault that was not selected, through the same layout, to know its private names. Which files are pages is unchanged.

## Re-verification — 2026-12-30 (the embedding endpoint)

Re-verified. The only governed change since the previous verification is in `crates/ontomark-cli/src/main.rs`: `ontomark build --help` no longer shows the value of `ONTOMARK_EMBED_ENDPOINT`. The layout is still checked at dispatch, before any role is selected.
