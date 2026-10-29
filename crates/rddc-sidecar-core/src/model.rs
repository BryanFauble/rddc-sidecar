//! Serde types for the sidecar and the source descriptor (schema 0.1.0).
//!
//! Written by hand: LinkML's `gen-rust` cannot process the schema yet (see the
//! tool spec, section 3.1). Field order is serialization order.
//!
//! Distribution items are two structs, [`FileObject`] and [`FileSet`], that
//! carry the union of their subclasses' fields; `additionalType` is an enum
//! naming the RDDC class. Which fields a class requires or allows is enforced
//! by the JSON Schema stage, which validates every item against
//! `$defs/<class>` before typed deserialization. This avoids one struct per
//! class (and serde's `flatten`, which cannot be combined with
//! `deny_unknown_fields`) while keeping unknown fields an error.

use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;

macro_rules! string_enum {
    ($(#[$m:meta])* $name:ident { $($variant:ident = $s:literal),+ $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        pub enum $name {
            $(#[serde(rename = $s)] $variant,)+
        }
        impl $name {
            pub const ALL: &'static [$name] = &[$($name::$variant,)+];
            pub fn as_str(self) -> &'static str {
                match self { $($name::$variant => $s,)+ }
            }
            pub fn parse(s: &str) -> Option<Self> {
                match s { $($s => Some($name::$variant),)+ _ => None }
            }
        }
        impl std::fmt::Display for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(self.as_str())
            }
        }
    };
}

string_enum!(SidecarType { Deposit = "deposit", Derived = "derived" });

string_enum!(Interaction {
    Upsert = "upsert",
    Withdraw = "withdraw",
    Restrict = "restrict",
    Consent = "consent",
});

string_enum!(Modality {
    ClinicalFhir = "clinical_fhir",
    ClinicalOmop = "clinical_omop",
    ClinicalCcda = "clinical_ccda",
    ClinicalTabular = "clinical_tabular",
    ClinicalText = "clinical_text",
    Consent = "consent",
    Genomics = "genomics",
    Imaging = "imaging",
    Video = "video",
    Audio = "audio",
    Wearable = "wearable",
    Metadata = "metadata",
    Other = "other",
});

string_enum!(Compression { Gzip = "gzip", Bzip2 = "bzip2", Xz = "xz", Zstd = "zstd" });

string_enum!(BundleType {
    Collection = "collection",
    Transaction = "transaction",
    Batch = "batch",
    Document = "document",
    Searchset = "searchset",
    Message = "message",
});

string_enum!(Origin { Declared = "declared", Detected = "detected", Inferred = "inferred" });

string_enum!(IdSystem {
    Contributor = "contributor",
    FhirPatientId = "fhir_patient_id",
    FhirPatientIdentifier = "fhir_patient_identifier",
    OmopPersonSourceValue = "omop_person_source_value",
    OmopPersonId = "omop_person_id",
    CcdaRecordTarget = "ccda_record_target",
});

string_enum!(AgentType {
    SoftwareApplication = "sc:SoftwareApplication",
    Organization = "sc:Organization",
    Person = "sc:Person",
});

string_enum!(
    /// The RDDC class of a file (`additionalType` of a `cr:FileObject`).
    FileClass {
        FhirBundleFile = "rddc:FhirBundleFile",
        FhirResourceFile = "rddc:FhirResourceFile",
        FhirNdjsonFile = "rddc:FhirNdjsonFile",
        OmopTableFile = "rddc:OmopTableFile",
        CcdaDocumentFile = "rddc:CcdaDocumentFile",
        TabularFile = "rddc:TabularFile",
        ClinicalDocumentFile = "rddc:ClinicalDocumentFile",
        DocumentationFile = "rddc:DocumentationFile",
        SequenceReadsFile = "rddc:SequenceReadsFile",
        AlignmentFile = "rddc:AlignmentFile",
        VariantFile = "rddc:VariantFile",
        IndexFile = "rddc:IndexFile",
        ImagingFile = "rddc:ImagingFile",
        MediaFile = "rddc:MediaFile",
        GenericFile = "rddc:GenericFile",
    }
);

string_enum!(
    /// The RDDC class of a file set (`additionalType` of a `cr:FileSet`).
    SetClass {
        FhirBulkExport = "rddc:FhirBulkExport",
        FhirBundleCollection = "rddc:FhirBundleCollection",
        OmopCdmInstance = "rddc:OmopCdmInstance",
        CcdaDocumentSet = "rddc:CcdaDocumentSet",
        TabularDataset = "rddc:TabularDataset",
        DocumentSet = "rddc:DocumentSet",
        FileCollection = "rddc:FileCollection",
    }
);

