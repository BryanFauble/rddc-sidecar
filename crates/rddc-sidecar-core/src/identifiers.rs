//! Direct-identifier heuristics: tabular column names, file keys and subject
//! IDs (requirements NFR-8). Findings name the rule and the column or the kind
//! of match, never the matched value.

use std::sync::OnceLock;

use regex::Regex;

/// Safe Harbor direct identifiers as column names (plan Table 3), lowercase,
/// mapped to the kind of identifier. Ported from the Python prototype.
pub const DIRECT_IDENTIFIER_COLUMNS: &[(&str, &str)] = &[
    ("ssn", "social security number"),
    ("social_security_number", "social security number"),
    ("first", "name"),
    ("last", "name"),
    ("middle", "name"),
    ("maiden", "name"),
    ("first_name", "name"),
    ("last_name", "name"),
    ("middle_name", "name"),
    ("name", "name"),
    ("patient_name", "name"),
    ("surname", "name"),
    ("given_name", "name"),
    ("family_name", "name"),
    ("address", "street address"),
    ("address_1", "street address"),
    ("address_2", "street address"),
    ("street", "street address"),
    ("street_address", "street address"),
    ("phone", "telephone number"),
    ("telephone", "telephone number"),
    ("phone_number", "telephone number"),
    ("fax", "fax number"),
    ("email", "email address"),
    ("email_address", "email address"),
    ("mrn", "medical record number"),
    ("medical_record_number", "medical record number"),
    ("drivers", "license number"),
    ("drivers_license", "license number"),
    ("passport", "passport number"),
    ("url", "URL"),
    ("ip_address", "IP address"),
    ("account_number", "account number"),
    ("member_id", "health plan beneficiary number"),
    ("memberid", "health plan beneficiary number"),
    ("beneficiary_id", "health plan beneficiary number"),
    ("lat", "geolocation"),
    ("lon", "geolocation"),
    ("latitude", "geolocation"),
    ("longitude", "geolocation"),
];

/// Columns holding postal codes (limited data set; accepted, masked at release).
pub const ZIP_COLUMNS: &[&str] = &["zip", "zipcode", "zip_code", "postal_code", "postcode"];

/// Columns that usually hold free text.
pub const FREE_TEXT_COLUMNS: &[&str] =
    &["note", "notes", "note_text", "text", "comment", "comments", "narrative", "description", "reason"];

/// The kind of direct identifier a column name denotes, if any.
pub fn identifier_column(column: &str) -> Option<&'static str> {
    let c = normalize_column(column);
    DIRECT_IDENTIFIER_COLUMNS.iter().find(|(k, _)| *k == c).map(|(_, v)| *v)
}

pub fn is_zip_column(column: &str) -> bool {
    ZIP_COLUMNS.contains(&normalize_column(column).as_str())
}

pub fn is_free_text_column(column: &str) -> bool {
    FREE_TEXT_COLUMNS.contains(&normalize_column(column).as_str())
}

pub fn is_date_column(column: &str) -> bool {
    let c = normalize_column(column);
    c.contains("date") || c.contains("time") || c == "dob" || c.contains("birth")
}

fn normalize_column(column: &str) -> String {
    column.trim().trim_start_matches('\u{feff}').trim_matches('"').to_lowercase().replace([' ', '-'], "_")
}

/// Words that are not names when they appear in file keys: FHIR resource
/// types, OMOP tables, Synthea CSV tables and common batch vocabulary.
const KEY_WORDS: &[&str] = &[
    "fhir",
    "omop",
    "ccda",
    "cda",
    "csv",
    "tsv",
    "json",
    "ndjson",
    "jsonl",
    "xml",
    "txt",
    "pdf",
    "rtf",
    "parquet",
    "bundle",
    "bundles",
    "export",
    "data",
    "file",
    "files",
    "part",
    "batch",
    "notes",
    "note",
    "text",
    "metadata",
    "sidecar",
    "rddc",
    "parameters",
    "manifest",
    "readme",
    "dictionary",
    "codebook",
    "site",
    "source",
    "cdm",
    "registry",
    "visits",
    "patients",
    "patient",
    "claims",
    "payers",
    "payer",
    "transitions",
    "supplies",
    "imaging",
    "studies",
    "immunizations",
    "medications",
    "allergies",
    "careplans",
    "organizations",
    "providers",
    "conditions",
    "encounters",
    "procedures",
    "observations",
    "devices",
    "hospital",
    "practitioner",
    "information",
    "output",
    "massachusetts",
    "synthea",
    "genomics",
    "reads",
    "sample",
    "samples",
    "consent",
    "notice",
    "images",
    "image",
    // FHIR R4 resource types seen in bulk exports
    "account",
    "allergyintolerance",
    "appointment",
    "careplan",
    "careteam",
    "claim",
    "claimresponse",
    "condition",
    "consent",
    "coverage",
    "device",
    "diagnosticreport",
    "documentreference",
    "encounter",
    "explanationofbenefit",
    "familymemberhistory",
    "goal",
    "imagingstudy",
    "immunization",
    "location",
    "medication",
    "medicationadministration",
    "medicationdispense",
    "medicationrequest",
    "medicationstatement",
    "observation",
    "organization",
    "practitionerrole",
    "procedure",
    "provenance",
    "questionnaire",
    "questionnaireresponse",
    "relatedperson",
    "servicerequest",
    "specimen",
    "supplydelivery",
    "list",
    "group",
    "media",
    // OMOP CDM table name parts
    "person",
    "period",
    "visit",
    "occurrence",
    "detail",
    "drug",
    "exposure",
    "measurement",
    "death",
    "specimen",
    "cost",
    "era",
    "dose",
    "episode",
    "event",
    "concept",
    "vocabulary",
    "domain",
    "relationship",
    "ancestor",
    "synonym",
    "strength",
    "cohort",
    "definition",
    "care",
    "provider",
    "plan",
    "fact",
    "nlp",
];

