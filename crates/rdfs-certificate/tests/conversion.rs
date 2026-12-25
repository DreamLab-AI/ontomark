//! Exact-IRI controls for offline conversion review. The Turtle files
//! deliberately use only one ground triple of three absolute IRIs per line.
use rdfs_certificate::{certify, consequence_delta, Certificate};

fn read_fixture(text: &str) -> Certificate {
    certify(text.lines().map(|line| {
        let mut terms = line.split_ascii_whitespace();
        let triple = (
            terms.next().unwrap(),
            terms.next().unwrap(),
            terms.next().unwrap(),
        );
        assert_eq!(terms.next(), Some("."));
        assert_eq!(terms.next(), None);
        triple
    }))
}

#[test]
fn derivation_becoming_explicit_preserves_consequences_but_changes_input() {
    let base = read_fixture(include_str!("conversion/base.ttl"));
    let explicit = read_fixture(include_str!("conversion/explicit.ttl"));
    assert_ne!(base.asserted_sha256(), explicit.asserted_sha256());
    assert_ne!(base.derivation_count(), explicit.derivation_count());
    let delta = consequence_delta(&base, &explicit);
    assert_eq!((delta.lost_consequences, delta.new_consequences), (0, 0));
}

#[test]
fn dropping_parent_loses_direct_and_transitive_pair() {
    let base = read_fixture(include_str!("conversion/base.ttl"));
    let lost = read_fixture(include_str!("conversion/lost.ttl"));
    let delta = consequence_delta(&base, &lost);
    assert_eq!((delta.lost_consequences, delta.new_consequences), (2, 0));
}

#[test]
fn spelling_is_not_identity_across_namespaces() {
    let base = read_fixture(include_str!("conversion/base.ttl"));
    let renamed = read_fixture(include_str!("conversion/renamed.ttl"));
    let delta = consequence_delta(&base, &renamed);
    // Class declaration, immediate parent and inferred grandparent.
    assert_eq!((delta.lost_consequences, delta.new_consequences), (3, 3));
}

#[test]
fn moving_the_whole_namespace_preserves_no_exact_named_statement() {
    let base = read_fixture(include_str!("conversion/base.ttl"));
    let moved = read_fixture(include_str!("conversion/moved.ttl"));
    let delta = consequence_delta(&base, &moved);
    // Three class declarations, two parent edges and one inferred grandparent.
    assert_eq!((delta.lost_consequences, delta.new_consequences), (6, 6));
}
