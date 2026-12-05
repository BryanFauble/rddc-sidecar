//! Sequencing reads, alignments and variant calls: header facts only.

use std::io::{self, BufRead, Read};

use super::{media, Detection};
use crate::model::{FileClass, Origin, ReferenceGenome, SequencingPlatform};

/// Upper bound on header bytes read from a BAM or VCF.
const HEADER_LIMIT: usize = 16 * 1024 * 1024;

/// A reference assembly from a free-form value such as a FASTA path; `None`
/// when it is none of the model's assemblies.
pub(crate) fn normalize_reference(s: &str) -> Option<ReferenceGenome> {
    let l = s.to_lowercase();
    if ["grch38", "hg38", "hs38"].iter().any(|k| l.contains(k)) {
        Some(ReferenceGenome::Grch38)
    } else if ["grch37", "hg19", "hs37", "b37"].iter().any(|k| l.contains(k)) {
        Some(ReferenceGenome::Grch37)
    } else if l.contains("chm13") || l.contains("t2t") {
        Some(ReferenceGenome::T2tChm13)
    } else {
        None
    }
}

/// An assembly from the length of chromosome 1.
fn reference_from_chr1(name: &str, len: u64) -> Option<ReferenceGenome> {
    if !matches!(name, "1" | "chr1") {
        return None;
    }
    match len {
        248_956_422 => Some(ReferenceGenome::Grch38),
        249_250_621 => Some(ReferenceGenome::Grch37),
        248_387_328 => Some(ReferenceGenome::T2tChm13),
        _ => None,
    }
}

fn set_reference(det: &mut Detection, declared: Option<String>, chr1: Option<ReferenceGenome>) {
    if let Some(r) = declared {
        match normalize_reference(&r) {
            Some(g) => det.reference_genome = Some(g),
            None => det.notes.push("the header's reference assembly is not GRCh37, GRCh38 or T2T-CHM13v2.0".into()),
        }
    } else if let Some(r) = chr1 {
        det.reference_genome = Some(r);
        det.origin("/referenceGenome", Origin::Inferred, "contig_length.chr1", Some(0.9));
    }
}

/// A sequencing platform from a SAM `@RG PL` value.
fn platform_from_pl(pl: &str) -> SequencingPlatform {
    match pl.to_uppercase().as_str() {
        "ILLUMINA" => SequencingPlatform::Illumina,
        "ELEMENT" => SequencingPlatform::Element,
        "DNBSEQ" | "BGI" | "MGI" => SequencingPlatform::Dnbseq,
        "IONTORRENT" => SequencingPlatform::IonTorrent,
        "ULTIMA" => SequencingPlatform::Ultima,
        "PACBIO" => SequencingPlatform::PacbioSmrt,
        "ONT" => SequencingPlatform::OxfordNanopore,
        _ => SequencingPlatform::Other,
    }
}

/// Decompressed BAM: `BAM\1`, header length, SAM header text. A header
/// without `@SQ` lines is unaligned.
pub(super) fn bam(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::BamFile, media::OCTET);
    let mut magic = [0u8; 8];
    if r.read_exact(&mut magic).is_err() {
        return Ok(det);
    }
    let l_text = u32::from_le_bytes([magic[4], magic[5], magic[6], magic[7]]) as usize;
    let mut text = Vec::new();
    r.take(l_text.min(HEADER_LIMIT) as u64).read_to_end(&mut text)?;
    let text = String::from_utf8_lossy(&text);
    let (mut declared, mut chr1, mut aligned) = (None, None, false);
    let (mut pls, mut pms) = (Vec::new(), Vec::new());
    for line in text.lines() {
        let tag = |t: &str| line.split('\t').find_map(|f| f.strip_prefix(t)).map(str::to_string);
        if line.starts_with("@SQ") {
            aligned = true;
            if declared.is_none() {
                declared = tag("AS:");
            }
            if let (Some(sn), Some(ln)) = (tag("SN:"), tag("LN:").and_then(|l| l.parse().ok())) {
                chr1 = chr1.or(reference_from_chr1(&sn, ln));
            }
        } else if line.starts_with("@RG") {
            pls.extend(tag("PL:"));
            pms.extend(tag("PM:"));
        }
    }
    if aligned {
        set_reference(&mut det, declared, chr1);
    } else {
        det.class = FileClass::UnalignedBamFile;
    }
    // One platform across read groups is a header fact; several are left to the contributor.
    pls.sort();
    pls.dedup();
    if let [pl] = pls.as_slice() {
        det.sequencing_platform = Some(platform_from_pl(pl));
        det.origin("/sequencingPlatform", Origin::Detected, "sam.rg_pl", None);
    }
    pms.sort();
    pms.dedup();
    if let [pm] = pms.as_slice() {
        det.platform = Some(pm.clone());
        det.origin("/platform", Origin::Detected, "sam.rg_pm", None);
    }
    Ok(det)
}