fn re(cell: &'static OnceLock<Regex>, pat: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pat).expect("valid regex"))
}

fn uuid_re() -> &'static Regex {
    static R: OnceLock<Regex> = OnceLock::new();
    re(&R, r"[0-9a-fA-F]{8}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{4}-[0-9a-fA-F]{12}")
}

/// What kind of identifier a file key appears to contain, if any.
///
/// Name-like means a capitalised word directly followed by digits (Synthea's
/// `Aliza77_Larkin917`), or two adjacent capitalised words that are not known
/// vocabulary (`John_Smith`).
pub fn identifier_in_key(key: &str) -> Option<&'static str> {
    static SSN: OnceLock<Regex> = OnceLock::new();
    static EMAIL: OnceLock<Regex> = OnceLock::new();
    static PHONE: OnceLock<Regex> = OnceLock::new();
    static NAME_DIGITS: OnceLock<Regex> = OnceLock::new();
    static WORD: OnceLock<Regex> = OnceLock::new();
    let k = uuid_re().replace_all(key, "-");
    if re(&SSN, r"(^|[^0-9])[0-9]{3}-[0-9]{2}-[0-9]{4}([^0-9]|$)").is_match(&k) {
        return Some("an SSN pattern");
    }
    if re(&EMAIL, r"[A-Za-z0-9._%+-]+@[A-Za-z0-9.-]+\.[A-Za-z]{2,}").is_match(&k) {
        return Some("an email address pattern");
    }
    if re(&PHONE, r"(^|[^0-9])\(?[0-9]{3}\)?[-. ][0-9]{3}[-. ][0-9]{4}([^0-9]|$)").is_match(&k) {
        return Some("a telephone number pattern");
    }
    for seg in k.split('/') {
        for m in re(&NAME_DIGITS, r"[A-Z][a-z]{2,}[0-9]+").find_iter(seg) {
            let word: String = m.as_str().chars().take_while(|c| c.is_alphabetic()).collect();
            if !is_key_word(&word) {
                return Some("a name-like token");
            }
        }
        let words: Vec<&str> = re(&WORD, r"[A-Za-z]+").find_iter(seg).map(|m| m.as_str()).collect();
        for pair in words.windows(2) {
            if pair.iter().all(|w| is_capitalised(w) && !is_key_word(w)) {
                return Some("a name-like token");
            }
        }
    }
    None
}

fn is_capitalised(w: &str) -> bool {
    let mut cs = w.chars();
    w.len() >= 3 && cs.next().is_some_and(|c| c.is_ascii_uppercase()) && cs.all(|c| c.is_ascii_lowercase())
}

fn is_key_word(w: &str) -> bool {
    let l = w.to_lowercase();
    KEY_WORDS.contains(&l.as_str()) || KEY_WORDS.contains(&l.trim_end_matches('s'))
}

/// Whether a subject ID looks like a person's name rather than a code.
pub fn subject_id_name_like(id: &str) -> bool {
    identifier_in_key(id).is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn synthea_names_are_flagged() {
        assert!(identifier_in_key("fhir/Aliza77_Larkin917_a003629e-fdbc-547b-135e-9249cd36a1d6.json").is_some());
        assert!(identifier_in_key("notes/John_Smith.txt").is_some());
    }

    #[test]
    fn resource_and_table_names_are_not_flagged() {
        for k in [
            "fhir/Patient.ndjson",
            "fhir/Claim.ndjson",
            "fhir/Location.1793223578049.ndjson",
            "fhir/MedicationRequest.ndjson",
            "omop/observation_period.csv",
            "registry/Visits_Dictionary.csv",
            "ccda/0000/doc_0000001.xml",
            "2026-10-28/batch.csv",
            "metadata/2026_10_28T21_39_38Z_30_Massachusetts_30529600_2cc1_49d1_80fd_38dec6eece44.json",
        ] {
            assert_eq!(identifier_in_key(k), None, "{k}");
        }
    }

    #[test]
    fn patterns() {
        assert_eq!(identifier_in_key("x/123-45-6789.pdf"), Some("an SSN pattern"));
        assert_eq!(identifier_in_key("x/jane.doe@example.org.txt"), Some("an email address pattern"));
        assert_eq!(identifier_in_key("x/617-555-0100.wav"), Some("a telephone number pattern"));
    }

    #[test]
    fn columns() {
        assert_eq!(identifier_column("SSN"), Some("social security number"));
        assert_eq!(identifier_column("FIRST"), Some("name"));
        assert_eq!(identifier_column("person_id"), None);
        assert!(is_zip_column("ZIP"));
    }
}
