//! Pinned standard versions for file-set `conformsTo` (schema, FileSet).

pub const FHIR_R4: &str = "http://hl7.org/fhir/R4";
pub const US_CORE_PREFIX: &str = "http://hl7.org/fhir/us/core/STU";
pub const US_CORE_61: &str = "http://hl7.org/fhir/us/core/STU6.1";
pub const OMOP_CDM_54: &str = "https://ohdsi.github.io/CommonDataModel/cdm54.html";
pub const CCDA_21: &str = "http://hl7.org/cda/us/ccda/2.1";
/// HL7 Personal Health Device IG 2.0.0, for device data in FHIR.
pub const FHIR_PHD_2: &str = "http://hl7.org/fhir/uv/phd/STU2";
/// IEEE 1752.1-2021, for sleep and physical activity measures.
pub const IEEE_1752_1: &str = "https://standards.ieee.org/ieee/1752.1/6982/";

/// Values the validator accepts (rule `conformance.pinned_standard`); the
/// pinned list in the schema's FileSet `conformsTo` description.
pub const PINNED: &[&str] = &[FHIR_R4, US_CORE_61, FHIR_PHD_2, OMOP_CDM_54, CCDA_21, IEEE_1752_1];
