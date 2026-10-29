//! Pinned standard versions for file-set `conformsTo` (schema, FileSet).

pub const FHIR_R4: &str = "http://hl7.org/fhir/R4";
pub const US_CORE_PREFIX: &str = "http://hl7.org/fhir/us/core/STU";
pub const US_CORE_61: &str = "http://hl7.org/fhir/us/core/STU6.1";
pub const OMOP_CDM_54: &str = "https://ohdsi.github.io/CommonDataModel/cdm54.html";
pub const CCDA_21: &str = "http://hl7.org/cda/us/ccda/2.1";

/// Values the validator accepts (rule `conformance.pinned_standard`).
pub const PINNED: &[&str] = &[FHIR_R4, US_CORE_61, OMOP_CDM_54, CCDA_21];
