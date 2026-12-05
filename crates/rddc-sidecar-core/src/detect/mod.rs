//! File detection (spec section 5). Each file is read once: the stored bytes
//! are hashed while the detector reads the decompressed content.

mod ccda;
mod fhir;
mod genomics;
mod parquet;
mod tabular;

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, BufRead, Cursor, Read};

use crate::content::{self, Digests, HEAD_BYTES};
use crate::model::{
    BundleType, Compression, FileClass, Flag, IdSystem, ImagingTechnique, Origin, ReferenceGenome, SequencingPlatform,
};

pub(crate) use ccda::is_clinical_document;
pub use fhir::BulkManifest;
pub(crate) use fhir::{head_resource_type, json_resource_type, ndjson_resource_types};
pub(crate) use genomics::{index_targets, mate_name};
pub(crate) use tabular::{delimiter_for, header_with_values};
pub use tabular::{singular, ColumnSample};

/// Media types the model fixes for formats without an IANA registration.
/// Change only together with the model.
pub mod media {
    /// FASTQ and VCF (`FastqFile`, `GermlineVariantFile`, `SomaticVariantFile`).
    pub const TEXT: &str = "text/plain";
    pub const JSONL: &str = "application/jsonlines";
    pub const PARQUET: &str = "application/vnd.apache.parquet";
    /// BAM, CRAM, BCF and index files.
    pub const OCTET: &str = "application/octet-stream";
}

/// How FHIR subject IDs are taken.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub enum FhirSubject {
    /// `Patient.id`.
    #[default]
    Id,
    /// `Patient.identifier.value` where `system` matches.
    Identifier { system: String },
}

#[derive(Debug, Clone, Default)]
pub struct DetectOptions {
    pub fhir_subject: FhirSubject,
    /// Lowercase, singular stems of every delimited table in the batch. Columns
    /// named after them (or `id`) are sampled for join inference.
    pub table_stems: BTreeSet<String>,
    /// Compute SHA-256 and MD5 while reading.
    pub hash: bool,
}

/// One subject: (idSystem, identifierSystemUri, subjectId).
pub type SubjectKey = (IdSystem, Option<String>, String);

/// Provenance of one detected value, relative to the file node.
#[derive(Debug, Clone, PartialEq)]
pub struct OriginNote {
    pub field_path: String,
    pub origin: Origin,
    pub method: String,
    pub confidence: Option<f64>,
}

/// Everything detection learned about one file.
#[derive(Debug, Clone)]
pub struct Detection {
    pub class: FileClass,
    pub encoding_format: String,
    pub compression: Option<Compression>,
    /// The format compresses itself (BAM, tabix): gzip magic without `compression`.
    pub intrinsic_compression: bool,
    pub digests: Option<Digests>,
    pub resource_type: Option<String>,
    pub bundle_type: Option<BundleType>,
    pub cdm_table: Option<String>,
    pub cdm_version_hint: Option<&'static str>,
    pub cdm_source_row: Option<BTreeMap<String, String>>,
    pub template_ids: Option<Vec<String>>,
    pub ccda_release: Option<String>,
    pub table_name: Option<String>,
    pub reference_genome: Option<ReferenceGenome>,
    /// A `GenomicsAssay` or `ImagingTechnique` value.
    pub measurement_technique: Option<String>,
    pub sequencing_platform: Option<SequencingPlatform>,
    /// The instrument model.
    pub platform: Option<String>,
    pub record_count: Option<u64>,
    pub us_core: bool,
    pub bulk_manifest: Option<BulkManifest>,
    pub columns: Vec<String>,
    /// Columns that match the direct-identifier list and hold values.
    pub identifier_columns: Vec<(String, &'static str)>,
    pub subjects: Vec<SubjectKey>,
    /// Sensitivity flags detected as true.
    pub flags: BTreeSet<Flag>,
    pub join_samples: Vec<ColumnSample>,
    pub origins: Vec<OriginNote>,
    /// Problems worth telling the contributor during generation.
    pub notes: Vec<String>,
}

impl Detection {
    fn new(class: FileClass, encoding_format: &str) -> Self {
        Detection {
            class,
            encoding_format: encoding_format.to_string(),
            compression: None,
            intrinsic_compression: false,
            digests: None,
            resource_type: None,
            bundle_type: None,
            cdm_table: None,
            cdm_version_hint: None,
            cdm_source_row: None,
            template_ids: None,
            ccda_release: None,
            table_name: None,
            reference_genome: None,
            measurement_technique: None,
            sequencing_platform: None,
            platform: None,
            record_count: None,
            us_core: false,
            bulk_manifest: None,
            columns: Vec::new(),
            identifier_columns: Vec::new(),
            subjects: Vec::new(),
            flags: BTreeSet::new(),
            join_samples: Vec::new(),
            origins: Vec::new(),
            notes: Vec::new(),
        }
    }

