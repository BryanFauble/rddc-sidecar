//! OMOP CDM 5.4 table catalogue, used to recognise tables from column headers.
//!
//! Column lists follow the OHDSI CommonDataModel DDLs for CDM v5.4, with the
//! columns that differ in v5.3 recorded so the CDM version can be inferred.
//! Ported from the Python prototype's `omop_cdm.py`.

/// Columns per CDM 5.4 table (lowercase, in DDL order).
pub const CDM54: &[(&str, &[&str])] = &[
    (
        "person",
        &[
            "person_id",
            "gender_concept_id",
            "year_of_birth",
            "month_of_birth",
            "day_of_birth",
            "birth_datetime",
            "race_concept_id",
            "ethnicity_concept_id",
            "location_id",
            "provider_id",
            "care_site_id",
            "person_source_value",
            "gender_source_value",
            "gender_source_concept_id",
            "race_source_value",
            "race_source_concept_id",
            "ethnicity_source_value",
            "ethnicity_source_concept_id",
        ],
    ),
    (
        "observation_period",
        &[
            "observation_period_id",
            "person_id",
            "observation_period_start_date",
            "observation_period_end_date",
            "period_type_concept_id",
        ],
    ),
    (
        "visit_occurrence",
        &[
            "visit_occurrence_id",
            "person_id",
            "visit_concept_id",
            "visit_start_date",
            "visit_start_datetime",
            "visit_end_date",
            "visit_end_datetime",
            "visit_type_concept_id",
            "provider_id",
            "care_site_id",
            "visit_source_value",
            "visit_source_concept_id",
            "admitted_from_concept_id",
            "admitted_from_source_value",
            "discharged_to_concept_id",
            "discharged_to_source_value",
            "preceding_visit_occurrence_id",
        ],
    ),
    (
        "visit_detail",
        &[
            "visit_detail_id",
            "person_id",
            "visit_detail_concept_id",
            "visit_detail_start_date",
            "visit_detail_start_datetime",
            "visit_detail_end_date",
            "visit_detail_end_datetime",
            "visit_detail_type_concept_id",
            "provider_id",
            "care_site_id",
            "visit_detail_source_value",
            "visit_detail_source_concept_id",
            "admitted_from_concept_id",
            "admitted_from_source_value",
            "discharged_to_source_value",
            "discharged_to_concept_id",
            "preceding_visit_detail_id",
            "parent_visit_detail_id",
            "visit_occurrence_id",
        ],
    ),
    (
        "condition_occurrence",
        &[
            "condition_occurrence_id",
            "person_id",
            "condition_concept_id",
            "condition_start_date",
            "condition_start_datetime",
            "condition_end_date",
            "condition_end_datetime",
            "condition_type_concept_id",
            "condition_status_concept_id",
            "stop_reason",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "condition_source_value",
            "condition_source_concept_id",
            "condition_status_source_value",
        ],
    ),
    (
        "drug_exposure",
        &[
            "drug_exposure_id",
            "person_id",
            "drug_concept_id",
            "drug_exposure_start_date",
            "drug_exposure_start_datetime",
            "drug_exposure_end_date",
            "drug_exposure_end_datetime",
            "verbatim_end_date",
            "drug_type_concept_id",
            "stop_reason",
            "refills",
            "quantity",
            "days_supply",
            "sig",
            "route_concept_id",
            "lot_number",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "drug_source_value",
            "drug_source_concept_id",
            "route_source_value",
            "dose_unit_source_value",
        ],
    ),
    (
        "procedure_occurrence",
        &[
            "procedure_occurrence_id",
            "person_id",
            "procedure_concept_id",
            "procedure_date",
            "procedure_datetime",
            "procedure_end_date",
            "procedure_end_datetime",
            "procedure_type_concept_id",
            "modifier_concept_id",
            "quantity",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "procedure_source_value",
            "procedure_source_concept_id",
            "modifier_source_value",
        ],
    ),
    (
        "device_exposure",
        &[
            "device_exposure_id",
            "person_id",
            "device_concept_id",
            "device_exposure_start_date",
            "device_exposure_start_datetime",
            "device_exposure_end_date",
            "device_exposure_end_datetime",
            "device_type_concept_id",
            "unique_device_id",
            "production_id",
            "quantity",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "device_source_value",
            "device_source_concept_id",
            "unit_concept_id",
            "unit_source_value",
            "unit_source_concept_id",
        ],
    ),
    (
        "measurement",
        &[
            "measurement_id",
            "person_id",
            "measurement_concept_id",
            "measurement_date",
            "measurement_datetime",
            "measurement_time",
            "measurement_type_concept_id",
            "operator_concept_id",
            "value_as_number",
            "value_as_concept_id",
            "unit_concept_id",
            "range_low",
            "range_high",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "measurement_source_value",
            "measurement_source_concept_id",
            "unit_source_value",
            "unit_source_concept_id",
            "value_source_value",
            "measurement_event_id",
            "meas_event_field_concept_id",
        ],
    ),
    (
        "observation",
        &[
            "observation_id",
            "person_id",
            "observation_concept_id",
            "observation_date",
            "observation_datetime",
            "observation_type_concept_id",
            "value_as_number",
            "value_as_string",
            "value_as_concept_id",
            "qualifier_concept_id",
            "unit_concept_id",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "observation_source_value",
            "observation_source_concept_id",
            "unit_source_value",
            "qualifier_source_value",
            "value_source_value",
            "observation_event_id",
            "obs_event_field_concept_id",
        ],
    ),
    (
        "death",
        &[
            "person_id",
            "death_date",
            "death_datetime",
            "death_type_concept_id",
            "cause_concept_id",
            "cause_source_value",
            "cause_source_concept_id",
        ],
    ),
    (
        "note",
        &[
            "note_id",
            "person_id",
            "note_date",
            "note_datetime",
            "note_type_concept_id",
            "note_class_concept_id",
            "note_title",
            "note_text",
            "encoding_concept_id",
            "language_concept_id",
            "provider_id",
            "visit_occurrence_id",
            "visit_detail_id",
            "note_source_value",
            "note_event_id",
            "note_event_field_concept_id",
        ],
    ),
    (
        "note_nlp",
        &[
            "note_nlp_id",
            "note_id",
            "section_concept_id",
            "snippet",
            "offset",
            "lexical_variant",
            "note_nlp_concept_id",
            "note_nlp_source_concept_id",
            "nlp_system",
            "nlp_date",
            "nlp_datetime",
            "term_exists",
            "term_temporal",
            "term_modifiers",
        ],
    ),
    (
        "specimen",
        &[
            "specimen_id",
            "person_id",
            "specimen_concept_id",
            "specimen_type_concept_id",
            "specimen_date",
            "specimen_datetime",
            "quantity",
            "unit_concept_id",
            "anatomic_site_concept_id",
            "disease_status_concept_id",
            "specimen_source_id",
            "specimen_source_value",
            "unit_source_value",
            "anatomic_site_source_value",
            "disease_status_source_value",
        ],
    ),
    (
        "fact_relationship",
        &["domain_concept_id_1", "fact_id_1", "domain_concept_id_2", "fact_id_2", "relationship_concept_id"],
    ),
    (
        "location",
        &[
            "location_id",
            "address_1",
            "address_2",
            "city",
            "state",
            "zip",
            "county",
            "location_source_value",
            "country_concept_id",
            "country_source_value",
            "latitude",
            "longitude",
        ],
    ),
    (
        "care_site",
        &[
            "care_site_id",
            "care_site_name",
            "place_of_service_concept_id",
            "location_id",
            "care_site_source_value",
            "place_of_service_source_value",
        ],
    ),
    (
        "provider",
        &[
            "provider_id",
            "provider_name",
            "npi",
            "dea",
            "specialty_concept_id",
            "care_site_id",
            "year_of_birth",
            "gender_concept_id",
            "provider_source_value",
            "specialty_source_value",
            "specialty_source_concept_id",
            "gender_source_value",
            "gender_source_concept_id",
        ],
    ),
    (
        "payer_plan_period",
        &[
            "payer_plan_period_id",
            "person_id",
            "payer_plan_period_start_date",
            "payer_plan_period_end_date",
            "payer_concept_id",
            "payer_source_value",
            "payer_source_concept_id",
            "plan_concept_id",
            "plan_source_value",
            "plan_source_concept_id",
            "sponsor_concept_id",
            "sponsor_source_value",
            "sponsor_source_concept_id",
            "family_source_value",
            "stop_reason_concept_id",
            "stop_reason_source_value",
            "stop_reason_source_concept_id",
        ],
    ),
    (
        "cost",
        &[
            "cost_id",
            "cost_event_id",
            "cost_domain_id",
            "cost_type_concept_id",
            "currency_concept_id",
            "total_charge",
            "total_cost",
            "total_paid",
            "paid_by_payer",
            "paid_by_patient",
            "paid_patient_copay",
            "paid_patient_coinsurance",
            "paid_patient_deductible",
            "paid_by_primary",
            "paid_ingredient_cost",
            "paid_dispensing_fee",
            "payer_plan_period_id",
            "amount_allowed",
            "revenue_code_concept_id",
            "revenue_code_source_value",
            "drg_concept_id",
            "drg_source_value",
        ],
    ),
    (
        "drug_era",
        &[
            "drug_era_id",
            "person_id",
            "drug_concept_id",
            "drug_era_start_date",
            "drug_era_end_date",
            "drug_exposure_count",
            "gap_days",
        ],
    ),
    (
        "dose_era",
        &[
            "dose_era_id",
            "person_id",
            "drug_concept_id",
            "unit_concept_id",
            "dose_value",
            "dose_era_start_date",
            "dose_era_end_date",
        ],
    ),
    (
        "condition_era",
        &[
            "condition_era_id",
            "person_id",
            "condition_concept_id",
            "condition_era_start_date",
            "condition_era_end_date",
            "condition_occurrence_count",
        ],
    ),
    (
        "episode",
        &[
            "episode_id",
            "person_id",
            "episode_concept_id",
            "episode_start_date",
            "episode_start_datetime",
            "episode_end_date",
            "episode_end_datetime",
            "episode_parent_id",
            "episode_number",
            "episode_object_concept_id",
            "episode_type_concept_id",
            "episode_source_value",
            "episode_source_concept_id",
        ],
    ),
    ("episode_event", &["episode_id", "event_id", "episode_event_field_concept_id"]),
    (
        "metadata",
        &[
            "metadata_id",
            "metadata_concept_id",
            "metadata_type_concept_id",
            "name",
            "value_as_string",
            "value_as_concept_id",
            "value_as_number",
            "metadata_date",
            "metadata_datetime",
        ],
    ),
    (
        "cdm_source",
        &[
            "cdm_source_name",
            "cdm_source_abbreviation",
            "cdm_holder",
            "source_description",
            "source_documentation_reference",
            "cdm_etl_reference",
            "source_release_date",
            "cdm_release_date",
            "cdm_version",
            "cdm_version_concept_id",
            "vocabulary_version",
        ],
    ),
    (
        "concept",
        &[
            "concept_id",
            "concept_name",
            "domain_id",
            "vocabulary_id",
            "concept_class_id",
            "standard_concept",
            "concept_code",
            "valid_start_date",
            "valid_end_date",
            "invalid_reason",
        ],
    ),
    (
        "vocabulary",
        &["vocabulary_id", "vocabulary_name", "vocabulary_reference", "vocabulary_version", "vocabulary_concept_id"],
    ),
    ("domain", &["domain_id", "domain_name", "domain_concept_id"]),
    ("concept_class", &["concept_class_id", "concept_class_name", "concept_class_concept_id"]),
    (
        "concept_relationship",
        &["concept_id_1", "concept_id_2", "relationship_id", "valid_start_date", "valid_end_date", "invalid_reason"],
    ),
    (
        "relationship",
        &[
            "relationship_id",
            "relationship_name",
            "is_hierarchical",
            "defines_ancestry",
            "reverse_relationship_id",
            "relationship_concept_id",
        ],
    ),
    ("concept_synonym", &["concept_id", "concept_synonym_name", "language_concept_id"]),
    (
        "concept_ancestor",
        &["ancestor_concept_id", "descendant_concept_id", "min_levels_of_separation", "max_levels_of_separation"],
    ),
    (
        "source_to_concept_map",
        &[
            "source_code",
            "source_concept_id",
            "source_vocabulary_id",
            "source_code_description",
            "target_concept_id",
            "target_vocabulary_id",
            "valid_start_date",
            "valid_end_date",
            "invalid_reason",
        ],
    ),
    (
        "drug_strength",
        &[
            "drug_concept_id",
            "ingredient_concept_id",
            "amount_value",
            "amount_unit_concept_id",
            "numerator_value",
            "numerator_unit_concept_id",
            "denominator_value",
            "denominator_unit_concept_id",
            "box_size",
            "valid_start_date",
            "valid_end_date",
            "invalid_reason",
        ],
    ),
    ("cohort", &["cohort_definition_id", "subject_id", "cohort_start_date", "cohort_end_date"]),
    (
        "cohort_definition",
        &[
            "cohort_definition_id",
            "cohort_definition_name",
            "cohort_definition_description",
            "definition_type_concept_id",
            "cohort_definition_syntax",
            "subject_concept_id",
            "cohort_initiation_date",
        ],
    ),
];

