//! VisionClaw's use of Ontomark.
//!
//! * Repository: `DreamLab-AI/VisionClaw`.
//! * Read at `dreamlab-github/main` = `3105227a63aa4f6ce8226af5844e504ad4e14bb1`.
//! * Pins: `ontomark-compile 0.6.3`, `default-features = false`, optional
//!   (root `Cargo.toml:45`, features `shared-corpus-layout` at `:277`;
//!   `crates/vault/Cargo.toml:28`, feature `shared-layout`);
//!   `ontomark-parse 0.1.4` with `serde` (`crates/vault-core/Cargo.toml:19`);
//!   `rdfs-certificate 0.1.0` (`crates/vault-core/Cargo.toml:21`,
//!   `crates/vault/Cargo.toml:32`). The `ontomark-parse` and `rdfs-certificate`
//!   requirements are caret ranges that include the current crates; only
//!   `ontomark-compile 0.6.3` is semver-incompatible.
//!
//! # Items covered (22)
//!
//! `ontomark_compile` (without default features, so no reasoner):
//!
//! 1. `profile::resolve_roots`: `src/services/corpus_source/local.rs:97,122`.
//! 2. `profile::LayoutError`: `crates/vault/src/main.rs:324` (downcast from an
//!    `anyhow::Error`).
//! 3. `profile::Layout` (`Default` and `validate`): `crates/vault/src/main.rs:365`.
//! 4. `input::vocabulary::Vocabulary::discover_path`: `main.rs:349`.
//!
//! `ontomark_parse` (`serde` feature):
//!
//! 5. `Document::parse`: `crates/vault-core/src/page.rs:208`,
//!    `crates/vault-core/tests/review_binding.rs:9`.
//! 6. `certification::assess` and 7. `certification::Assessment` (`current`,
//!    `stale`, `unbound`, `keys`): `page.rs:206-222`, `review_binding.rs:20-25`.
//! 8. `certification::content_digest`: `review_binding.rs:9`.
//! 9. `provenance` (re-exported as `vault_core::provenance`,
//!    `crates/vault-core/src/lib.rs:98`), 10. `provenance::ReviewSummary`
//!    (struct literal, `page.rs:215-221`) and 11. `provenance::BuildProducer`
//!    (struct literal, `crates/vault/src/build/generation.rs:51,199-202`, held
//!    by a `Serialize` struct).
//!
//! `rdfs_certificate`:
//!
//! 12. `certify`: `crates/vault/src/certificate.rs:47`.
//! 13. `Certificate` (`Debug`, `Clone`; `derivation_count`,
//!     `named_subclass_closure`, `write`): `certificate.rs:88,120`,
//!     `crates/vault/src/main.rs:587,595`, `crates/vault/src/propose.rs:93,490-492,507-508`,
//!     `crates/vault/tests/certificate_oo_cert.rs:78-79,97`.
//! 14. `Summary` (`asserted`, `derivations`, `by_rule`, `Serialize`):
//!     `main.rs:583-618`, `propose.rs:505`.
//! 15. `consequence_delta`: `propose.rs:619-620`.
//! 16. `ConsequenceDelta` (`Debug`, `Clone`, `PartialEq`, `Serialize`,
//!     `Deserialize`, held by `PatchProposal`): `crates/vault-core/src/proposal.rs:98,155,158-160`,
//!     `propose.rs:497-501`.
//! 17. `CONSERVATIVE`, 18. `NOT_CONSERVATIVE`, 19. `RULE_TABLE`
//!     (re-exported as `CONSEQUENCE_RULE_TABLE`), 20. `FORMAT` and
//!     21. `EXAMPLE_CAP`: `proposal.rs:158-160`, `certificate.rs:11-14`.
//! 22. `nt::iri`, `nt::blank`, `nt::literal`: `certificate.rs:11,26-38`.

#[cfg(test)]
mod checks {

    use std::collections::BTreeSet;
    use std::path::{Path, PathBuf};

    use ontomark_compile::input::vocabulary::Vocabulary;
    use ontomark_compile::profile::{resolve_roots, Layout, LayoutError};
    use ontomark_parse::certification::{assess, content_digest, Assessment};
    use ontomark_parse::provenance;
    use ontomark_parse::Document;
    use rdfs_certificate::nt;
    use rdfs_certificate::{
        consequence_delta, Certificate, ConsequenceDelta, Summary, CONSERVATIVE, EXAMPLE_CAP,
        FORMAT, NOT_CONSERVATIVE, RULE_TABLE as CONSEQUENCE_RULE_TABLE,
    };
    use serde::{Deserialize, Serialize};