pub(super) fn cram() -> Detection {
    // The CRAM header sits in a compressed container; the reference and
    // platform are left to the contributor.
    Detection::new(FileClass::CramFile, media::OCTET)
}

/// Header lines that mark somatic calls: tumor/normal pairs and somatic callers.
fn somatic_marker(line: &str) -> bool {
    let l = line.to_lowercase();
    l.starts_with("##tumor_sample=")
        || l.starts_with("##normal_sample=")
        || l.starts_with("##sample=<id=tumor")
        || l.starts_with("##info=<id=somatic,")
        || (l.starts_with("##source=") || l.starts_with("##gatkcommandline=<id=")) && {
            ["mutect", "strelka", "varscan", "somaticsniper", "muse"].iter().any(|c| l.contains(c))
        }
}

/// VCF header lines up to `#CHROM`. Somatic markers make it a
/// `SomaticVariantFile`, else a `GermlineVariantFile`; either way the class is
/// inferred and needs confirmation unless `--variant-origin` declares it.
pub(super) fn vcf(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::GermlineVariantFile, media::TEXT);
    let (mut declared, mut chr1, mut somatic) = (None, None, false);
    let mut line = String::new();
    let mut read = 0;
    while read < HEADER_LIMIT {
        line.clear();
        let n = r.read_line(&mut line)?;
        if n == 0 || !line.starts_with("##") {
            break;
        }
        read += n;
        let l = line.trim_end();
        somatic |= somatic_marker(l);
        if let Some(v) = l.strip_prefix("##reference=").or_else(|| l.strip_prefix("##assembly=")) {
            declared.get_or_insert_with(|| v.to_string());
        } else if let Some(c) = l.strip_prefix("##contig=<").and_then(|c| c.strip_suffix('>')) {
            let kv = |k: &str| c.split(',').find_map(|p| p.strip_prefix(k)).map(str::to_string);
            if let (Some(id), Some(len)) = (kv("ID="), kv("length=").and_then(|l| l.parse().ok())) {
                chr1 = chr1.or(reference_from_chr1(&id, len));
            }
            if declared.is_none() {
                declared = kv("assembly=");
            }
        }
    }
    if somatic {
        det.class = FileClass::SomaticVariantFile;
        det.origin("/additionalType", Origin::Inferred, "vcf.somatic_header", Some(0.8));
    } else {
        det.origin("/additionalType", Origin::Inferred, "vcf.no_somatic_header", Some(0.6));
    }
    set_reference(&mut det, declared, chr1);
    Ok(det)
}

/// FASTQ: four lines per read.
pub(super) fn fastq(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::FastqFile, media::TEXT);
    let mut lines = 0u64;
    let mut buf = Vec::new();
    while r.read_until(b'\n', &mut buf)? > 0 {
        lines += 1;
        buf.clear();
    }
    det.record_count = Some(lines / 4);
    Ok(det)
}

/// Mate of a paired-end read file by name: `_R1`↔`_R2`, `_1.`↔`_2.`.
pub(crate) fn mate_name(name: &str) -> Option<String> {
    for (a, b) in [("_R1", "_R2"), ("_R2", "_R1"), ("_1.", "_2."), ("_2.", "_1."), (".R1.", ".R2."), (".R2.", ".R1.")] {
        if let Some(i) = name.rfind(a) {
            return Some(format!("{}{}{}", &name[..i], b, &name[i + a.len()..]));
        }
    }
    None
}

