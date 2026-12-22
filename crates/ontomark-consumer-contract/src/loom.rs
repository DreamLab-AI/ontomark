//! The Loom's use of Ontomark.
//!
//! * Repository: `DreamLab-AI/loom`.
//! * Read at `origin/main` = `7350f79ca6f12aa4619b9114796c1a92ec48f5d9`, which
//!   pins `ontomark-compile 0.9.0` (`default-features = false`) and
//!   `ontomark-parse 0.1.4` with the `serde` feature (`Cargo.toml:62-63`).
//! * Also read at a later commit,
//!   `34157b2e421dbabb7849a546221eb6e4fb799443`, which pins
//!   `ontomark-compile 0.16.0` and `ontomark-parse 0.1.5` (`Cargo.toml:62-63`).
//!   The two refs use the same items at the same `file:line` positions, so one
//!   list covers both; the current crates are checked against it.
//!
//! The Loom imports no other Ontomark crate (no `ontomark-model`,
//! `rdfs-certificate` or `ontomark-ingest`).
//!
//! # Items covered (6 public types, with the fields and traits the Loom uses)
//!
//! `ontomark_compile::bundle`:
//!
//! 1. `ClassEntry<A, M, C>`, bound to the Loom's own `Attestation`, `Mapping`
//!    and `AttestedComputation`: `crates/loom-scaffold/src/index.rs:16-17`.
//!    Struct literal with `..ClassEntry::default()`:
//!    `crates/loom-scaffold/benches/match.rs:63-74`. Fields read: `t`
//!    (`index.rs:227`, `build_concept_records.rs:180,285,306`), `d`
//!    (`build_concept_records.rs:183`), `dom` (`:307`), `m` (`:308`), `q`
//!    (`:309`, `grounding.rs:36`), `sup` (`:188,311`), `rel` (`:196,312`),
//!    `isup` (`lib.rs:493`, `serialise.rs:88`), `bl` (`lib.rs:499`), `generated`
//!    (`lib.rs:504`), `verified` (`lib.rs:510`, `manifest.rs:157,160`),
//!    `review_binding` (`lib.rs:505`), `map` (`lib.rs:456`), `ac`
//!    (`lib.rs:457`, `manifest.rs:154`) and `extensions` (`index.rs:76`).
//! 2. `ScaffoldIndex<A, M, C>`, the scaffold-v1 envelope:
//!    `index.rs:28-29`. Exhaustive struct literal
//!    (`benches/match.rs:77-83`: `version`, `generated`, `classes`, `counts`,
//!    `extensions`); `version` compared with `Some(1)` and `classes`/`generated`
//!    moved out (`index.rs:213-219,292`); deserialised with `serde_json`
//!    (`crates/loom-scaffold/src/lib.rs:230,240`, test
//!    `tests/provenance_contract.rs:7,18`).
//! 3. `ProseEntry`: `crates/loom-scaffold/src/prose.rs:10`; `dfull` read
//!    (`lib.rs:481`, `serialise.rs:73`, `build_concept_records.rs:297`).
//! 4. `ProseIndex`, imported as `ProseFile`: `prose.rs:10`; deserialised and its
//!    `pages` consumed (`prose.rs:20-24`, `build_concept_records.rs:270-275`).
//!
//! `ontomark_parse::provenance` (`serde` feature):
//!
//! 5. `BuildProducer`: `crates/loom-domain/src/model.rs:431` (a field of the
//!    `Generation` the Loom derives `Clone, Debug, Serialize, Deserialize`
//!    for), deserialised from a marker's `built_by` value and its `name` read
//!    (`crates/loom-facade/src/mirror.rs:281-283,484-489`).
//! 6. `ReviewSummary`: `crates/loom-domain/src/okf.rs:141` (a field of
//!    `Provenance`, which derives `Clone, Debug, PartialEq, Eq, Serialize,
//!    Deserialize`); `current`, `stale` and `unbound` read
//!    (`crates/loom-scaffold/tests/provenance_contract.rs:27-28`); cloned
//!    from a `ClassEntry` (`lib.rs:505`).
//!
//! Items 5 and 6 are the only `ontomark_parse` paths the Loom names; the field
//! and trait uses listed above are each exercised below.

#[cfg(test)]
mod checks {

    use std::collections::HashMap;

    use indexmap::IndexMap;
    use ontomark_compile::bundle::ScaffoldIndex as BundleScaffoldIndex;
    use ontomark_compile::bundle::{
        ClassEntry as BundleClassEntry, ProseEntry, ProseIndex as ProseFile,
    };
    use ontomark_parse::provenance::{BuildProducer, ReviewSummary};
    use serde::{Deserialize, Serialize};
    use serde_json::Value;

    /// The Loom's attestation (`loom_domain::Attestation`): by, at, and the
    /// optional review binding keys and digest.
    #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
    struct Attestation {
        by: String,
        at: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        keys: Option<Vec<String>>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        content_digest: Option<String>,
    }

