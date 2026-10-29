//! FHIR JSON, Bundles, NDJSON and Bulk Data manifests.
//!
//! Resources are deserialized into [`Lite`], which keeps only what detection
//! needs; serde skips everything else while streaming, so a large Bundle is
//! never held in memory as a whole.

use std::collections::BTreeSet;
use std::io::{self, BufRead};

use serde::Deserialize;
use serde_json::Value;

use super::{media, DetectOptions, Detection, FhirSubject, SubjectKey};
use crate::model::{BundleType, FileClass, Flag, IdSystem, Modality, Origin};

const US_CORE_PREFIX: &str = "http://hl7.org/fhir/us/core/StructureDefinition/";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Lite {
    resource_type: Option<String>,
    id: Option<Value>,
    #[serde(rename = "type")]
    type_: Option<Value>,
    meta: Option<Meta>,
    identifier: Option<Value>,
    address: Option<Value>,
    text: Option<serde::de::IgnoredAny>,
    note: Option<serde::de::IgnoredAny>,
    entry: Option<Vec<Entry>>,
    // Bulk Data status manifest.
    transaction_time: Option<Value>,
    output: Option<Value>,
    // Parameters ($import manifest).
    parameter: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
struct Meta {
    profile: Option<Value>,
}

#[derive(Debug, Default, Deserialize)]
struct Entry {
    resource: Option<Lite>,
}

/// Outputs declared by a Bulk Data `$export` status response or an `$import`
/// Parameters manifest.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BulkManifest {
    pub export_time: Option<String>,
    /// Declared output URLs, as given.
    pub outputs: Vec<String>,
}

/// What one resource contributes to its file's facts.
#[derive(Default)]
struct Acc {
    subjects: BTreeSet<SubjectKey>,
    us_core: bool,
    free_text: bool,
    zip: bool,
    patients: u64,
}

impl Acc {
    fn add(&mut self, r: &Lite, opts: &DetectOptions) {
        if let Some(Meta { profile: Some(Value::Array(ps)) }) = &r.meta {
            self.us_core |= ps.iter().filter_map(Value::as_str).any(|p| p.starts_with(US_CORE_PREFIX));
        }
        self.free_text |=
            r.text.is_some() || r.note.is_some() || r.resource_type.as_deref() == Some("DocumentReference");
        self.zip |= has_postal_code(r.address.as_ref());
        if r.resource_type.as_deref() == Some("Patient") {
            self.patients += 1;
            if let Some(s) = patient_subject(r, &opts.fhir_subject) {
                self.subjects.insert(s);
            }
        }
    }
}

fn has_postal_code(address: Option<&Value>) -> bool {
    match address {
        Some(Value::Array(a)) => a.iter().any(|x| x.get("postalCode").is_some_and(|v| !v.is_null())),
        Some(v @ Value::Object(_)) => v.get("postalCode").is_some_and(|v| !v.is_null()),
        _ => false,
    }
}

fn patient_subject(r: &Lite, mode: &FhirSubject) -> Option<SubjectKey> {
    match mode {
        FhirSubject::Id => {
            let id = r.id.as_ref()?.as_str()?;
            Some((IdSystem::FhirPatientId, None, id.to_string()))
        }
        FhirSubject::Identifier { system } => {
            let ids = r.identifier.as_ref()?.as_array()?;
            ids.iter().find_map(|i| {
                (i.get("system")?.as_str()? == system)
                    .then(|| {
                        i.get("value")?
                            .as_str()
                            .map(|v| (IdSystem::FhirPatientIdentifier, Some(system.clone()), v.to_string()))
                    })
                    .flatten()
            })
        }
    }
}

fn manifest(r: &Lite) -> Option<BulkManifest> {
    if let (Some(Value::Array(out)), Some(tt)) = (&r.output, &r.transaction_time) {
        let outputs = out.iter().filter_map(|o| o.get("url")?.as_str().map(str::to_string)).collect();
        return Some(BulkManifest { export_time: tt.as_str().map(str::to_string), outputs });
    }
    if r.resource_type.as_deref() == Some("Parameters") {
        let params = r.parameter.as_ref()?.as_array()?;
        let mut outputs = Vec::new();
        for p in params {
            if p.get("name").and_then(Value::as_str) != Some("input") {
                continue;
            }
            for part in p.get("part").and_then(Value::as_array).into_iter().flatten() {
                if part.get("name").and_then(Value::as_str) == Some("url") {
                    if let Some(u) = part.get("valueString").or(part.get("valueUrl")).and_then(Value::as_str) {
                        outputs.push(u.to_string());
                    }
                }
            }
        }
        if !outputs.is_empty() {
            return Some(BulkManifest { export_time: None, outputs });
        }
    }
    None
}

