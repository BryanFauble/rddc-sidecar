//! Conformance with the vendored rddc-model release (spec section 10): every
//! example round-trips without loss and validates; the must-fail mutations
//! of rddc-model's `scripts/check_examples.py` fail with the expected rule.

use std::path::{Path, PathBuf};

use rddc_sidecar_core::artifacts;
use rddc_sidecar_core::io::to_canonical_json;
use rddc_sidecar_core::model::Sidecar;
use rddc_sidecar_core::schema;
use rddc_sidecar_core::validate::{validate_document, ValidateOptions};
use serde_json::{json, Value};

fn examples_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("schema/examples")
}

fn sidecar_examples() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = std::fs::read_dir(examples_dir())
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "json"))
        .filter(|p| !p.file_name().unwrap().to_str().unwrap().starts_with("source_descriptor"))
        .collect();
    v.sort();
    assert!(v.len() >= 3, "examples are vendored");
    v
}

#[test]
fn examples_round_trip_without_loss() {
    for p in sidecar_examples() {
        let original: Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        assert_eq!(&original["@context"], artifacts::context(), "{} embeds the bundled context", p.display());
        let typed: Sidecar = serde_json::from_value(original.clone()).unwrap();
        let again: Value = serde_json::from_str(&to_canonical_json(&typed)).unwrap();
        assert_eq!(original, again, "{} round-trips", p.display());
    }
}

#[test]
fn examples_validate() {
    for p in sidecar_examples() {
        let r = validate_document(&std::fs::read(&p).unwrap(), "x", &ValidateOptions::default());
        assert!(r.ok, "{}: {:#?}", p.display(), r.findings);
    }
}

#[test]
fn descriptor_example_validates() {
    let d = rddc_sidecar_core::io::read_descriptor(&examples_dir().join("source_descriptor.json")).unwrap();
    assert_eq!(d.prefix_for("b1"), "src-ta2-01/b1/");
}

fn base() -> Value {
    serde_json::from_slice(&std::fs::read(examples_dir().join("deposit_fhir_omop.json")).unwrap()).unwrap()
}

type Mutation = Box<dyn Fn(&mut Value)>;