    fn generic(encoding_format: &str) -> Self {
        Detection::new(FileClass::GenericFile, encoding_format)
    }

    pub(crate) fn origin(&mut self, field: &str, origin: Origin, method: &str, confidence: Option<f64>) {
        self.origins.retain(|o| o.field_path != field);
        self.origins.push(OriginNote { field_path: field.into(), origin, method: method.into(), confidence });
    }
}

/// What the head of the content looks like.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Dicom,
    Image(&'static str),
    Video(&'static str),
    Audio(&'static str),
    Pdf,
    Rtf,
    Parquet,
    Archive(&'static str),
    Bam,
    Cram,
    Vcf,
    Fastq,
    Index,
    Xml,
    Json,
    Ndjson,
    Delimited(u8),
    Text,
    Binary,
}

/// File name parts: (`dir`, `name`, `stem` without any extension, lowercase
/// extension chain such as `ndjson.gz`).
pub fn split_key(key: &str) -> (&str, &str, &str, String) {
    let (dir, name) = key.rsplit_once('/').unwrap_or(("", key));
    let stem = name.split('.').next().unwrap_or(name);
    let ext = name.split_once('.').map(|(_, e)| e.to_lowercase()).unwrap_or_default();
    (dir, name, stem, ext)
}

/// The content extension, ignoring a trailing compression suffix.
pub(crate) fn content_ext(key: &str) -> String {
    let (_, _, _, ext) = split_key(key);
    let mut parts: Vec<&str> = ext.split('.').collect();
    while parts.len() > 1 && matches!(*parts.last().unwrap(), "gz" | "bz2" | "xz" | "zst" | "bgz") {
        parts.pop();
    }
    parts.last().copied().unwrap_or("").to_string()
}

fn is_text(head: &[u8]) -> bool {
    if head.contains(&0) {
        return false;
    }
    match std::str::from_utf8(head) {
        Ok(_) => true,
        // A multi-byte sequence cut at the end of the head is fine.
        Err(e) => e.error_len().is_none() && head.len() - e.valid_up_to() < 4,
    }
}

fn sniff(key: &str, head: &[u8]) -> Kind {
    let ext = content_ext(key);
    if matches!(ext.as_str(), "bai" | "crai" | "tbi" | "csi") {
        return Kind::Index;
    }
    if head.len() >= 132 && &head[128..132] == b"DICM" {
        return Kind::Dicom;
    }
    let starts = |m: &[u8]| head.starts_with(m);
    if starts(b"\x89PNG\r\n\x1a\n") {
        return Kind::Image("image/png");
    }
    if starts(b"\xff\xd8\xff") {
        return Kind::Image("image/jpeg");
    }
    if starts(b"II*\x00") || starts(b"MM\x00*") {
        return Kind::Image("image/tiff");
    }
    if head.len() >= 12 && &head[4..8] == b"ftyp" {
        return if &head[8..12] == b"qt  " { Kind::Video("video/quicktime") } else { Kind::Video("video/mp4") };
    }
    if starts(&[0x1a, 0x45, 0xdf, 0xa3]) {
        return Kind::Video("video/webm");
    }
    if head.len() >= 12 && starts(b"RIFF") && &head[8..12] == b"WAVE" {
        return Kind::Audio("audio/wav");
    }
    if starts(b"ID3") || (head.len() > 1 && head[0] == 0xff && head[1] & 0xe0 == 0xe0) {
        return Kind::Audio("audio/mpeg");
    }
    if starts(b"fLaC") {
        return Kind::Audio("audio/flac");
    }
    if starts(b"OggS") {
        return Kind::Audio("audio/ogg");
    }
    if starts(b"%PDF-") {
        return Kind::Pdf;
    }
    if starts(b"{\\rtf") {
        return Kind::Rtf;
    }
    if starts(b"PAR1") {
        return Kind::Parquet;
    }
    if starts(b"PK\x03\x04") {
        return Kind::Archive("application/zip");
    }
    if head.len() >= 262 && &head[257..262] == b"ustar" {
        return Kind::Archive("application/x-tar");
    }
    if starts(b"BAM\x01") {
        return Kind::Bam;
    }
    if starts(b"CRAM") {
        return Kind::Cram;
    }
    if starts(b"##fileformat=VCF") {
        return Kind::Vcf;
    }
    if !is_text(head) {
        return Kind::Binary;
    }
    let text = head.strip_prefix(b"\xef\xbb\xbf").unwrap_or(head);
    let trimmed = text.trim_ascii_start();
    if trimmed.starts_with(b"<") {
        return Kind::Xml;
    }
    if trimmed.starts_with(b"{") || trimmed.starts_with(b"[") {
        let ndjson_ext = matches!(ext.as_str(), "ndjson" | "jsonl");
        let first = trimmed.split(|b| *b == b'\n').next().unwrap_or(b"");
        let one_line_object = serde_json::from_slice::<serde_json::Value>(first).is_ok_and(|v| v.is_object());
        let more = trimmed.windows(2).any(|w| w == b"\n{");
        if ndjson_ext || (ext != "json" && one_line_object && more) {
            return Kind::Ndjson;
        }
        return Kind::Json;
    }
    if text.first() == Some(&b'@') && ext.starts_with("f") && matches!(ext.as_str(), "fastq" | "fq") {
        return Kind::Fastq;
    }
    if text.first() == Some(&b'@') {
        let lines: Vec<&[u8]> = text.split(|b| *b == b'\n').take(4).collect();
        if lines.len() == 4 && lines[2].starts_with(b"+") {
            return Kind::Fastq;
        }
    }
    match ext.as_str() {
        "csv" => return Kind::Delimited(b','),
        "tsv" | "tab" => return Kind::Delimited(b'\t'),
        "txt" | "text" | "md" | "note" => return Kind::Text,
        _ => {}
    }
    if let Some(d) = tabular::sniff_delimiter(text) {
        return Kind::Delimited(d);
    }
    Kind::Text
}

/// Words in a file name that mark a data dictionary.
pub(crate) fn is_dictionary_name(name: &str) -> bool {
    let l = name.to_lowercase();
    l.contains("dictionary") || l.contains("codebook") || l.starts_with("readme")
}

/// A Markdown file under a directory named `docs`: project documentation,
/// not a clinical note.
fn is_docs_markdown(key: &str) -> bool {
    let (dir, _, _, _) = split_key(key);
    matches!(content_ext(key).as_str(), "md" | "markdown") && dir.split('/').any(|d| d.eq_ignore_ascii_case("docs"))
}

/// The imaging technique from the DICOM Modality attribute (0008,0060) in
/// the head, explicit or implicit VR little endian.
fn dicom_technique(head: &[u8]) -> Option<ImagingTechnique> {
    let tag = b"\x08\x00\x60\x00";
    let at = head.windows(4).position(|w| w == tag)? + 4;
    let rest = &head[at..];
    let value = if rest.get(..2) == Some(b"CS") {
        let len = u16::from_le_bytes([*rest.get(2)?, *rest.get(3)?]) as usize;
        rest.get(4..4 + len)?
    } else {
        let len = u32::from_le_bytes(rest.get(..4)?.try_into().ok()?) as usize;
        rest.get(4..4 + len.min(16))?
    };
    let code = std::str::from_utf8(value).ok()?.trim_matches([' ', '\0']);
    Some(match code {
        "CT" => ImagingTechnique::Ct,
        "MR" => ImagingTechnique::Mri,
        "US" => ImagingTechnique::Ultrasound,
        "PT" => ImagingTechnique::Pet,
        "CR" | "DX" | "MG" | "RF" | "XA" | "IO" | "PX" | "RG" => ImagingTechnique::XRay,
        "SM" => ImagingTechnique::Microscopy,
        "XC" | "ES" | "OP" | "GM" => ImagingTechnique::Photography,
        _ => return None,
    })
}

/// Detect one object. `raw` yields the stored bytes.
pub fn detect(key: &str, raw: Box<dyn Read + Send + '_>, opts: &DetectOptions) -> io::Result<Detection> {
    let (mut opened, handle) = content::open(raw, opts.hash)?;
    let compression = opened.compression;
    let head = content::read_head(&mut opened.reader, HEAD_BYTES)?;
    let mut det = {
        let mut full = Cursor::new(&head[..]).chain(&mut opened.reader);
        detect_content(key, &head, &mut full, opts)?
    };
    opened.finish()?;
    det.digests = handle.finish();
    det.compression = if det.intrinsic_compression { None } else { compression };
    Ok(det)
}

fn detect_content(key: &str, head: &[u8], full: &mut dyn BufRead, opts: &DetectOptions) -> io::Result<Detection> {
    let (_, name, stem, _) = split_key(key);
    let kind = sniff(key, head);
    let det = match kind {
        Kind::Dicom => {
            let mut d = Detection::new(FileClass::DicomImageFile, "application/dicom");
            if let Some(t) = dicom_technique(head) {
                d.measurement_technique = Some(t.as_str().into());
                d.origin("/measurementTechnique", Origin::Detected, "dicom.modality", None);
            }
            d
        }
        Kind::Image(t) => Detection::new(FileClass::ImageFile, t),
        Kind::Video(t) => Detection::new(FileClass::VideoFile, t),
        Kind::Audio(t) => Detection::new(FileClass::AudioFile, t),
        Kind::Pdf | Kind::Rtf => {
            let t = if kind == Kind::Pdf { "application/pdf" } else { "application/rtf" };
            let mut d = if is_dictionary_name(name) {
                Detection::new(FileClass::DocumentationFile, t)
            } else {
                Detection::new(FileClass::ClinicalDocumentFile, t)
            };
            if d.class == FileClass::ClinicalDocumentFile {
                d.flags.insert(Flag::ContainsFreeText);
            }
            d
        }
        Kind::Parquet => parquet::detect(stem, full, opts)?,
        Kind::Archive(t) => Detection::generic(t),
        Kind::Bam => {
            let mut d = genomics::bam(full)?;
            d.intrinsic_compression = true;
            d
        }
        Kind::Cram => genomics::cram(),
        Kind::Vcf => genomics::vcf(full)?,
        Kind::Fastq => genomics::fastq(full)?,
        Kind::Index => {
            let mut d = Detection::new(FileClass::IndexFile, media::OCTET);
            d.intrinsic_compression = true;
            d
        }
        Kind::Xml => ccda::detect(full)?,
        Kind::Json => fhir::detect_json(stem, full, opts)?,
        Kind::Ndjson => fhir::detect_ndjson(stem, full, opts)?,
        Kind::Delimited(delim) => tabular::detect(name, stem, delim, full, opts)?,
        Kind::Text => {
            if is_dictionary_name(name) || is_docs_markdown(key) {
                Detection::new(FileClass::DocumentationFile, "text/plain")
            } else {
                let mut d = Detection::new(FileClass::ClinicalDocumentFile, "text/plain");
                d.flags.insert(Flag::ContainsFreeText);
                d
            }
        }
        Kind::Binary => Detection::generic(media::OCTET),
    };
    Ok(det)
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn run(key: &str, data: &[u8]) -> Detection {
        let opts = DetectOptions { hash: true, ..Default::default() };
        detect(key, Box::new(Cursor::new(data.to_vec())), &opts).unwrap()
    }

    #[test]
    fn hashes_stored_bytes() {
        let d = run("a.bin", b"\x00\x01\x02");
        let dg = d.digests.unwrap();
        assert_eq!(dg.size, 3);
        assert_eq!(dg.md5, "b95f67f61ebb03619622d798f45fc2d3");
        assert_eq!(d.class, FileClass::GenericFile);
    }

    #[test]
    fn gzip_ndjson() {
        use std::io::Write;
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(b"{\"resourceType\":\"Patient\",\"id\":\"p1\"}\n{\"resourceType\":\"Patient\",\"id\":\"p2\"}\n")
            .unwrap();
        let gz = enc.finish().unwrap();
        let d = run("fhir/Patient.ndjson.gz", &gz);
        assert_eq!(d.class, FileClass::FhirNdjsonFile);
        assert_eq!(d.compression, Some(Compression::Gzip));
        assert_eq!(d.encoding_format, "application/fhir+ndjson");
        assert_eq!(d.record_count, Some(2));
        assert_eq!(d.digests.unwrap().size, gz.len() as u64);
        assert_eq!(d.subjects.len(), 2);
    }

    #[test]
    fn plain_text_is_a_clinical_document() {
        let d = run("notes/n1.txt", b"Patient seen today.\n");
        assert_eq!(d.class, FileClass::ClinicalDocumentFile);
        assert!(d.flags.contains(&Flag::ContainsFreeText));
    }

    #[test]
    fn markdown_under_docs_is_documentation() {
        for key in ["docs/model-guide.md", "site/Docs/api/usage.markdown", "docs/guide.md.gz"] {
            let d = run(key, b"# Guide\n");
            assert_eq!(d.class, FileClass::DocumentationFile, "{key}");
            assert!(!d.flags.contains(&Flag::ContainsFreeText), "{key}");
        }
        // Markdown elsewhere and other text under docs/ stay clinical documents.
        for key in ["notes/visit.md", "docs/visit.txt", "mydocs/visit.md"] {
            assert_eq!(run(key, b"# Visit\n").class, FileClass::ClinicalDocumentFile, "{key}");
        }
    }

    #[test]
    fn dicom_modality_sets_the_technique() {
        // Preamble, DICM, then (0008,0060) CS "CT" in explicit VR little endian.
        let mut data = vec![0u8; 128];
        data.extend(b"DICM");
        data.extend([0x08, 0x00, 0x60, 0x00, b'C', b'S', 2, 0, b'C', b'T']);
        let d = run("img/1.dcm", &data);
        assert_eq!(d.class, FileClass::DicomImageFile);
        assert_eq!(d.measurement_technique.as_deref(), Some("ct"));
        let png = run("img/p.png", b"\x89PNG\r\n\x1a\n0000");
        assert_eq!(png.class, FileClass::ImageFile);
        assert_eq!(png.measurement_technique, None);
    }

    #[test]
    fn split_key_parts() {
        assert_eq!(split_key("a/b/Obs.ndjson.gz"), ("a/b", "Obs.ndjson.gz", "Obs", "ndjson.gz".to_string()));
        assert_eq!(content_ext("a/Obs.ndjson.gz"), "ndjson");
    }
}