fn apply(det: &mut Detection, acc: Acc) {
    det.subjects = acc.subjects.into_iter().collect();
    det.us_core = acc.us_core;
    det.flags.insert(Flag::ContainsDates);
    if acc.free_text {
        det.flags.insert(Flag::ContainsFreeText);
    }
    if acc.zip {
        det.flags.insert(Flag::ContainsZipCodes);
    }
}

/// A whole JSON document.
pub(super) fn detect_json(stem: &str, r: &mut dyn BufRead, opts: &DetectOptions) -> io::Result<Detection> {
    let mut de = serde_json::Deserializer::from_reader(r);
    let doc = match Lite::deserialize(&mut de) {
        Ok(d) => d,
        Err(e) if e.is_io() => return Err(e.into()),
        Err(_) => {
            // Not an object, or not shaped like FHIR (for example `type` of an
            // unexpected kind). Plain JSON.
            return Ok(plain_json(stem));
        }
    };
    if let Some(m) = manifest(&doc) {
        let mut det = Detection::new(FileClass::DocumentationFile, "application/json", Modality::Metadata);
        if doc.resource_type.is_some() {
            det.encoding_format = "application/fhir+json".into();
        }
        det.bulk_manifest = Some(m);
        return Ok(det);
    }
    let Some(rt) = doc.resource_type.clone() else {
        return Ok(plain_json(stem));
    };
    let mut acc = Acc::default();
    let mut det;
    if rt == "Bundle" {
        det = Detection::new(FileClass::FhirBundleFile, "application/fhir+json", Modality::ClinicalFhir);
        let entries = doc.entry.as_deref().unwrap_or(&[]);
        for e in entries {
            if let Some(res) = &e.resource {
                acc.add(res, opts);
            }
        }
        det.record_count = Some(entries.len() as u64);
        det.bundle_type = doc.type_.as_ref().and_then(Value::as_str).and_then(BundleType::parse);
        if det.bundle_type.is_none() {
            det.notes.push("Bundle.type is missing or not a deposit bundle type".into());
        }
        if acc.patients == 0 {
            det.notes.push("Bundle has no Patient resource; subjectIds is empty".into());
        }
    } else {
        det = Detection::new(FileClass::FhirResourceFile, "application/fhir+json", Modality::ClinicalFhir);
        acc.add(&doc, opts);
        det.record_count = Some(1);
        det.resource_type = Some(rt);
    }
    apply(&mut det, acc);
    Ok(det)
}

fn plain_json(stem: &str) -> Detection {
    let _ = stem;
    Detection::new(FileClass::GenericFile, "application/json", Modality::Other)
}

/// NDJSON: FHIR Bulk Data when every line carries one `resourceType`.
pub(super) fn detect_ndjson(stem: &str, r: &mut dyn BufRead, opts: &DetectOptions) -> io::Result<Detection> {
    let mut acc = Acc::default();
    let mut types: BTreeSet<String> = BTreeSet::new();
    let mut lines = 0u64;
    let mut untyped = 0u64;
    let mut invalid = 0u64;
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = buf.trim_ascii();
        if line.is_empty() {
            continue;
        }
        lines += 1;
        match serde_json::from_slice::<Lite>(line) {
            Ok(res) => {
                match &res.resource_type {
                    Some(t) => {
                        types.insert(t.clone());
                    }
                    None => untyped += 1,
                }
                acc.add(&res, opts);
            }
            Err(_) => invalid += 1,
        }
    }
    if types.is_empty() {
        let mut det = Detection::new(FileClass::TabularFile, media::JSONL, Modality::ClinicalTabular);
        det.table_name = Some(stem.to_string());
        det.record_count = Some(lines);
        det.origin("/tableName", Origin::Detected, "file_stem", Some(0.9));
        return Ok(det);
    }
    if types.len() > 1 || untyped > 0 || invalid > 0 {
        let mut det = Detection::new(FileClass::GenericFile, "application/fhir+ndjson", Modality::ClinicalFhir);
        det.record_count = Some(lines);
        det.notes.push(format!(
            "NDJSON is not one resource type per line ({} types, {} lines without resourceType, {} invalid lines); \
             described as GenericFile",
            types.len(),
            untyped,
            invalid
        ));
        apply(&mut det, acc);
        return Ok(det);
    }
    let mut det = Detection::new(FileClass::FhirNdjsonFile, "application/fhir+ndjson", Modality::ClinicalFhir);
    det.resource_type = types.into_iter().next();
    det.record_count = Some(lines);
    apply(&mut det, acc);
    Ok(det)
}