/// Columns that exist only in 5.4 (added or renamed since 5.3).
pub const ONLY_54: &[(&str, &[&str])] = &[
    (
        "visit_occurrence",
        &[
            "admitted_from_concept_id",
            "admitted_from_source_value",
            "discharged_to_concept_id",
            "discharged_to_source_value",
        ],
    ),
    (
        "visit_detail",
        &[
            "admitted_from_concept_id",
            "admitted_from_source_value",
            "discharged_to_concept_id",
            "discharged_to_source_value",
            "parent_visit_detail_id",
        ],
    ),
    ("procedure_occurrence", &["procedure_end_date", "procedure_end_datetime"]),
    ("device_exposure", &["production_id", "unit_concept_id", "unit_source_concept_id", "unit_source_value"]),
    ("measurement", &["meas_event_field_concept_id", "measurement_event_id", "unit_source_concept_id"]),
    ("observation", &["obs_event_field_concept_id", "observation_event_id", "value_source_value"]),
    ("note", &["note_event_field_concept_id", "note_event_id"]),
    ("location", &["country_concept_id", "country_source_value", "latitude", "longitude"]),
    ("cdm_source", &["cdm_version_concept_id"]),
    (
        "episode",
        &[
            "episode_concept_id",
            "episode_end_date",
            "episode_end_datetime",
            "episode_id",
            "episode_number",
            "episode_object_concept_id",
            "episode_parent_id",
            "episode_source_concept_id",
            "episode_source_value",
            "episode_start_date",
            "episode_start_datetime",
            "episode_type_concept_id",
            "person_id",
        ],
    ),
    ("episode_event", &["episode_event_field_concept_id", "episode_id", "event_id"]),
];

