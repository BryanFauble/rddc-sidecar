//! Validation stage 2: the bundled JSON Schema, dispatched per distribution
//! item on `additionalType` (spec 7.3).

use std::collections::HashMap;
use std::sync::OnceLock;

use jsonschema::{Draft, Validator};
use serde_json::{json, Value};

use crate::artifacts;
use crate::model::{FileClass, SetClass};
use crate::report::{Finding, Severity};

struct Validators {
    root: Validator,
    per_class: HashMap<&'static str, Validator>,
}

fn build(schema: &Value) -> Validator {
    jsonschema::options()
        .with_draft(Draft::Draft201909)
        .should_validate_formats(true)
        .build(schema)
        .expect("bundled schema compiles")
}

fn validators() -> &'static Validators {
    static V: OnceLock<Validators> = OnceLock::new();
    V.get_or_init(|| {
        let full = artifacts::sidecar_schema();
        let mut root = full.clone();
        root["properties"]["distribution"]["items"] = json!({});
        let defs = full["$defs"].clone();
        let classes = FileClass::ALL.iter().map(|c| c.local_name()).chain(SetClass::ALL.iter().map(|c| c.local_name()));
        let per_class = classes
            .map(|name| {
                let s = json!({
                    "$schema": full["$schema"],
                    "$defs": defs,
                    "$ref": format!("#/$defs/{name}"),
                });
                (name, build(&s))
            })
            .collect();
        Validators { root: build(&root), per_class }
    })
}

fn descriptor_validator() -> &'static Validator {
    static V: OnceLock<Validator> = OnceLock::new();
    V.get_or_init(|| build(artifacts::descriptor_schema()))
}

fn findings(v: &Validator, instance: &Value, prefix: &str, out: &mut Vec<Finding>) {
    for e in v.iter_errors(instance) {
        let path = format!("{prefix}{}", e.instance_path().as_str());
        // `masked` keeps instance values out of the message.
        out.push(Finding::new(Severity::Error, "schema.invalid", path, e.masked().to_string()));
    }
}

/// The `schema.conforms_to` message, shared with the later stage.
pub(crate) fn conforms_to_message() -> String {
    format!("conformsTo must contain {} and {}<version>", artifacts::CROISSANT_URI, artifacts::RDDC_SIDECAR_URI_PREFIX)
}

/// Check a parsed document. Returns the schema findings.
pub fn check(doc: &Value) -> Vec<Finding> {
    let v = validators();
    let mut out = Vec::new();
    findings(&v.root, doc, "", &mut out);
    if out.iter().any(|f| f.path == "/conformsTo") {
        // The schema's error does not say which values are needed.
        out.retain(|f| f.path != "/conformsTo");
        out.push(Finding::new(Severity::Error, "schema.conforms_to", "/conformsTo", conforms_to_message()));
    }
    if doc.get("interaction").and_then(Value::as_str) == Some("upsert") {
        // The enum error alone does not say what to write instead.
        out.retain(|f| f.path != "/interaction");
        out.push(Finding::new(
            Severity::Error,
            "schema.invalid",
            "/interaction",
            "`upsert` is the plan's name for `add`; write \"interaction\": \"add\"",
        ));
    }
    let Some(items) = doc.get("distribution").and_then(Value::as_array) else {
        return out;
    };
    for (i, item) in items.iter().enumerate() {
        let path = format!("/distribution/{i}");
        let class = item.get("additionalType").and_then(Value::as_str);
        let local = class.and_then(|c| {
            FileClass::parse(c).map(FileClass::local_name).or_else(|| SetClass::parse(c).map(SetClass::local_name))
        });
        match local {
            Some(name) => findings(&v.per_class[name], item, &path, &mut out),
            None => out.push(Finding::new(
                Severity::Error,
                "schema.unknown_class",
                format!("{path}/additionalType"),
                match class {
                    Some(_) => "additionalType is not an RDDC file or file-set class".to_string(),
                    None => "additionalType is missing; it names the RDDC class of the item".to_string(),
                },
            )),
        }
    }
    out
}

/// Check a source descriptor; returns value-free messages.
pub fn check_descriptor(doc: &Value) -> Vec<String> {
    descriptor_validator().iter_errors(doc).map(|e| format!("{}: {}", e.instance_path().as_str(), e.masked())).collect()
}