/// Candidate keys of the file an index indexes: `x.bam.bai` → `x.bam`,
/// `x.bai` → `x.bam`, `x.cram.crai` → `x.cram`, `x.vcf.gz.tbi` → `x.vcf.gz`.
pub(crate) fn index_targets(key: &str) -> Vec<String> {
    let mut out = Vec::new();
    for ext in [".bai", ".crai", ".tbi", ".csi"] {
        if let Some(base) = key.strip_suffix(ext) {
            out.push(base.to_string());
            match ext {
                ".bai" => out.push(format!("{base}.bam")),
                ".crai" => out.push(format!("{base}.cram")),
                ".csi" => {
                    out.push(format!("{base}.bam"));
                    out.push(format!("{base}.vcf.gz"));
                }
                _ => out.push(format!("{base}.vcf.gz")),
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::super::tests::run;
    use super::*;

    #[test]
    fn vcf_reference() {
        let d = run("v.vcf", b"##fileformat=VCFv4.2\n##reference=file:///ref/GRCh38_full.fa\n#CHROM\tPOS\n");
        assert_eq!(d.class, FileClass::GermlineVariantFile);
        assert_eq!(d.reference_genome, Some(ReferenceGenome::Grch38));
    }

    #[test]
    fn vcf_contig_length() {
        let d = run("v.vcf", b"##fileformat=VCFv4.2\n##contig=<ID=chr1,length=249250621>\n#CHROM\tPOS\n");
        assert_eq!(d.reference_genome, Some(ReferenceGenome::Grch37));
        let o = d.origins.iter().find(|o| o.field_path == "/referenceGenome").unwrap();
        assert_eq!(o.origin, Origin::Inferred);
    }

    #[test]
    fn fastq_and_mates() {
        let d = run("s_R1.fastq", b"@r1\nACGT\n+\nIIII\n@r2\nACGT\n+\nIIII\n");
        assert_eq!(d.class, FileClass::FastqFile);
        assert_eq!(d.encoding_format, "text/plain");
        assert_eq!(d.record_count, Some(2));
        assert_eq!(mate_name("s_R1.fastq.gz").as_deref(), Some("s_R2.fastq.gz"));
        assert_eq!(index_targets("a/x.bam.bai")[0], "a/x.bam");
    }

    #[test]
    fn vcf_somatic_header() {
        let d = run("t.vcf", b"##fileformat=VCFv4.2\n##tumor_sample=T1\n##normal_sample=N1\n#CHROM\tPOS\n");
        assert_eq!(d.class, FileClass::SomaticVariantFile);
        let o = d.origins.iter().find(|o| o.field_path == "/additionalType").unwrap();
        assert_eq!(o.origin, Origin::Inferred);
    }

    #[test]
    fn unknown_reference_is_left_unset() {
        let d = run("v.vcf", b"##fileformat=VCFv4.2\n##reference=file:///ref/mm10.fa\n#CHROM\tPOS\n");
        assert_eq!(d.reference_genome, None);
        assert!(!d.notes.is_empty());
    }

    fn bam_bytes(header: &str) -> Vec<u8> {
        use std::io::Write;
        let mut raw = b"BAM\x01".to_vec();
        raw.extend((header.len() as u32).to_le_bytes());
        raw.extend(header.as_bytes());
        raw.extend(0u32.to_le_bytes());
        let mut enc = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
        enc.write_all(&raw).unwrap();
        enc.finish().unwrap()
    }

    #[test]
    fn bam_aligned_unaligned_and_platform() {
        let d = run(
            "a.bam",
            &bam_bytes("@HD\tVN:1.6\n@SQ\tSN:chr1\tLN:248956422\n@RG\tID:r1\tPL:ILLUMINA\tPM:NovaSeq X\n"),
        );
        assert_eq!(d.class, FileClass::BamFile);
        assert_eq!(d.encoding_format, "application/octet-stream");
        assert_eq!(d.reference_genome, Some(ReferenceGenome::Grch38));
        assert_eq!(d.sequencing_platform, Some(SequencingPlatform::Illumina));
        assert_eq!(d.platform.as_deref(), Some("NovaSeq X"));
        let d = run("u.bam", &bam_bytes("@HD\tVN:1.6\n@RG\tID:r1\tPL:ONT\n"));
        assert_eq!(d.class, FileClass::UnalignedBamFile);
        assert_eq!(d.sequencing_platform, Some(SequencingPlatform::OxfordNanopore));
        assert_eq!(d.reference_genome, None);
    }
}