/// Whether every non-empty line is a JSON object with `resourceType` equal to
/// `expected`. Returns (lines, mismatched).
pub(crate) fn ndjson_resource_types(r: &mut dyn BufRead, expected: &str) -> io::Result<(u64, u64)> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Rt {
        resource_type: Option<String>,
    }
    let (mut lines, mut bad) = (0u64, 0u64);
    let mut buf = Vec::new();
    loop {
        buf.clear();
        if r.read_until(b'\n', &mut buf)? == 0 {
            break;
        }
        let line = buf.trim_ascii();
        if line.is_empty() {
            continue;
        }
        lines += 1;
        match serde_json::from_slice::<Rt>(line) {
            Ok(Rt { resource_type: Some(t) }) if t == expected => {}
            _ => bad += 1,
        }
    }
    Ok((lines, bad))
}

/// The `resourceType` of a JSON document, read lazily.
pub(crate) fn json_resource_type(r: &mut dyn BufRead) -> Option<String> {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Rt {
        resource_type: Option<String>,
    }
    let mut de = serde_json::Deserializer::from_reader(r);
    Rt::deserialize(&mut de).ok()?.resource_type
}

/// The first `resourceType` in the head of a JSON document.
pub(crate) fn head_resource_type(head: &[u8]) -> Option<String> {
    static RE: std::sync::OnceLock<regex::bytes::Regex> = std::sync::OnceLock::new();
    let re = RE.get_or_init(|| regex::bytes::Regex::new(r#""resourceType"\s*:\s*"([A-Za-z]+)""#).expect("valid regex"));
    let c = re.captures(head)?;
    Some(String::from_utf8_lossy(&c[1]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::super::tests::run;
    use super::*;

    #[test]
    fn bundle_subjects_and_profiles() {
        let doc = br#"{"resourceType":"Bundle","type":"transaction","entry":[
            {"resource":{"resourceType":"Patient","id":"p1","meta":{"profile":["http://hl7.org/fhir/us/core/StructureDefinition/us-core-patient"]},
             "address":[{"postalCode":"02139"}]}},
            {"resource":{"resourceType":"Encounter","id":"e1","type":[{"text":"x"}]}}]}"#;
        let d = run("b/x.json", doc);
        assert_eq!(d.class, FileClass::FhirBundleFile);
        assert_eq!(d.bundle_type, Some(BundleType::Transaction));
        assert_eq!(d.subjects, vec![(IdSystem::FhirPatientId, None, "p1".to_string())]);
        assert!(d.us_core);
        assert!(d.flags.contains(&Flag::ContainsZipCodes));
        assert_eq!(d.record_count, Some(2));
    }

    #[test]
    fn identifier_mode() {
        let doc = br#"{"resourceType":"Patient","id":"p1","identifier":[{"system":"urn:mrn","value":"M1"},{"system":"urn:x","value":"X"}]}"#;
        let opts =
            DetectOptions { fhir_subject: FhirSubject::Identifier { system: "urn:mrn".into() }, ..Default::default() };
        let d = crate::detect::detect("p.json", Box::new(std::io::Cursor::new(doc.to_vec())), &opts).unwrap();
        assert_eq!(d.class, FileClass::FhirResourceFile);
        assert_eq!(d.subjects, vec![(IdSystem::FhirPatientIdentifier, Some("urn:mrn".into()), "M1".into())]);
    }

    #[test]
    fn status_manifest() {
        let doc = br#"{"transactionTime":"2026-10-27T08:00:00Z","request":"x","requiresAccessToken":false,
            "output":[{"type":"Patient","url":"https://h/Patient.ndjson"}],"error":[]}"#;
        let d = run("fhir/status.json", doc);
        assert_eq!(d.class, FileClass::DocumentationFile);
        let m = d.bulk_manifest.unwrap();
        assert_eq!(m.export_time.as_deref(), Some("2026-10-27T08:00:00Z"));
        assert_eq!(m.outputs, vec!["https://h/Patient.ndjson"]);
    }

    #[test]
    fn mixed_ndjson_is_generic() {
        let d = run("x.ndjson", b"{\"resourceType\":\"Patient\"}\n{\"resourceType\":\"Observation\"}\n");
        assert_eq!(d.class, FileClass::GenericFile);
    }

    #[test]
    fn plain_jsonl_is_tabular() {
        let d = run("rows.jsonl", b"{\"a\":1}\n{\"a\":2}\n");
        assert_eq!(d.class, FileClass::TabularFile);
        assert_eq!(d.table_name.as_deref(), Some("rows"));
    }
}
