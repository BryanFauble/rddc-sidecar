//! `inspect`: a summary of a sidecar.

use std::collections::BTreeMap;

use serde::Serialize;

use crate::model::*;

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetSummary {
    pub id: String,
    pub class: &'static str,
    pub members: Option<usize>,
    pub includes: Vec<String>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Summary {
    pub id: String,
    pub name: String,
    pub url: String,
    pub interaction: Interaction,
    pub sidecar_type: SidecarType,
    pub files: usize,
    pub bytes: u64,
    pub by_class: BTreeMap<&'static str, usize>,
    pub by_modality: BTreeMap<&'static str, usize>,
    pub sets: Vec<SetSummary>,
    pub record_sets: usize,
    pub subjects: usize,
    pub subjects_by_id_system: BTreeMap<&'static str, usize>,
    pub sensitivity: SensitivityDeclaration,
    pub file_overrides: usize,
    pub unconfirmed_inferred: usize,
}

pub fn summarize(sc: &Sidecar) -> Summary {
    let mut by_class = BTreeMap::new();
    let mut by_modality = BTreeMap::new();
    let mut bytes = 0;
    let mut overrides = 0;
    for (_, f) in sc.files() {
        *by_class.entry(f.additional_type.local_name()).or_insert(0) += 1;
        *by_modality.entry(f.modality.as_str()).or_insert(0) += 1;
        bytes += f.size_bytes().unwrap_or(0);
        overrides += usize::from(f.sensitivity.as_ref().is_some_and(|s| !s.is_empty()));
    }
    let mut subjects_by_id_system = BTreeMap::new();
    for s in &sc.subjects {
        *subjects_by_id_system.entry(s.id_system.as_str()).or_insert(0) += 1;
    }
    let inferred = |o: &ValueOrigin| o.origin == Origin::Inferred && o.confirmed != Some(true);
    let unconfirmed = sc.value_origins.iter().flatten().filter(|o| inferred(o)).count()
        + sc.distribution.iter().flat_map(|d| d.value_origins()).filter(|o| inferred(o)).count();
    Summary {
        id: sc.id.clone(),
        name: sc.name.clone(),
        url: sc.url.clone(),
        interaction: sc.interaction,
        sidecar_type: sc.sidecar_type,
        files: sc.files().count(),
        bytes,
        by_class,
        by_modality,
        sets: sc
            .sets()
            .map(|(_, s)| SetSummary {
                id: s.id.clone(),
                class: s.additional_type.local_name(),
                members: s.has_part.as_ref().map(Vec::len),
                includes: s.includes.clone().unwrap_or_default(),
            })
            .collect(),
        record_sets: sc.record_sets().len(),
        subjects: sc.subjects.len(),
        subjects_by_id_system,
        sensitivity: sc.sensitivity.clone(),
        file_overrides: overrides,
        unconfirmed_inferred: unconfirmed,
    }
}