impl FileClass {
    /// The class name without the `rddc:` prefix, as used in `$defs`.
    pub fn local_name(self) -> &'static str {
        &self.as_str()[5..]
    }
    /// Classes whose schema requires `subjectIds`.
    pub fn requires_subject_ids(self) -> bool {
        matches!(self, FileClass::FhirBundleFile | FileClass::CcdaDocumentFile | FileClass::ClinicalDocumentFile)
    }
}

impl SetClass {
    pub fn local_name(self) -> &'static str {
        &self.as_str()[5..]
    }
}

/// `{"@id": ...}`.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NodeRef {
    #[serde(rename = "@id")]
    pub id: String,
}

impl NodeRef {
    pub fn new(id: impl Into<String>) -> Self {
        NodeRef { id: id.into() }
    }
}

/// Deserialize `null` as `None` like an absent field (the generated schema
/// allows `null` for optional slots).
fn nullable<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(d)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Sidecar {
    #[serde(rename = "@context")]
    pub context: Value,
    #[serde(rename = "@id")]
    pub id: String,
    #[serde(rename = "@type")]
    pub type_: String,
    pub conforms_to: Vec<String>,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub url: String,
    pub date_created: String,
    pub was_attributed_to: Agent,
    pub sidecar_type: SidecarType,
    pub contributor_id: String,
    pub source_id: String,
    pub batch_id: String,
    pub interaction: Interaction,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub notice_ref: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub register_version: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub supersedes_batch: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub retired_files: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub was_derived_from: Option<Vec<NodeRef>>,
    pub sensitivity: SensitivityDeclaration,
    pub subjects: Vec<SubjectEntry>,
    pub distribution: Vec<DistributionItem>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub record_set: Option<Vec<RecordSet>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub value_origins: Option<Vec<ValueOrigin>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub additional_property: Option<Vec<PropertyValue>>,
}