/// (name, mutation, expected rule)
fn mutations() -> Vec<(&'static str, Mutation, &'static str)> {
    fn put(path: &'static str, v: Value) -> Box<dyn Fn(&mut Value)> {
        Box::new(move |d| *d.pointer_mut(path).unwrap() = v.clone())
    }
    fn set(parent: &'static str, key: &'static str, v: Value) -> Box<dyn Fn(&mut Value)> {
        Box::new(move |d| {
            d.pointer_mut(parent).unwrap().as_object_mut().unwrap().insert(key.into(), v.clone());
        })
    }
    fn drop(parent: &'static str, key: &'static str) -> Box<dyn Fn(&mut Value)> {
        Box::new(move |d| {
            d.pointer_mut(parent).unwrap().as_object_mut().unwrap().shift_remove(key).unwrap();
        })
    }
    let uuid = json!("urn:uuid:00000001-0000-4000-8000-000000000001");
    vec![
        (
            "file @type is the subclass, not cr:FileObject",
            put("/distribution/4/@type", json!("rddc:FhirNdjsonFile")),
            "schema.invalid",
        ),
        ("additionalType missing", drop("/distribution/4", "additionalType"), "schema.unknown_class"),
        (
            "unknown additionalType",
            put("/distribution/4/additionalType", json!("rddc:NdjsonFile")),
            "schema.unknown_class",
        ),
        ("FHIR NDJSON without resourceType", drop("/distribution/4", "resourceType"), "schema.invalid"),
        ("FHIR NDJSON with an OMOP field", set("/distribution/4", "cdmTable", json!("person")), "schema.invalid"),
        ("FHIR NDJSON with text/csv", put("/distribution/4/encodingFormat", json!("text/csv")), "schema.invalid"),
        ("FHIR version on a FHIR file", set("/distribution/4", "fhirVersion", json!("4.0.1")), "schema.invalid"),
        (
            "resourceType not in FHIR R4",
            put("/distribution/4/resourceType", json!("ActorDefinition")),
            "schema.invalid",
        ),
        (
            "implementation guides on a FHIR file",
            set("/distribution/4", "implementationGuides", json!(["hl7.fhir.us.core#6.1.0"])),
            "schema.invalid",
        ),
        ("contentSize without unit", put("/distribution/4/contentSize", json!("1010")), "schema.invalid"),
        ("sha256 too short", put("/distribution/4/sha256", json!("abc")), "schema.invalid"),
        ("md5 missing", drop("/distribution/4", "md5"), "schema.invalid"),
        ("md5 in uppercase", put("/distribution/4/md5", json!("E047DB5FA705C1CD516E0939BA1E0722")), "schema.invalid"),
        ("unknown compression", set("/distribution/4", "compression", json!("rar")), "schema.invalid"),
        ("file @id not a UUID URN", put("/distribution/4/@id", json!("patient-file")), "schema.invalid"),
        ("synthetic set per file", set("/distribution/4", "sensitivity", json!({"synthetic": true})), "schema.invalid"),
        ("header without directIdentifiersRemoved", drop("/sensitivity", "directIdentifiersRemoved"), "schema.invalid"),
        ("contributorContact missing", drop("", "contributorContact"), "schema.invalid"),
        ("contributorContact not an email", put("/contributorContact", json!("data steward")), "schema.invalid"),
        ("removed sidecarType", set("", "sidecarType", json!("deposit")), "schema.invalid"),
        (
            "removed wasGeneratedBy",
            set("/distribution/4", "wasGeneratedBy", json!({"@type": "prov:Activity", "name": "x"})),
            "schema.invalid",
        ),
        ("no conformsTo", drop("", "conformsTo"), "schema.invalid"),
        (
            "conformsTo without the RDDC sidecar version",
            put("/conformsTo", json!(["http://mlcommons.org/croissant/1.1"])),
            "schema.conforms_to",
        ),
        (
            "RDDC sidecar version not major.minor.patch",
            put("/conformsTo/1", json!("https://w3id.org/rddc/sidecar/0.1")),
            "schema.conforms_to",
        ),
        (
            "temporalCoverage not an ISO 8601 interval",
            set("", "temporalCoverage", json!("2019-2026")),
            "schema.invalid",
        ),
        (
            "temporalCoverage with a time of day",
            set("", "temporalCoverage", json!("2024-03-01T10:00/2024-03-02")),
            "schema.invalid",
        ),
        (
            "temporalCoverage on a file set with two open ends",
            set("/distribution/1", "temporalCoverage", json!("../..")),
            "schema.invalid",
        ),
        ("url not an s3 prefix", put("/url", json!("https://example.org/batch")), "schema.invalid"),
        ("withdraw without noticeRef", put("/interaction", json!("withdraw")), "schema.invalid"),
        ("plan label upsert", put("/interaction", json!("upsert")), "schema.invalid"),
        ("removed sidecar supersedes", set("", "supersedes", uuid.clone()), "schema.invalid"),
        ("removed supersedesBatch", set("", "supersedesBatch", json!("2026-10-b00")), "schema.invalid"),
        ("removed retiredFiles", set("", "retiredFiles", json!([uuid])), "schema.invalid"),
        (
            "removed correction header",
            Box::new(|d: &mut Value| {
                let o = d.as_object_mut().unwrap();
                o.insert("supersedes".into(), json!("urn:uuid:00000001-0000-4000-8000-000000000001"));
                o.insert("supersedesBatch".into(), json!("2026-10-b00"));
                o.insert("retiredFiles".into(), json!(["urn:uuid:0000000a-0000-4000-8000-00000000000a"]));
            }),
            "schema.invalid",
        ),
        (
            "removed file supersedes",
            set("/distribution/4", "supersedes", json!("urn:uuid:0000000a-0000-4000-8000-00000000000a")),
            "schema.invalid",
        ),
        ("no subject table", drop("", "subjects"), "schema.invalid"),
        (
            "subject table in a companion file",
            Box::new(|d: &mut Value| {
                let o = d.as_object_mut().unwrap();
                o.shift_remove("subjects");
                o.insert("subjectsFile".into(), json!({"@id": "urn:uuid:00000063-0000-4000-8000-000000000063"}));
            }),
            "schema.invalid",
        ),
        ("subject without idSystem", drop("/subjects/0", "idSystem"), "schema.invalid"),
        (
            "Patient.identifier without system URI",
            put("/subjects/0/idSystem", json!("fhir_patient_identifier")),
            "schema.invalid",
        ),
        ("OMOP table not in CDM 5.4", put("/distribution/6/cdmTable", json!("patient")), "schema.invalid"),
        ("OMOP CDM version on a table file", set("/distribution/6", "omopCdmVersion", json!("5.4")), "schema.invalid"),
        (
            "OMOP CDM version in cdmSource",
            set("/distribution/1/cdmSource", "cdmVersion", json!("5.4")),
            "schema.invalid",
        ),
        ("OMOP set without cdmSource", drop("/distribution/1", "cdmSource"), "schema.invalid"),
        ("OMOP set without conformsTo", drop("/distribution/1", "conformsTo"), "schema.invalid"),
        (
            "file set with neither hasPart nor includes",
            Box::new(|d: &mut Value| {
                let o = d.pointer_mut("/distribution/1").unwrap().as_object_mut().unwrap();
                o.shift_remove("hasPart");
                o.shift_remove("includes");
            }),
            "schema.invalid",
        ),
        ("file set @type cr:FileObject", put("/distribution/1/@type", json!("cr:FileObject")), "schema.invalid"),
        ("field source with no file", drop("/recordSet/0/field/0/source", "fileObject"), "schema.invalid"),
        (
            "extension key not namespaced",
            set("", "additionalProperty", json!([{"propertyID": "cohort", "value": "x"}])),
            "schema.invalid",
        ),
        ("unknown property", set("", "batchName", json!("x")), "schema.invalid"),
    ]
}