    /// The error contract `anyhow` needs for `?` and `with_context`
    /// (`main.rs:349,365`) and `downcast_ref` (`main.rs:324`).
    fn is_anyhow_error<E: std::error::Error + Send + Sync + 'static>() {}

    /// Spell triples the way `certificate.rs:21-47` does and certify them.
    fn certify_triples(triples: &[(&str, &str, &str)]) -> Certificate {
        let spelled: Vec<(String, String, String)> = triples
            .iter()
            .map(|(s, p, o)| (nt::iri(s), nt::iri(p), nt::iri(o)))
            .collect();
        rdfs_certificate::certify(
            spelled
                .iter()
                .map(|(s, p, o)| (s.as_str(), p.as_str(), o.as_str())),
        )
    }

    const SUBCLASS: &str = "http://www.w3.org/2000/01/rdf-schema#subClassOf";

    fn chain(extra: bool) -> Certificate {
        let mut triples = vec![
            ("urn:ex:a", SUBCLASS, "urn:ex:b"),
            ("urn:ex:b", SUBCLASS, "urn:ex:c"),
        ];
        if extra {
            triples.push(("urn:ex:c", SUBCLASS, "urn:ex:d"));
        }
        certify_triples(&triples)
    }

    #[test]
    fn layout_checks_resolve_roots_validate_and_discover_the_vocabulary() {
        // local.rs:97,122: signature as used.
        let _: fn(&Path, &[PathBuf]) -> Result<Vec<PathBuf>, LayoutError> = resolve_roots;
        // main.rs:324,365: the error is an anyhow-compatible std error.
        is_anyhow_error::<LayoutError>();
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().to_path_buf();
        std::fs::create_dir_all(root.join("knowledge")).unwrap();
        let roots = resolve_roots(&root, &[PathBuf::from("knowledge")]).unwrap();
        assert_eq!(roots.len(), 1);
        assert!(roots[0].ends_with("knowledge"));
        let message = resolve_roots(&root, &[PathBuf::from("../escape")])
            .map_err(|e| format!("invalid corpus prefix: {e}"))
            .unwrap_err();
        assert!(message.starts_with("invalid corpus prefix: "));
        let validated: Result<(), LayoutError> = Layout::default().validate(&root);
        validated.unwrap();
        let wrapped: anyhow::Error = resolve_roots(&root, &[PathBuf::from("/abs")])
            .unwrap_err()
            .into();
        assert!(wrapped.downcast_ref::<LayoutError>().is_some());

        // main.rs:349-361: vocabulary discovery from a start directory.
        std::fs::create_dir_all(root.join("ontology")).unwrap();
        std::fs::write(root.join("ontology/vocabulary.yaml"), "version: 2\n").unwrap();
        let start: PathBuf = root.join("knowledge");
        let found = Vocabulary::discover_path(&start);
        fn discovered<E: std::error::Error + Send + Sync + 'static>(
            r: Result<PathBuf, E>,
        ) -> PathBuf {
            r.expect("discovered")
        }
        let path = discovered(found);
        assert!(path.ends_with("ontology/vocabulary.yaml"));
        let repo = path.parent().and_then(Path::parent).map(Path::to_path_buf);
        assert_eq!(repo.unwrap(), std::fs::canonicalize(&root).unwrap());
    }

    /// `review_binding.rs:8-27`: stamped source, then the same source changed.
    #[test]
    fn review_assessment_digest_and_summary_follow_the_source() {
        let source = "---\nvalue: 1.00000000000000001\n---\nbody";
        let keys = vec!["value".to_owned()];
        // The call exactly as `review_binding.rs:9` makes it, and its signature.
        let digest: String =
            content_digest(&Document::parse(source), "verified", Some(&keys)).unwrap();
        let _: fn(&Document, &str, Option<&[String]>) -> Option<String> = content_digest;
        let _: fn(&Document, &str) -> Assessment = assess;
        let stamped = source.replace(
        "\n---\nbody",
        &format!("\nverified:\n  - by: human:reviewer\n    at: 2031-02-03\n    keys: [value]\n    content_digest: {digest}\n---\nbody"),
    );
        // page.rs:206-222.
        let assessment: Assessment = assess(&Document::parse(&stamped), "verified");
        let summary = provenance::ReviewSummary {
            current: assessment.current,
            stale: assessment.stale,
            unbound: assessment.unbound,
        };
        assert_eq!((summary.current, summary.stale, summary.unbound), (1, 0, 0));
        let changed = stamped.replace("1.00000000000000001", "1.00000000000000002");
        let stale = assess(&Document::parse(&changed), "verified");
        assert_eq!(stale.stale, 1);
        let protected: &BTreeSet<String> = &stale.keys;
        assert!(protected.contains("value"));
    }

    #[derive(Debug, Clone, Serialize)]
    struct Generation {
        built_by: provenance::BuildProducer,
    }

    #[test]
    fn build_producer_is_a_two_string_literal_that_serialises() {
        // generation.rs:51,199-202.
        let generation = Generation {
            built_by: provenance::BuildProducer {
                name: env!("CARGO_PKG_NAME").into(),
                version: env!("CARGO_PKG_VERSION").into(),
            },
        };
        let copy = generation.clone();
        let value = serde_json::to_value(&copy).unwrap();
        assert_eq!(value["built_by"]["name"], "ontomark-consumer-contract");
        assert!(format!("{generation:?}").contains("built_by"));
    }

    #[test]
    fn certificates_certify_write_and_summarise() {
        // Item types and signatures as the consumer calls them.
        let _: fn(&str) -> String = nt::iri;
        let _: fn(&str) -> String = nt::blank;
        let _: fn(&str, Option<&str>, Option<&str>) -> String = nt::literal;
        let _: &str = FORMAT;
        let _: &str = CONSEQUENCE_RULE_TABLE;
        let _: &str = CONSERVATIVE;
        let _: &str = NOT_CONSERVATIVE;
        let _: usize = EXAMPLE_CAP;
        let _: fn(&Certificate, &Certificate) -> ConsequenceDelta = consequence_delta;
        assert_eq!(
            nt::literal("tab\there", Some("en"), None),
            "\"tab\\there\"@en"
        );
        assert!(nt::blank("b0").starts_with("_:"));

        // certificate.rs:88,120 and main.rs:595.
        let base = chain(false);
        let closure: BTreeSet<(String, String)> = base.named_subclass_closure();
        assert!(closure.contains(&("urn:ex:a".to_owned(), "urn:ex:c".to_owned())));
        let n: usize = base.derivation_count();
        assert!(n >= 1);
        let kept: Certificate = base.clone();
        assert!(format!("{kept:?}").contains("Certificate"));

        // main.rs:583-618: write returns a summary with three fields the report prints.
        let dir = tempfile::tempdir().unwrap();
        let summary: Summary = base.write(dir.path(), "visionGraph@test").unwrap();
        let asserted: usize = summary.asserted;
        let derivations: usize = summary.derivations;
        assert_eq!((asserted, derivations), (2, n));
        let by_rule = summary
            .by_rule
            .iter()
            .map(|(r, n)| format!("{r} {n}"))
            .collect::<Vec<_>>()
            .join(", ");
        assert!(by_rule.contains("rdfs11"), "{by_rule}");
        assert_eq!(serde_json::to_value(&summary).unwrap()["asserted"], 2);
        assert!(dir.path().join("asserted.tsv").is_file());
        assert!(dir.path().join("derivations.tsv").is_file());
    }

    #[test]
    fn the_consequence_delta_travels_on_a_proposal_record() {
        // propose.rs:619-620 and proposal.rs:98,155: `Option<ConsequenceDelta>` in a
        // record that derives Debug, Clone, PartialEq, Serialize and Deserialize.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        struct PatchProposal {
            #[serde(default, skip_serializing_if = "Option::is_none")]
            consequences: Option<ConsequenceDelta>,
        }
        let same = consequence_delta(&chain(false), &chain(false));
        assert_eq!(same.verdict, CONSERVATIVE);
        let grown = consequence_delta(&chain(false), &chain(true));
        assert_eq!(grown.verdict, NOT_CONSERVATIVE);
        assert_eq!(grown.rule_table, CONSEQUENCE_RULE_TABLE);
        assert!(grown.new_consequences > 0);
        let proposal = PatchProposal {
            consequences: Some(grown.clone()),
        };
        let text = serde_json::to_string_pretty(&proposal).unwrap();
        let back: PatchProposal = serde_json::from_str(&text).unwrap();
        assert_eq!(back, proposal.clone());
        // `consequences.json` is the delta itself (propose.rs:509-514).
        let delta_text = serde_json::to_string_pretty(&grown).unwrap();
        let delta_back: ConsequenceDelta = serde_json::from_str(&delta_text).unwrap();
        assert_eq!(delta_back, grown);
        // A proposal computed before certificates existed has none.
        let legacy: PatchProposal = serde_json::from_str("{}").unwrap();
        assert!(legacy.consequences.is_none());
    }
}