impl Sidecar {
    pub fn files(&self) -> impl Iterator<Item = (usize, &FileObject)> {
        self.distribution.iter().enumerate().filter_map(|(i, d)| match d {
            DistributionItem::File(f) => Some((i, f)),
            DistributionItem::Set(_) => None,
        })
    }
    pub fn sets(&self) -> impl Iterator<Item = (usize, &FileSet)> {
        self.distribution.iter().enumerate().filter_map(|(i, d)| match d {
            DistributionItem::Set(s) => Some((i, s)),
            DistributionItem::File(_) => None,
        })
    }
    pub fn record_sets(&self) -> &[RecordSet] {
        self.record_set.as_deref().unwrap_or(&[])
    }
    pub fn is_synthetic(&self) -> bool {
        self.sensitivity.synthetic == Some(true)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Agent {
    #[serde(rename = "@type")]
    pub type_: AgentType,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub software_version: Option<String>,
}

/// The four `contains*` flags, shared by the header and per-file overrides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Flag {
    ContainsDates,
    ContainsZipCodes,
    ContainsFreeText,
    ContainsBiometricIdentifiers,
}

impl Flag {
    pub const ALL: [Flag; 4] =
        [Flag::ContainsDates, Flag::ContainsZipCodes, Flag::ContainsFreeText, Flag::ContainsBiometricIdentifiers];
    pub fn as_str(self) -> &'static str {
        match self {
            Flag::ContainsDates => "containsDates",
            Flag::ContainsZipCodes => "containsZipCodes",
            Flag::ContainsFreeText => "containsFreeText",
            Flag::ContainsBiometricIdentifiers => "containsBiometricIdentifiers",
        }
    }
    pub fn parse(s: &str) -> Option<Flag> {
        Flag::ALL.into_iter().find(|f| f.as_str() == s)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SensitivityDeclaration {
    pub direct_identifiers_removed: bool,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub synthetic: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_dates: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_zip_codes: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_free_text: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_biometric_identifiers: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FileSensitivity {
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_dates: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_zip_codes: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_free_text: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub contains_biometric_identifiers: Option<bool>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub notes: Option<String>,
}

macro_rules! flag_access {
    ($t:ty) => {
        impl $t {
            pub fn flag(&self, f: Flag) -> Option<bool> {
                match f {
                    Flag::ContainsDates => self.contains_dates,
                    Flag::ContainsZipCodes => self.contains_zip_codes,
                    Flag::ContainsFreeText => self.contains_free_text,
                    Flag::ContainsBiometricIdentifiers => self.contains_biometric_identifiers,
                }
            }
            pub fn set_flag(&mut self, f: Flag, v: Option<bool>) {
                match f {
                    Flag::ContainsDates => self.contains_dates = v,
                    Flag::ContainsZipCodes => self.contains_zip_codes = v,
                    Flag::ContainsFreeText => self.contains_free_text = v,
                    Flag::ContainsBiometricIdentifiers => self.contains_biometric_identifiers = v,
                }
            }
        }
    };
}
flag_access!(SensitivityDeclaration);
flag_access!(FileSensitivity);

impl FileSensitivity {
    pub fn is_empty(&self) -> bool {
        Flag::ALL.iter().all(|f| self.flag(*f).is_none()) && self.notes.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SubjectEntry {
    pub subject_id: String,
    pub id_system: IdSystem,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub identifier_system_uri: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub consent_ref: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub additional_property: Option<Vec<PropertyValue>>,
}

/// A schema.org PropertyValue: `Extension`, `ExternalIdentifier`,
/// `ProcessingHint` and `Parameter` share this shape; their key patterns are
/// checked by the schema stage.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct PropertyValue {
    #[serde(rename = "@type", default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub type_: Option<String>,
    #[serde(rename = "propertyID")]
    pub property_id: String,
    pub value: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct ValueOrigin {
    pub field_path: String,
    pub origin: Origin,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub method: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub confidence: Option<f64>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub confirmed: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct Activity {
    #[serde(rename = "@type")]
    pub type_: String,
    pub name: String,
    pub software_version: String,
    pub run_id: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub started_at_time: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub ended_at_time: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub parameters: Option<Vec<PropertyValue>>,
}

/// A distribution entry, told apart by `@type`.
// Unboxed: entries are built and read far more often than moved.
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum DistributionItem {
    File(FileObject),
    Set(FileSet),
}

impl<'de> Deserialize<'de> for DistributionItem {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let v = Value::deserialize(d)?;
        match v.get("@type").and_then(Value::as_str) {
            Some("cr:FileObject") => serde_json::from_value(v).map(DistributionItem::File).map_err(D::Error::custom),
            Some("cr:FileSet") => serde_json::from_value(v).map(DistributionItem::Set).map_err(D::Error::custom),
            _ => Err(D::Error::custom("distribution item @type must be cr:FileObject or cr:FileSet")),
        }
    }
}

impl DistributionItem {
    pub fn id(&self) -> &str {
        match self {
            DistributionItem::File(f) => &f.id,
            DistributionItem::Set(s) => &s.id,
        }
    }
    pub fn value_origins(&self) -> &[ValueOrigin] {
        match self {
            DistributionItem::File(f) => f.value_origins.as_deref().unwrap_or(&[]),
            DistributionItem::Set(s) => s.value_origins.as_deref().unwrap_or(&[]),
        }
    }
    pub fn value_origins_mut(&mut self) -> &mut Option<Vec<ValueOrigin>> {
        match self {
            DistributionItem::File(f) => &mut f.value_origins,
            DistributionItem::Set(s) => &mut s.value_origins,
        }
    }
}

/// A `cr:FileObject`: the union of the fields of every RDDC file class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FileObject {
    #[serde(rename = "@id")]
    pub id: String,
    #[serde(rename = "@type")]
    pub type_: String,
    pub additional_type: FileClass,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub content_url: String,
    pub content_size: String,
    pub encoding_format: String,
    pub sha256: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub md5: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub compression: Option<Compression>,
    pub modality: Modality,
    // Class-specific facts.
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub bundle_type: Option<BundleType>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub resource_type: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_table: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub template_ids: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub table_name: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub about: Option<Vec<NodeRef>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub assay: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub platform: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub reference_genome: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub paired_with: Option<NodeRef>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub index_of: Option<NodeRef>,
    // DataFile fields.
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub subject_ids: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub record_count: Option<u64>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub identifier: Option<Vec<PropertyValue>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub sensitivity: Option<FileSensitivity>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub processing_hints: Option<Vec<PropertyValue>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub was_derived_from: Option<Vec<NodeRef>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub was_generated_by: Option<Activity>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub value_origins: Option<Vec<ValueOrigin>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub additional_property: Option<Vec<PropertyValue>>,
}

impl FileObject {
    /// A file entry with the required fields set and every other field empty.
    pub fn new(
        id: String,
        class: FileClass,
        content_url: String,
        size: u64,
        encoding_format: String,
        sha256: String,
        modality: Modality,
    ) -> Self {
        FileObject {
            id,
            type_: "cr:FileObject".into(),
            additional_type: class,
            name: content_url.clone(),
            description: None,
            content_url,
            content_size: format!("{size} B"),
            encoding_format,
            sha256,
            md5: None,
            compression: None,
            modality,
            bundle_type: None,
            resource_type: None,
            cdm_table: None,
            template_ids: None,
            table_name: None,
            about: None,
            assay: None,
            platform: None,
            reference_genome: None,
            paired_with: None,
            index_of: None,
            subject_ids: None,
            record_count: None,
            identifier: None,
            supersedes: None,
            sensitivity: None,
            processing_hints: None,
            was_derived_from: None,
            was_generated_by: None,
            value_origins: None,
            additional_property: None,
        }
    }

    /// The stored size in bytes, parsed from `"<n> B"`.
    pub fn size_bytes(&self) -> Option<u64> {
        self.content_size.strip_suffix(" B")?.parse().ok()
    }

    /// The effective value of a sensitivity flag: the file override, else the header.
    pub fn effective_flag(&self, header: &SensitivityDeclaration, f: Flag) -> Option<bool> {
        self.sensitivity.as_ref().and_then(|s| s.flag(f)).or(header.flag(f))
    }
}

/// A `cr:FileSet`: the union of the fields of every RDDC file-set class.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FileSet {
    #[serde(rename = "@id")]
    pub id: String,
    #[serde(rename = "@type")]
    pub type_: String,
    pub additional_type: SetClass,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub encoding_format: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub includes: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub excludes: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub has_part: Option<Vec<NodeRef>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub conforms_to: Option<Vec<String>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub export_time: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub vocabulary_version: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_source: Option<CdmSource>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub subject_count: Option<u64>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub was_derived_from: Option<Vec<NodeRef>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub value_origins: Option<Vec<ValueOrigin>>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub additional_property: Option<Vec<PropertyValue>>,
}

impl FileSet {
    pub fn new(id: String, class: SetClass, name: String) -> Self {
        FileSet {
            id,
            type_: "cr:FileSet".into(),
            additional_type: class,
            name,
            description: None,
            encoding_format: None,
            includes: None,
            excludes: None,
            has_part: None,
            conforms_to: None,
            export_time: None,
            vocabulary_version: None,
            cdm_source: None,
            subject_count: None,
            was_derived_from: None,
            value_origins: None,
            additional_property: None,
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct CdmSource {
    pub cdm_source_name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_source_abbreviation: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_holder: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_etl_reference: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub source_release_date: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub cdm_release_date: Option<String>,
    pub cdm_version: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RecordSet {
    #[serde(rename = "@id")]
    pub id: String,
    #[serde(rename = "@type")]
    pub type_: String,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub key: Option<Vec<NodeRef>>,
    pub field: Vec<RecordSetField>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct RecordSetField {
    #[serde(rename = "@id")]
    pub id: String,
    #[serde(rename = "@type")]
    pub type_: String,
    pub name: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    pub data_type: Vec<String>,
    pub source: FieldSource,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub references: Option<FieldReference>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct FieldSource {
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub file_object: Option<NodeRef>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub file_set: Option<NodeRef>,
    pub extract: Extract,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Extract {
    pub column: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FieldReference {
    pub field: NodeRef,
}

/// The ACT-issued source descriptor (`rddc_source.json`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, rename_all = "camelCase")]
pub struct SourceDescriptor {
    pub conforms_to: Vec<String>,
    pub contributor_id: String,
    pub source_id: String,
    pub bucket: String,
    pub prefix_pattern: String,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    pub modalities: Vec<Modality>,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub delivery_role: Option<String>,
    pub register_version: String,
    pub issued_at: String,
    pub issued_by: Agent,
    #[serde(default, deserialize_with = "nullable", skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
}

impl SourceDescriptor {
    /// The batch prefix for a batch ID, from `prefixPattern`.
    pub fn prefix_for(&self, batch_id: &str) -> String {
        self.prefix_pattern.replace("{sourceId}", &self.source_id).replace("{batchId}", batch_id)
    }
    /// `s3://<bucket>/<prefix>`.
    pub fn url_for(&self, batch_id: &str) -> String {
        format!("s3://{}/{}", self.bucket, self.prefix_for(batch_id))
    }
}