#[test]
fn mutations_fail_with_the_expected_rule() {
    let muts = mutations();
    assert_eq!(muts.len(), 49, "every mutation of check_examples.py is ported");
    for (name, m, rule) in muts {
        let mut doc = base();
        m(&mut doc);
        let r = validate_document(&serde_json::to_vec(&doc).unwrap(), "x", &ValidateOptions::default());
        assert!(!r.ok, "{name}: accepted");
        assert!(r.has_rule(rule), "{name}: expected {rule}, got {:#?}", r.findings);
        // The schema stage agrees with the full validator.
        assert!(!schema::check(&doc).is_empty(), "{name}");
    }
}

/// Mutations for this tool's v0.1.0 migration, beyond check_examples.py.
#[test]
fn removed_and_abstract_fields_are_rejected() {
    let cases: Vec<(&str, Mutation, &str)> = vec![
        (
            "modality per file",
            Box::new(|d: &mut Value| {
                d["distribution"][4]["modality"] = json!("clinical_fhir");
            }),
            "schema.invalid",
        ),
        (
            "abstract class",
            Box::new(|d: &mut Value| d["distribution"][4]["additionalType"] = json!("rddc:FhirFile")),
            "schema.unknown_class",
        ),
        (
            "removed containsZipCodes",
            Box::new(|d: &mut Value| d["distribution"][4]["sensitivity"] = json!({"containsZipCodes": true})),
            "schema.invalid",
        ),
    ];
    for (name, m, rule) in cases {
        let mut doc = base();
        m(&mut doc);
        let r = validate_document(&serde_json::to_vec(&doc).unwrap(), "x", &ValidateOptions::default());
        assert!(r.has_rule(rule), "{name}: expected {rule}, got {:#?}", r.findings);
    }
}

#[test]
fn upsert_is_rejected_naming_add() {
    let mut doc = base();
    *doc.pointer_mut("/interaction").unwrap() = json!("upsert");
    let r = validate_document(&serde_json::to_vec(&doc).unwrap(), "x", &ValidateOptions::default());
    let f: Vec<_> = r.findings.iter().filter(|f| f.path == "/interaction").collect();
    assert_eq!(f.len(), 1, "{:#?}", r.findings);
    assert_eq!(f[0].rule, "schema.invalid");
    assert!(f[0].message.contains("`upsert` is the plan's name for `add`"), "{}", f[0].message);
}

#[test]
fn schema_messages_do_not_echo_values() {
    let mut doc = base();
    *doc.pointer_mut("/subjects/0/subjectId").unwrap() = json!("Jane Doe 555-01-2345");
    let r = validate_document(&serde_json::to_vec(&doc).unwrap(), "x", &ValidateOptions::default());
    assert!(r.has_rule("schema.invalid"));
    let text = serde_json::to_string(&r).unwrap();
    assert!(!text.contains("Jane") && !text.contains("555-01"), "{text}");
}
