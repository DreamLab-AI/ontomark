//! The model reads publication under the compiler's two YAML
//! readings, so it can never be wider than the compiler.

use ontomark_model::{DeclarativeProfile, DocId, Profile};
use ontomark_parse::Document;

fn page(fields: &str) -> Document {
    Document::parse(format!("---\ntype: Class\n{fields}---\nBody.\n"))
}

#[test]
fn an_ordinary_public_page_is_public() {
    let p = DeclarativeProfile::generic();
    let doc = page("public: true\n");
    assert!(p.is_public(&doc));
    assert!(p.is_public_at(&DocId::new("Note.md"), &doc));
}

/// `ontomark_parse` reads `public: true` here; `serde_norway` refuses the
/// block (a control character in an unrelated value). The compiler ANDs the
/// two readings, so the page is not public there, and must not be here.
#[test]
fn a_page_whose_yaml_readings_disagree_is_not_public() {
    let p = DeclarativeProfile::generic();
    let doc = page("public: true\nnote: \u{7f}\n");
    assert!(!p.is_public(&doc));
    assert!(!p.is_public_at(&DocId::new("Note.md"), &doc));
}
