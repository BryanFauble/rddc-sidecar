//! Golden tests (spec section 10): generate from the committed fixtures with
//! fixed `@id` and `dateCreated` and compare byte for byte with
//! `fixtures/golden/`. Regenerate with `UPDATE_GOLDEN=1 cargo test --test golden`.

use std::path::{Path, PathBuf};

use rddc_sidecar_core::generate::{generate, GenerateOptions, IdentityOptions};
use rddc_sidecar_core::io::{read_descriptor, to_canonical_json};
use rddc_sidecar_core::validate::{validate_document, ValidateOptions};

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures")
}

fn golden(name: &str, synthetic: bool) {
    let dir = fixtures().join(name);
    let descriptor = read_descriptor(&fixtures().join("rddc_source.json")).unwrap();
    let opts = GenerateOptions {
        identity: IdentityOptions { descriptor: Some(descriptor.clone()), ..Default::default() },
        batch_id: name.replace('_', "-"),
        synthetic,
        attest_direct_identifiers_removed: !synthetic,
        sidecar_id: Some("urn:uuid:00000000-0000-4000-8000-000000000001".into()),
        created_at: Some("2026-10-28T12:00:00Z".into()),
        ..Default::default()
    };
    let g = generate(&dir, &opts, &|_, _| {}).unwrap();
    let text = to_canonical_json(&g.sidecar);
    let path = fixtures().join("golden").join(format!("{name}.json"));
    if std::env::var_os("UPDATE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &text).unwrap();
    }
    let expected = std::fs::read_to_string(&path)
        .unwrap_or_else(|_| panic!("{} missing; run with UPDATE_GOLDEN=1", path.display()));
    assert!(text == expected, "{name}: output differs from {}", path.display());
    // Goldens conform to the bundled schema.
    let r = validate_document(
        text.as_bytes(),
        name,
        &ValidateOptions { descriptor: Some(descriptor), ..Default::default() },
    );
    assert!(!r.has_rule("schema.invalid") && !r.has_rule("schema.unknown_class"), "{:#?}", r.findings);
}

#[test]
fn synthea_mixed() {
    golden("synthea_mixed", true);
}

#[test]
fn synthea_bulk() {
    golden("synthea_bulk", true);
}

#[test]
fn omop54() {
    golden("omop54", false);
}

#[test]
fn tabular_join() {
    golden("tabular_join", false);
}

#[test]
fn canonical_form() {
    let text = std::fs::read_to_string(fixtures().join("golden/omop54.json")).unwrap();
    assert!(text.ends_with("}\n") && !text.ends_with("\n\n") && !text.contains('\r'));
    assert!(text.starts_with("{\n  \"@context\": {\n    \"@language\": \"en\","));
    let at_id = text.find("\n  \"@id\"").unwrap();
    let at_type = text.find("\n  \"@type\"").unwrap();
    let conforms = text.find("\n  \"conformsTo\"").unwrap();
    assert!(at_id < at_type && at_type < conforms);
}
