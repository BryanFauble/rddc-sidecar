//! `confirm`: accept or reject inferred values (spec 4.3).

use serde_json::Value;

use crate::error::{Error, Result};
use crate::model::{Origin, Sidecar};

#[derive(Debug, Clone, Default)]
pub struct Selectors {
    pub all_inferred: bool,
    /// Absolute JSON pointers to values (node pointer + `fieldPath`).
    pub fields: Vec<String>,
    /// `@id`s of nodes whose inferred values are selected.
    pub nodes: Vec<String>,
    /// Inferred `references` (joins).
    pub joins: bool,
    /// Drop the selected values instead of confirming them.
    pub reject: bool,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Outcome {
    pub confirmed: usize,
    pub rejected: usize,
}

/// One inferred value: where its origin entry lives and where the value is.
struct Target {
    /// Pointer of the node holding the `valueOrigins` list ("" for the sidecar).
    node: String,
    node_id: String,
    index: usize,
    value: String,
}

/// Apply selectors. Works on the JSON form so any pointer can be removed,
/// then reads the result back into the model.
pub fn confirm(sidecar: &Sidecar, sel: &Selectors) -> Result<(Sidecar, Outcome)> {
    if !sel.all_inferred && !sel.joins && sel.fields.is_empty() && sel.nodes.is_empty() {
        return Err(Error::Usage("select values with --all-inferred, --field, --node or --joins".into()));
    }
    let mut doc = serde_json::to_value(sidecar).expect("sidecar serializes");
    let mut targets = Vec::new();
    let mut collect = |node: String, node_id: String, origins: Option<&Value>| {
        for (k, o) in origins.and_then(Value::as_array).into_iter().flatten().enumerate() {
            let inferred = o.get("origin").and_then(Value::as_str) == Some(Origin::Inferred.as_str());
            if !inferred {
                continue;
            }
            let fp = o.get("fieldPath").and_then(Value::as_str).unwrap_or("");
            targets.push(Target {
                value: format!("{node}{fp}"),
                node: node.clone(),
                node_id: node_id.clone(),
                index: k,
            });
        }
    };
    collect(String::new(), sidecar.id.clone(), doc.get("valueOrigins"));
    for (i, d) in sidecar.distribution.iter().enumerate() {
        collect(
            format!("/distribution/{i}"),
            d.id().to_string(),
            doc.pointer(&format!("/distribution/{i}/valueOrigins")),
        );
    }
    let selected: Vec<&Target> = targets
        .iter()
        .filter(|t| {
            sel.all_inferred
                || sel.fields.contains(&t.value)
                || sel.nodes.contains(&t.node_id)
                || (sel.joins
                    && t.node.is_empty()
                    && t.value.starts_with("/recordSet/")
                    && t.value.ends_with("/references"))
        })
        .collect();
    for f in &sel.fields {
        if !targets.iter().any(|t| &t.value == f) {
            return Err(Error::Usage(format!("no inferred value at {f}")));
        }
    }
    let mut outcome = Outcome::default();
    if sel.reject {
        // A file needs a class: an inferred one is replaced, not removed.
        if let Some(t) = selected.iter().find(|t| t.value.ends_with("/additionalType")) {
            return Err(Error::Usage(format!(
                "{} cannot be rejected: a file needs a class; regenerate with --variant-origin or fix the class",
                t.value
            )));
        }
        // Remove values, then their origin entries, last index first so
        // earlier pointers stay valid.
        let mut values: Vec<&str> = selected.iter().map(|t| t.value.as_str()).collect();
        values.sort_by(|a, b| b.cmp(a));
        for v in values {
            remove(&mut doc, v);
        }
        let mut entries: Vec<(&str, usize)> = selected.iter().map(|t| (t.node.as_str(), t.index)).collect();
        entries.sort_by(|a, b| (b.0, b.1).cmp(&(a.0, a.1)));
        for (node, k) in entries {
            let list = format!("{node}/valueOrigins");
            if let Some(Value::Array(a)) = doc.pointer_mut(&list) {
                a.remove(k);
            }
            if doc.pointer(&list).and_then(Value::as_array).is_some_and(Vec::is_empty) {
                remove(&mut doc, &list);
            }
            outcome.rejected += 1;
        }
    } else {
        for t in &selected {
            if let Some(o) = doc.pointer_mut(&format!("{}/valueOrigins/{}", t.node, t.index)) {
                o["confirmed"] = Value::Bool(true);
                outcome.confirmed += 1;
            }
        }
    }
    let out: Sidecar = serde_json::from_value(doc).map_err(|e| Error::Usage(format!("result cannot be read: {e}")))?;
    Ok((out, outcome))
}

/// Remove the value at a JSON pointer: an object member or an array element.
fn remove(doc: &mut Value, pointer: &str) {
    let Some((parent, last)) = pointer.rsplit_once('/') else { return };
    let key = last.replace("~1", "/").replace("~0", "~");
    match doc.pointer_mut(parent) {
        Some(Value::Object(m)) => {
            m.shift_remove(&key);
        }
        Some(Value::Array(a)) => {
            if let Ok(i) = key.parse::<usize>() {
                if i < a.len() {
                    a.remove(i);
                }
            }
        }
        _ => {}
    }
}
