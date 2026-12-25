---
id: ADR-OM-016
title: Compare consequences in both directions before accepting a conversion
date: 2026-12-25
decision_status: proposed
implementation_status: none
activation_status: inactive
supersedes: []
superseded_by: []
verified_commit: 8e8a49e47db075e18cf3879a904e23e08872cca4
verified_paths: []
owner: jjohare
review_trigger: Before exposing a conversion verdict in the CLI, Wasm or release gate
repo: ontomark
evidence_class: source
acceptance_boundary: Existing RDFS comparison inspected. No general conversion judge is enabled.
---

# ADR-OM-016 — Compare consequences in both directions before accepting a conversion

## Context

A converter may materialise an existing conclusion, discard a necessary premise or replace a term with a similar name in another namespace. Counting triples cannot distinguish these cases. ADR-OM-009 establishes how to check individual derivations.

## Decision

Propose an offline comparison of two independently produced certificates. Record both input digests, the rule table, the exact aligned IRIs and any excluded statements on each side. Use consequence_delta on the original identities first. A second comparison under an explicit reviewed mapping must retain the first result. Treat spelling matches as suggestions only.

Compare all named statements, including assertions and conclusions. Show losses and additions separately. An explanation may need rebuilding even if the consequence survives. Report unsupported syntax, unmatched identities and excluded blank-node rules as coverage gaps. A zero delta under those conditions cannot establish equivalence. Check required data constraints on the explicit data separately.

## Consequences

A converter may be satisfactory for one named query and unsuitable for another. The consumer needs to state the required conclusions and scope. A successful comparison grants no permission to rewrite an identifier, accept a proposal or release a package.

## Verification

The fixtures in crates/rdfs-certificate/tests/conversion use four comparison controls. Explicitising a consequence changes the assertion digest with no named loss. Dropping a parent loses two statements. Replacing one class IRI changes the declaration, parent and grandparent. Moving the entire namespace replaces all six named statements even when every local name aligns. Compare the same files with an independent reader and explain any disagreement before changing rule coverage. No proof of parser correctness follows from these tests.