/// Columns that exist only in 5.3 (removed or renamed in 5.4).
pub const ONLY_53: &[(&str, &[&str])] = &[
    (
        "visit_occurrence",
        &[
            "admitting_source_concept_id",
            "admitting_source_value",
            "discharge_to_concept_id",
            "discharge_to_source_value",
        ],
    ),
    (
        "visit_detail",
        &[
            "admitting_source_concept_id",
            "admitting_source_value",
            "discharge_to_concept_id",
            "discharge_to_source_value",
            "visit_detail_parent_id",
        ],
    ),
];

/// Tables an OMOP CDM instance needs (rule `conformance.omop_required_tables`).
pub const REQUIRED_TABLES: &[&str] = &["person", "observation_period"];

/// The best OMOP table match for a header.
#[derive(Debug, Clone, PartialEq)]
pub struct OmopMatch {
    pub table: &'static str,
    /// Fraction of the table's 5.4 columns present in the header.
    pub overlap: f64,
    /// `Some("5.4")` or `Some("5.3")` when version-specific columns decide it.
    pub version_hint: Option<&'static str>,
    pub name_matched: bool,
}

fn lookup(list: &'static [(&'static str, &'static [&'static str])], table: &str) -> &'static [&'static str] {
    list.iter().find(|(t, _)| *t == table).map(|(_, c)| *c).unwrap_or(&[])
}