    /// The Loom's source mapping (`loom_domain::Mapping`), opaque to Ontomark.
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(transparent)]
    struct Mapping(Value);

    /// The Loom's attested computation (`loom_domain::AttestedComputation`).
    #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
    #[serde(transparent)]
    struct AttestedComputation(Value);

    /// `loom-scaffold/src/index.rs:16-17`.
    type ClassEntry = BundleClassEntry<Attestation, Mapping, AttestedComputation>;
    /// `loom-scaffold/src/index.rs:28-29`.
    type RawIndex = BundleScaffoldIndex<Attestation, Mapping, AttestedComputation>;

    /// The Loom's `Generation` fragment (`loom-domain/src/model.rs:428-431`).
    #[derive(Clone, Debug, Serialize, Deserialize)]
    struct Generation {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        built_by: Option<BuildProducer>,
    }

    /// The Loom's `Provenance` fragment (`loom-domain/src/okf.rs:137-146`).
    #[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
    struct Provenance {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        review_binding: Option<ReviewSummary>,
    }

    #[test]
    fn class_entry_is_built_with_the_compact_keys_and_defaults_the_rest() {
        // benches/match.rs:63-74, field by field with explicit types.
        let entry = ClassEntry {
            t: Some("Title".to_owned()),
            d: Some("Definition".to_owned()),
            dom: Some("bench".to_owned()),
            q: Some(0.5_f64),
            m: Some("draft".to_owned()),
            sup: Vec::<String>::new(),
            isup: Vec::<String>::new(),
            rel: IndexMap::<String, Vec<String>>::new(),
            bl: Vec::<String>::new(),
            ..ClassEntry::default()
        };
        // Reads, each pinned to its type.
        let _: &Option<String> = &entry.t;
        let _: &Option<String> = &entry.d;
        let _: &Option<String> = &entry.dom;
        let _: Option<f64> = entry.q;
        let _: &Option<String> = &entry.m;
        let _: &Vec<String> = &entry.sup;
        let _: &Vec<String> = &entry.isup;
        let _: &IndexMap<String, Vec<String>> = &entry.rel;
        let _: &Vec<String> = &entry.bl;
        let _: &Option<Attestation> = &entry.generated;
        let _: &Vec<Attestation> = &entry.verified;
        let _: &Option<ReviewSummary> = &entry.review_binding;
        let _: &Vec<Mapping> = &entry.map;
        let _: &Vec<AttestedComputation> = &entry.ac;
        let _: &IndexMap<String, Value> = &entry.extensions;
        // lib.rs:504-510 clones these three; the type is `Debug` (index.rs:34).
        let _: Option<Attestation> = entry.generated.clone();
        let _: Option<ReviewSummary> = entry.review_binding.clone();
        let _: Vec<Attestation> = entry.verified.clone();
        assert!(format!("{entry:?}").contains("Title"));
        // The defaults the Loom relies on: absent optional trust fields.
        assert!(entry.generated.is_none() && entry.review_binding.is_none());
        assert!(entry.verified.is_empty() && entry.map.is_empty() && entry.ac.is_empty());
        assert!(entry.extensions.is_empty());
    }

    #[test]
    fn scaffold_index_has_exactly_the_envelope_fields_the_loom_builds() {
        // benches/match.rs:77-83: an exhaustive literal, so a new or removed field fails.
        let mut classes: IndexMap<String, ClassEntry> = IndexMap::new();
        classes.insert("a".to_owned(), ClassEntry::default());
        let raw = RawIndex {
            version: Some(1_i64),
            generated: String::new(),
            classes,
            counts: IndexMap::<String, usize>::new(),
            extensions: IndexMap::<String, Value>::new(),
        };
        // index.rs:213-219,292.
        assert!(raw.version == Some(1));
        let generated: String = raw.generated;
        let classes: IndexMap<String, ClassEntry> = raw.classes;
        assert!(generated.is_empty());
        assert_eq!(classes.keys().collect::<Vec<_>>(), ["a"]);
    }

    #[test]
    fn a_scaffold_v1_index_deserialises_with_the_loom_types_and_keeps_unknown_keys() {
        // The shape of `tests/provenance_contract.rs:18` plus an alias list under
        // `al`, the key the Loom reads from `extensions` (index.rs:62-82).
        let json = r#"{"version":1,"generated":"2031-02-03T00:00:00Z","classes":{"a":{"t":"A","d":"Def","dom":"ai","q":0.5,"m":"stable","sup":["b"],"isup":["c"],"rel":{"uses":["b"]},"bl":["x"],"al":["Alpha"],"generated":{"by":"agent:writer/1","at":"2031-02-03"},"verified":[{"by":"human:reviewer","at":"2031-02-03","keys":["definition"],"content_digest":"sha256-v1:old"}],"review_binding":{"current":0,"stale":1,"unbound":0},"map":[{"src":"s"}],"ac":[{"x":1}]}},"future":true}"#;
        let raw: RawIndex = serde_json::from_str(json).expect("scaffold-v1 parses");
        assert_eq!(raw.version, Some(1));
        assert_eq!(raw.generated, "2031-02-03T00:00:00Z");
        assert!(raw.extensions.contains_key("future"));
        let a = &raw.classes["a"];
        assert_eq!(a.t.as_deref(), Some("A"));
        assert_eq!(a.d.as_deref(), Some("Def"));
        assert_eq!(a.dom.as_deref(), Some("ai"));
        assert_eq!(a.q, Some(0.5));
        assert_eq!(a.m.as_deref(), Some("stable"));
        assert_eq!(a.sup, ["b"]);
        assert_eq!(a.isup, ["c"]);
        assert_eq!(a.rel["uses"], ["b"]);
        assert_eq!(a.bl, ["x"]);
        assert_eq!(a.generated.as_ref().unwrap().by, "agent:writer/1");
        let stamp = &a.verified[0];
        assert_eq!(stamp.keys.as_deref(), Some(&["definition".to_owned()][..]));
        assert_eq!(stamp.content_digest.as_deref(), Some("sha256-v1:old"));
        assert_eq!(a.map.len(), 1);
        assert_eq!(a.ac.len(), 1);
        // The Loom reads the alias list from `extensions` (index.rs:75-83).
        let aliases: Vec<&str> = a
            .extensions
            .get("al")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        assert_eq!(aliases, ["Alpha"]);
        let status = a.review_binding.as_ref().unwrap();
        assert_eq!((status.current, status.stale, status.unbound), (0, 1, 0));
    }

    #[test]
    fn the_legacy_minimal_index_still_parses() {
        // tests/provenance_contract.rs:7.
        let raw: RawIndex =
            serde_json::from_str(r#"{"version":1,"classes":{"a":{"t":"A"}}}"#).expect("parses");
        assert!(raw.classes["a"].verified.is_empty());
        assert!(raw.classes["a"].review_binding.is_none());
    }

    #[test]
    fn the_prose_index_deserialises_and_its_pages_collect_into_a_map() {
        // prose.rs:20-24 and build_concept_records.rs:270-275.
        let text = r#"{"pages":{"a":{"dfull":"Full definition","cl":"Landscape"},"b":{}}}"#;
        let file: ProseFile = serde_json::from_str(text).expect("prose index parses");
        let pages: HashMap<String, ProseEntry> = file.pages.into_iter().collect();
        let a: &ProseEntry = &pages["a"];
        let _: &Option<String> = &a.dfull;
        let _: &Option<String> = &a.cl;
        assert_eq!(a.dfull.as_deref(), Some("Full definition"));
        assert_eq!(a.cl.as_deref(), Some("Landscape"));
        // `dfull.clone()` and `.as_deref()` (lib.rs:481, build_concept_records.rs:297).
        let _: Option<String> = a.dfull.clone();
        assert!(pages["b"].dfull.is_none());
    }

    #[test]
    fn build_producer_round_trips_in_the_loom_generation() {
        // mirror.rs:281-283 and the test at :484-489.
        let marker =
            serde_json::json!({"built_by": {"name": "ontomark-compile", "version": "0.16.0"}});
        let producer: Option<BuildProducer> = marker
            .get("built_by")
            .and_then(|v| serde_json::from_value(v.clone()).ok());
        let generation = Generation { built_by: producer };
        let copy = generation.clone();
        assert_eq!(copy.built_by.as_ref().unwrap().name, "ontomark-compile");
        let version: &String = &copy.built_by.as_ref().unwrap().version;
        assert_eq!(version, "0.16.0");
        assert!(format!("{generation:?}").contains("ontomark-compile"));
        // Legacy markers carry none, and it is never inferred (mirror.rs:487-489).
        let legacy: Generation = serde_json::from_str("{}").unwrap();
        assert!(legacy.built_by.is_none());
        let written = serde_json::to_value(&generation).unwrap();
        assert_eq!(written["built_by"]["name"], "ontomark-compile");
        assert_eq!(written["built_by"]["version"], "0.16.0");
    }

    #[test]
    fn review_summary_serialises_equal_and_exposes_three_counts() {
        // okf.rs:137-146 derives PartialEq and Eq over it; provenance_contract.rs:27-28.
        let a = Provenance {
            review_binding: Some(ReviewSummary {
                current: 0_usize,
                stale: 1_usize,
                unbound: 0_usize,
            }),
        };
        let parsed: Provenance =
            serde_json::from_str(r#"{"review_binding":{"current":0,"stale":1,"unbound":0}}"#)
                .unwrap();
        assert_eq!(a, parsed.clone());
        assert_eq!(
            serde_json::to_value(&a).unwrap(),
            serde_json::to_value(&parsed).unwrap()
        );
        let none: Provenance = serde_json::from_str("{}").unwrap();
        assert_eq!(none.review_binding, None);
    }
}
