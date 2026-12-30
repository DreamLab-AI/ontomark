<div align="center">

# Ontomark

### Ontologies written as Markdown notes, read and reasoned over by machines

[![CI](https://github.com/DreamLab-AI/ontomark/actions/workflows/ci.yml/badge.svg)](https://github.com/DreamLab-AI/ontomark/actions/workflows/ci.yml)
[![Licence](https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-blue)](NOTICE)
[![Release](https://img.shields.io/badge/release-v0.17.4-10b981)](https://github.com/DreamLab-AI/ontomark/releases)

[Try two notes](#start-with-two-notes) · [Architecture](#how-the-pieces-fit) · [CLI](#command-line) · [Crates](#rust-crates) · [Status](#current-status-and-limits) · [Docs](#project-documentation)

</div>

You keep writing notes the way you already do. A line or two of YAML frontmatter (`type: class`, `subclass-of: ["[[Animal]]"]`) turns a note into an ontology statement; everything else stays plain prose. Ontomark parses those notes without losing a byte, builds a typed model, reasons over it with an OWL 2 EL engine, compiles versioned RDF/JSON-LD/NGG1 bundles with RDFS derivation certificates, and supports optional quote-grounded assisted ingest. It is a Rust workspace that compiles to WebAssembly and runs the same engine inside Obsidian and on a server.

- **Check public exports.** Version 0.17 removes parsed references to private pages and checks public text for private names against the corpus allowlist.
- **Find a concept by another name.** Class aliases travel in the scaffold index, so a search for a synonym can reach the same class.
- **Catch circular dependencies.** `ontomark conflicts` groups cycles in `requires` and `depends-on` for review.
- **Explain an inference.** `ontomark build --certificate-out <CERTIFICATE_OUT>` writes the RDFS derivations behind a build's conclusions, so each one can be inspected.

## If you are new here

Ontomark keeps Markdown as the authoring format and derives a typed graph for software to query. Use it for a personal vault, a research taxonomy, a documentation vocabulary or a governed publication pipeline. The same parser and model support the native toolchain and the worker engine embedded in Obsidian; each host pins its own release.

Three ideas carry the whole design:

1. **The note is the record.** Nothing is re-rendered from a typed view. The only write path is a guarded patch that proves every byte it did not name is unchanged. Explicit IRIs are supported; the generic profile can derive an identifier from the note path. Identity and display labels remain distinct.
2. **Refusals are named, never silent.** The engine implements a profile of OWL 2 EL and reports each construct it cannot reason over. A result that dropped an axiom says so, rather than reporting a classification that is quietly incomplete.
3. **Models propose, the vault decides.** Assisted ingest lets a language model read a note and suggest values, but the model never sees an identifier and never writes: the engine grounds each proposed name against the vault, requires a located quote as evidence, and returns candidates for a human to accept.

If you want to see it work before reading more, install the [Obsidian plugin](https://github.com/DreamLab-AI/ontomark-obsidian) and write the two notes below. If you want to use it as a library, start with `ontomark-parse`, then `ontomark-model`; everything else is built on those two. If you are here for the DreamLab estate pipeline, read [ADR-OM-005](docs/adr/ADR-OM-005-estate-alignment-one-producer-explicit-projections.md) first and the CLI section below.

## Start with two notes

`Animal.md`:

```markdown
---
type: class
title: Animal
---
```

`Dog.md`:

```markdown
---
type: class
subclass-of: ["[[Animal]]"]
---
```

Under the generic profile these are two classes, with Dog a subclass of Animal. Prose links stay navigation; only frontmatter makes axioms. In Obsidian, the [plugin](https://github.com/DreamLab-AI/ontomark-obsidian) indexes, classifies and queries the vault locally, and previews every frontmatter edit as a diff before applying it. When publishing a mixed public/private corpus, `ontomark gate` checks links, dependencies and private-name leakage ([publication rules](crates/ontomark-cli/README.md#what-a-public-page-publishes-about-a-private-one)).

## How the pieces fit

```mermaid
flowchart LR
  subgraph write["AUTHORING"]
    OB["Obsidian plugin<br/>(ontomark-obsidian)"]
    ED["any editor"]
  end
  VAULT[("Markdown vault<br/>knowledge/ + working/")]
  subgraph core["ONTOMARK (this repo)"]
    P["parse<br/>lossless Document, guarded Patch"]
    M["model<br/>typed entities, IRIs, profiles"]
    R["reason<br/>whelk-el, OWL 2 EL, named refusals"]
    I["ingest<br/>plan → model → accept"]
    C["compile<br/>Turtle, JSON-LD, SHACL, NGG1, site data"]
    W["wasm engine"]
    CLI["CLI"]
  end
  subgraph consume["CONSUMERS"]
    SITE["published site"]
    LOOM["Ontology Loom<br/>reasoned closure, SPARQL"]
    VC["VisionClaw<br/>GPU force projection"]
    AB["Stratum agents"]
  end
  OB & ED --> VAULT --> P --> M --> R
  M --> I
  R & I --> W --> OB
  R --> C --> CLI
  CLI -->|"--scope public"| SITE & LOOM & AB
  CLI -->|"--scope machine"| VC
```

Every arrow out of the CLI carries a **generation**: `<prefix>@<commit>` (`visionGraph@<commit>` for the estate; a vault's directory name otherwise) plus a content digest, stamped into each bundle. Generation stamps let a consumer identify the bundle it read. Consumer-specific admission checks determine whether mismatched or stale artefacts are refused; a stamped bundle alone does not prove that every deployed consumer enforces freshness. The estate contract assigns compilation to one producer and makes consumer-specific projections explicit.

| Repository | Role |
| --- | --- |
| **ontomark** (here, `0.17.4`) | The engine: crates, CLI, WASM build, `rdfs-certificate`, `ontomark-ngg1`, `ontomark-graph` (`0.4.0`) and estate profile. |
| [ontomark-obsidian](https://github.com/DreamLab-AI/ontomark-obsidian) (`0.9.0`) | Desktop Obsidian plugin embedding the WASM engine and `ontomark-graph` renderer; offline by default. |
| [Vellum](https://github.com/DreamLab-AI/vellum-markdown-editor) (`0.6.0`) & [vowl-wasm](https://github.com/DreamLab-AI/vowl-wasm) (`0.4.0`) | Vellum shares `ontomark-graph` for its VS Code note graph; `vowl-wasm` re-exports `ontomark-ngg1` and supplies the WASM force layout. |
| [knowledgeGraph](https://github.com/DreamLab-AI/knowledgeGraph) & `visionGraph` *(private)* | Authoring vault and public distribution ([narrativegoldmine.com](https://narrativegoldmine.com/)) built with pinned Ontomark releases. |
| [Loom](https://github.com/DreamLab-AI/loom) | Serves reasoned closure, alias lookup, bounded SPARQL and model grounding over published generations. |
| [VisionClaw](https://github.com/DreamLab-AI/VisionClaw) | Spatial desktop/XR knowledge-graph application consuming machine-scope bundles and sharing `rdfs-certificate`. |
| [Stratum](https://github.com/DreamLab-AI/stratum) (`0.1.0-alpha.31`) | Sovereign agent runtime (replaced retired `agentbox`); bundles the `ontomark` CLI in workspaces and ships the optional ontology skill module. |
| [VisionFlow](https://github.com/DreamLab-AI/VisionFlow) | Ecosystem canon, compatibility matrix and cross-repo diagrams (`docs/diagrams/ontomark/`). |

### Vault layout

A vault is an ordinary Obsidian vault: notes at the vault root, ids are the root-relative path without `.md`, and the furniture folders (`templates/`, `bases/`, `assets/`, `journals/`, `.obsidian/`) are skipped and reported, never silently dropped ([ADR-OM-007](docs/adr/ADR-OM-007-vault-root-is-the-content-root.md)). Where the two vault roles live is the profile's `layout` — `knowledge/` and `working/` beside `ontology/` for the estate, or `"."` when the repository root *is* the vault. Point the CLI at any Obsidian vault and it is a repository: `ontomark --repo ~/Vaults/Notes validate` runs under the generic profile with the built-in vocabulary, builds to `Notes@<sha>`, and refuses `--vault working` with exit 2 because that layout has no working vault ([ADR-OM-008](docs/adr/ADR-OM-008-any-obsidian-vault-is-a-repository.md)). The output tree (`publish/pages/`, `publish/working/`, reports keyed by role) is the same whatever the input layout.

## Command line

Install from crates.io, or take the release binary:

```bash
cargo install ontomark
```

Each [release](https://github.com/DreamLab-AI/ontomark/releases) ships, built by [`release.yml`](.github/workflows/release.yml) from the tagged source, a static Linux x86-64 binary (runs on glibc and Nix hosts alike), a SHA-256 receipt, and the versioned WASM engine bundle the plugin pins.

```bash
V=0.17.4
curl -fLO https://github.com/DreamLab-AI/ontomark/releases/download/v$V/ontomark-x86_64-unknown-linux-gnu
curl -fLO https://github.com/DreamLab-AI/ontomark/releases/download/v$V/ontomark-x86_64-unknown-linux-gnu.sha256
sha256sum --check ontomark-x86_64-unknown-linux-gnu.sha256
chmod +x ontomark-x86_64-unknown-linux-gnu && ./ontomark-x86_64-unknown-linux-gnu --help
```

| Command | What it does |
| --- | --- |
| `validate` | OKF conformance, vocabulary and link integrity for the selected vaults. |
| `gate`, `conflicts` | The autonomous quality gate and the conflict detector, over every selected vault. |
| `build` | The publication build: Turtle (asserted and inferred), JSON-LD, SHACL, OKF, NGG1 graph tiers, search and scaffold indexes, the page API, a redacted `publish/` tree, and the generation marker. |
| `build --scope machine` | A second bundle for machine consumers: the same ontology artefacts byte for byte, plus the public `working/` notes as plain records. Never writes `publish/`. |
| `build --with-rvdb` | Also emits `data/ontology-corpus.records.jsonl`, the portable vector records the Loom promotes into its store. Needs an embedding service: `http://localhost:9997/v1/embeddings` unless `--embed-endpoint` or `ONTOMARK_EMBED_ENDPOINT` names another. |
| `build --certificate-out DIR` | Also writes the RDFS derivation certificate of the published graph (`oo-cert/1`: every inferred triple with its rule and premises), which the independent Lean 4 checker `oo-cert` re-verifies with no engine. The build is refused if the certificate does not cover the classifier's closure ([ADR-OM-009](docs/adr/ADR-OM-009-every-published-closure-carries-a-derivation-certificate.md)). |
| `repair`, `migrate` | Fence and body repairs; registry-driven corpus migrations with plan/apply/rollback. |
| `edit`, `create`, `apply`, `memory` | Page writes through the one write engine ([`ontomark-write`](crates/ontomark-write)): lossless always; under vocabulary 3 every write is validated before anything is written, and working-page writes are also stamped (`create` and `apply` keep their own validation and only commit through the engine). `memory` carries the working-memory lifecycle (create, approve, confirm, send back, withdraw, archive, disputes) ([ADR-OM-014](docs/adr/ADR-OM-014-vocabulary-3-the-write-engine-and-estate-temporal-v2.md)). |
| `ingest` | External sources (files, web pages) to a `vault propose` bundle: a local model names values and quotes evidence, the page is patched in a manifest, nothing is written to the vault (ADR-OM-010). |

Exit codes are a contract. `0`: success. `1`: a failed check or an error. `2`: a credential on a page selected for publication, two artefacts claiming one output path, an unsatisfiable class or a definition the reasoner would not finish on, a closure its certificate does not cover, a scope or vault-role conflict, or an invalid argument. Other refusals exit `1`: a private name in public text, a non-boolean `public:` flag, an identity claimed by a public and a private page, `REDACTION_REFUSED`, `TURTLE_INVALID` and a context that does not match its pin. No refusal writes a bundle.

`--repo` names either a plain Obsidian vault (no `ontology/` folder; the generic profile applies) or an estate-shaped repository holding `ontology/vocabulary.yaml`, where the [estate profile](profiles/estate) is the default and `--profile generic|PATH` overrides it. The [CLI README](crates/ontomark-cli/README.md) has the verbs, exit codes and layout in full.

## Rust crates

Each crate has a README and full rustdoc with executable examples. Read them in this order if you are learning the codebase. Versions are the workspace manifests at this revision; a version is on crates.io only once that release is published.

| Crate | Version | What it owns |
| --- | --- | --- |
| [ontomark-parse](crates/ontomark-parse) | 0.1.6 | The Markdown format: lossless `Document`, frontmatter and body indexes, the guarded `Patch`, and the one CommonMark `Fence` rule every crate uses. |
| [ontomark-model](crates/ontomark-model) | 0.2.0 | Meaning: typed entities, IRIs as identity, predicate forms, reference resolution, pluggable `Profile`. |
| [whelk-el](crates/whelk-el) | 0.1.1 | The saturation engine, a Rust port of Whelk, with optional native parallelism. |
| [ontomark-reason](crates/ontomark-reason) | 0.1.2 | The OWL 2 EL profile check and classification facade: named refusals, root causes, cancellable sessions. |
| [ontomark-ingest](crates/ontomark-ingest) | 0.3.0 | Assisted ingest: the pure plan/accept contract, grounding, lexical guards, evidence spans. No I/O, no model. |
| [ontomark-source](crates/ontomark-source) | 0.1.0 | The Source port: local files and URLs as text with a content version, and a ledger that skips unchanged sources. |
| [ontomark-jev](crates/ontomark-jev) | 0.8.0 | Opt-in **Jev option** for ingest (typed Choice/Noul decisions via System One), off by default, exact fallback to the plain path. See its README. |
| [rdfs-certificate](crates/rdfs-certificate) | 0.1.1 | RDFS forward chaining that records every step in the `oo-cert/1` certificate format an independent checker re-verifies, and the consequence delta between two graphs. No graph library; used by ontomark and by VisionClaw's `vault`. |
| [ontomark-compile](crates/ontomark-compile) | 0.17.4 | The publication compiler: emitters, redaction, the two-scope build, vault layout, generation identity, the derivation certificate. |
| [ontomark-ngg1](crates/ontomark-ngg1) | 0.1.0 | The shared binary graph format and its zero-copy reader. |
| [ontomark-profile-estate](profiles/estate) | 0.17.0 | The DreamLab estate's rules as data; most users want `--profile generic` and never depend on it. |
| [ontomark-wasm](crates/ontomark-wasm) | release asset | The worker-friendly engine protocol: index, update, classify, query, patch, ingest. |
| [ontomark-write](crates/ontomark-write) | 0.2.0 | The headless write engine: lossless patches, stamps and clocks, the vocabulary 3 review lifecycle, and validation before every write; no I/O in its core, so it builds for `wasm32`. The CLI writes through it; the Obsidian plugin does not yet. |
| [ontomark](crates/ontomark-cli) | 0.17.4 | The installable CLI: `cargo install ontomark`. `ontomark ingest` turns external sources into a `vault propose` bundle. |
| [ontomark-ingest-bench](crates/ontomark-ingest-bench) | not published | The labelled extraction benchmark: grounding, model and Jev arms, selective-risk curves. |
| [ontomark-graph](packages/graph) | [0.4.0](https://github.com/DreamLab-AI/ontomark/releases/tag/ontomark-graph-v0.4.0) | The shared offline graph renderer for desktop and web hosts, with a host-side layout driver. |

Parser, model, reasoner and ingest build for native and `wasm32-unknown-unknown`. The compiler's portable feature set disables its native backend.

<details>
<summary><strong>Historical corpus scale and grounding results</strong></summary>

The 12 October 2026 snapshot `visionGraph@ae913f93` recorded 9,258 typed notes, 13,638 asserted `is-a` edges and 118,872 subclass statements in the reasoned closure. These describe one corpus generation, not today's corpus size or a benchmark of arbitrary vaults.

Loom's associated held-out question experiments measured answer recall after corpus facts were supplied to a model. They support faithful delivery of curated facts under those test conditions. They do not establish that graph structure improves reasoning over an equal-content control, or that the corpus's claims are externally true. The later copy-control and negative-control work belongs to [Loom's research record](https://github.com/DreamLab-AI/loom/tree/main/docs/research). Keep experiment populations, model identities and controls with any quoted score.

[`docs/GROUNDING-EVIDENCE.md`](docs/GROUNDING-EVIDENCE.md) tracks the external studies and their verification status. Those studies motivate the design; they are not performance results for this implementation.

</details>

## Build and check

Rust 1.89 or later is required by the locked workspace. Install `wasm32-unknown-unknown` to build the browser engine; `x86_64-unknown-linux-musl` to build the release binary. The plugin repository builds with Node against a checksum-pinned engine release, independently of this workspace.

```bash
cargo build --locked --workspace
cargo test --locked --workspace
cargo clippy --locked --workspace --all-targets -- -D warnings
RUSTDOCFLAGS='-D warnings' cargo doc --locked --workspace --no-deps
cargo build --locked -p ontomark-wasm --target wasm32-unknown-unknown --release
cargo build --locked -p ontomark-ingest --target wasm32-unknown-unknown --release
```

`just check`, `just wasm-test` and `just conformance` are the repository gates. CI checks formatting, Clippy, native tests, compiler all/no-default-feature tests, WASM, strict rustdoc, plugin contracts and the complete Git history for secrets. The plugin tests include WASM/native transcript parity and an offline Obsidian API shim; that shim does not substitute for installed-Obsidian acceptance.

## Current status and limits

**Updated 30 December 2026.** The CLI and compiler are at **`v0.17.4`** (estate profile and WASM engine `0.17.0`). Release `0.17.x` hardens public/private publication gates (refusing leaked private page names in public prose unless listed in `ontology/allowed-private-names.yaml`, with deterministic host-independent `overview.json` layouts and slug-boundary checks in `0.17.1`–`0.17.2`). Consumers pin releases independently (for example, `ontomark-obsidian` pins its WASM engine by tag and SHA-256).

<details>
<summary><strong>Release history highlights (0.6.0 → 0.17.4)</strong></summary>

- **0.17.4:** `ontomark build --with-rvdb` looks for the embedding service on this machine unless `--embed-endpoint` or `ONTOMARK_EMBED_ENDPOINT` is set; a failed request and `--help` no longer show the address that was set.
- **0.17.3:** `ontomark apply` accepts a proposal without `stale_after`, which never expires; it is still refused as `STALE` when the lines it changes, or those around them, have changed or moved.
- **0.17.0–0.17.2:** AST-level private-reference stripping, plain-text private-name gate (`ontology/allowed-private-names.yaml`), `validate --show-private-names`, host-independent `overview.json` coordinates, refined slug-boundary checks.
- **0.16.0:** Adds class alias lists (`al`) to `data/scaffold-index.json` for synonym matching in Loom and search consumers.
- **0.15.0:** Retires placeholder `temporal:` namespace in favour of `context/v5.jsonld` and `vc:validFrom`/`vc:validUntil` (`estate-temporal-v3`).
- **0.14.0:** Adds optional `working_private_store: git` in `ontology/vocabulary.yaml` (making `visibility: private` default for working pages).
- **0.11.0–0.13.0:** Adds `DEPENDENCY_CYCLE` conflict detection and full OWL 2 DL parent declarations, allowing ELK/HermiT to classify the single `data/ontology.ttl` output.
- **0.6.0:** Adds `rdfs-certificate` (`oo-cert/1`) derivation certificates and consequence deltas shared with VisionClaw ([ADR-OM-009](docs/adr/ADR-OM-009-every-published-closure-carries-a-derivation-certificate.md)).

</details>

This is experimental software. The reasoner implements a subset of OWL 2 EL and names unsupported constructs explicitly rather than dropping them silently ([ADR-OM-004](docs/adr/ADR-OM-004-owl2-el-as-the-local-reasoning-profile.md)). Conformance and privacy tests establish the supported profile, not complete OWL 2 EL coverage; NGG1 currently collapses named relations to a single edge type.

## Project documentation

- [Current hand-off](docs/HANDOFF.md): verified results, outstanding work and integration boundaries.
- [API documentation](docs/api/): crate contracts and capabilities.
- Decisions: [ADR-OM-001](docs/adr/ADR-OM-001-sprint-decisions.md) (profiles, licensing, reasoner), [ADR-OM-002](docs/adr/ADR-OM-002-shared-graph-and-obsidian-boundary.md) (shared graph and plugin boundary), [ADR-OM-003](docs/adr/ADR-OM-003-native-assisted-ingest.md) (assisted ingest), [ADR-OM-004](docs/adr/ADR-OM-004-owl2-el-as-the-local-reasoning-profile.md) (OWL 2 EL), [ADR-OM-005](docs/adr/ADR-OM-005-estate-alignment-one-producer-explicit-projections.md) (one producer, the generation loop), [ADR-OM-006](docs/adr/ADR-OM-006-dot-triples-interop.md) (Dot Triples interop), [ADR-OM-007](docs/adr/ADR-OM-007-vault-root-is-the-content-root.md) (flat vaults, the vault verbs), [ADR-OM-008](docs/adr/ADR-OM-008-any-obsidian-vault-is-a-repository.md) (any Obsidian vault is a repository; layout and generation prefix from the profile), [ADR-OM-009](docs/adr/ADR-OM-009-every-published-closure-carries-a-derivation-certificate.md) (derivation certificates), [ADR-OM-014](docs/adr/ADR-OM-014-vocabulary-3-the-write-engine-and-estate-temporal-v2.md) (vocabulary 3, the write engine, `estate-temporal-v2`), the full [ADR index](docs/adr/README.md), and the [estate ADR index](docs/adr/ESTATE-ADRS.md).
- [External review, 5 November 2026](docs/reviews/2026-11-05-external/REGISTER.md): each finding's verdict and outcome, the extraction benchmark results, and which release gates remain open.
- [OntoCast triage](docs/ONTOCAST-TRIAGE.md): what the ingest design adapted from OntoCast and what it did not.
- [Dot Triples bridge](bridges/dot-triples/README.md): one SPARQL CONSTRUCT that lifts Cristian Vasquez's [dot-triples](https://github.com/cristianvasquez/dot-triples) output into Ontomark's vocabulary, tested for parity with the engine.
- [Upstream projects](docs/UPSTREAMS.md) and [third-party notices](THIRD-PARTY-NOTICES.md).
- [Estate migration plan](docs/DEPRECATION.md) and [branch recovery](docs/BRANCH-RECOVERY.md).
- [Run log](docs/RUNLOG.md) and [evidence](docs/evidence/resume/).
- [Nightly dreaming](docs/dream-cycle/README.md): native contract evaluation in the estate's nightly cycle.
- The architecture is drawn, citation by citation, in the VisionFlow diagrams corpus under `docs/diagrams/ontomark/`.

Maintained by [John O'Hare](https://github.com/jjohare) and [DreamLab AI](https://github.com/DreamLab-AI).

## Licence

MIT OR Apache-2.0. [NOTICE](NOTICE) records the rights holder's relicensing grant and exclusions. The reasoner preserves the Rust port's MIT notice and Scala Whelk's BSD-3-Clause notice; see [its README](crates/whelk-el/README.md).