/// Columns of a CDM 5.4 table, or `None` when the table is not in CDM 5.4.
pub fn table_columns(table: &str) -> Option<&'static [&'static str]> {
    CDM54.iter().find(|(t, _)| *t == table).map(|(_, c)| *c)
}

/// Match a header against the catalogue.
///
/// A match needs either the file stem to equal a table name with at least 60%
/// column overlap, or a unique table with at least 80% overlap when the stem
/// does not help.
pub fn match_table(header: &[String], stem: &str) -> Option<OmopMatch> {
    let cols: std::collections::BTreeSet<String> =
        header.iter().map(|c| c.trim().trim_matches('"').to_lowercase()).filter(|c| !c.is_empty()).collect();
    if cols.is_empty() {
        return None;
    }
    let stem = stem.to_lowercase();
    let mut candidates = Vec::new();
    for (table, tcols) in CDM54 {
        let only53 = lookup(ONLY_53, table);
        let inter = cols.iter().filter(|c| tcols.contains(&c.as_str()) || only53.contains(&c.as_str())).count();
        if inter == 0 {
            continue;
        }
        let overlap = cols.iter().filter(|c| tcols.contains(&c.as_str())).count() as f64 / tcols.len() as f64;
        let version_hint = if cols.iter().any(|c| lookup(ONLY_54, table).contains(&c.as_str())) {
            Some("5.4")
        } else if cols.iter().any(|c| only53.contains(&c.as_str())) {
            Some("5.3")
        } else {
            None
        };
        candidates.push(OmopMatch { table, overlap, version_hint, name_matched: stem == *table });
    }
    let best = |it: Vec<&OmopMatch>| it.into_iter().max_by(|a, b| a.overlap.total_cmp(&b.overlap)).cloned();
    let named: Vec<&OmopMatch> = candidates.iter().filter(|c| c.name_matched && c.overlap >= 0.6).collect();
    if !named.is_empty() {
        return best(named);
    }
    let strong: Vec<&OmopMatch> = candidates.iter().filter(|c| c.overlap >= 0.8).collect();
    if strong.len() == 1 {
        return best(strong);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn h(cols: &[&str]) -> Vec<String> {
        cols.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn matches_by_name_and_columns() {
        let m = match_table(&h(table_columns("person").unwrap()), "person").unwrap();
        assert_eq!(m.table, "person");
        assert!(m.name_matched);
        let m = match_table(&h(table_columns("observation_period").unwrap()), "op").unwrap();
        assert_eq!(m.table, "observation_period");
    }

    #[test]
    fn version_hint_from_columns() {
        let m = match_table(&h(table_columns("visit_occurrence").unwrap()), "visit_occurrence").unwrap();
        assert_eq!(m.version_hint, Some("5.4"));
    }

    #[test]
    fn unrelated_header_does_not_match() {
        assert!(match_table(&h(&["Id", "BIRTHDATE", "FIRST"]), "patients").is_none());
    }
}
