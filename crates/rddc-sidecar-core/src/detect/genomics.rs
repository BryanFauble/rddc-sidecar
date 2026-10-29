//! Sequencing reads, alignments and variant calls: header facts only.

use std::io::{self, BufRead, Read};

use super::{media, Detection};
use crate::model::{FileClass, Modality, Origin};

/// Upper bound on header bytes read from a BAM or VCF.
const HEADER_LIMIT: usize = 16 * 1024 * 1024;

/// A reference assembly name from a free-form value such as a FASTA path.
pub(crate) fn normalize_reference(s: &str) -> String {
    let l = s.to_lowercase();
    if ["grch38", "hg38", "hs38"].iter().any(|k| l.contains(k)) {
        "GRCh38".into()
    } else if ["grch37", "hg19", "hs37", "b37"].iter().any(|k| l.contains(k)) {
        "GRCh37".into()
    } else if l.contains("chm13") || l.contains("t2t") {
        "T2T-CHM13".into()
    } else {
        let base = s.rsplit(['/', '\\']).next().unwrap_or(s);
        base.split('.').next().unwrap_or(base).to_string()
    }
}

/// An assembly from the length of chromosome 1.
fn reference_from_chr1(name: &str, len: u64) -> Option<&'static str> {
    if !matches!(name, "1" | "chr1") {
        return None;
    }
    match len {
        248_956_422 => Some("GRCh38"),
        249_250_621 => Some("GRCh37"),
        248_387_328 => Some("T2T-CHM13"),
        _ => None,
    }
}

fn set_reference(det: &mut Detection, declared: Option<String>, chr1: Option<&'static str>) {
    if let Some(r) = declared {
        det.reference_genome = Some(normalize_reference(&r));
    } else if let Some(r) = chr1 {
        det.reference_genome = Some(r.to_string());
        det.origin("/referenceGenome", Origin::Inferred, "contig_length.chr1", Some(0.9));
    }
}

/// Decompressed BAM: `BAM\1`, header length, SAM header text.
pub(super) fn bam(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::AlignmentFile, media::BAM, Modality::Genomics);
    let mut magic = [0u8; 8];
    if r.read_exact(&mut magic).is_err() {
        return Ok(det);
    }
    let l_text = u32::from_le_bytes([magic[4], magic[5], magic[6], magic[7]]) as usize;
    let mut text = Vec::new();
    r.take(l_text.min(HEADER_LIMIT) as u64).read_to_end(&mut text)?;
    let (mut declared, mut chr1) = (None, None);
    for line in String::from_utf8_lossy(&text).lines().filter(|l| l.starts_with("@SQ")) {
        let tag = |t: &str| line.split('\t').find_map(|f| f.strip_prefix(t)).map(str::to_string);
        if declared.is_none() {
            declared = tag("AS:");
        }
        if let (Some(sn), Some(ln)) = (tag("SN:"), tag("LN:").and_then(|l| l.parse().ok())) {
            chr1 = chr1.or(reference_from_chr1(&sn, ln));
        }
    }
    set_reference(&mut det, declared, chr1);
    Ok(det)
}

pub(super) fn cram() -> Detection {
    // The CRAM header sits in a compressed container; the reference is left
    // to the contributor.
    Detection::new(FileClass::AlignmentFile, media::CRAM, Modality::Genomics)
}

/// VCF header lines up to `#CHROM`.
pub(super) fn vcf(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::VariantFile, media::VCF, Modality::Genomics);
    let (mut declared, mut chr1) = (None, None);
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
    set_reference(&mut det, declared, chr1);
    Ok(det)
}

/// FASTQ: four lines per read.
pub(super) fn fastq(r: &mut dyn BufRead) -> io::Result<Detection> {
    let mut det = Detection::new(FileClass::SequenceReadsFile, media::FASTQ, Modality::Genomics);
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
        assert_eq!(d.class, FileClass::VariantFile);
        assert_eq!(d.reference_genome.as_deref(), Some("GRCh38"));
    }

    #[test]
    fn vcf_contig_length() {
        let d = run("v.vcf", b"##fileformat=VCFv4.2\n##contig=<ID=chr1,length=249250621>\n#CHROM\tPOS\n");
        assert_eq!(d.reference_genome.as_deref(), Some("GRCh37"));
        assert_eq!(d.origins[0].origin, Origin::Inferred);
    }

    #[test]
    fn fastq_and_mates() {
        let d = run("s_R1.fastq", b"@r1\nACGT\n+\nIIII\n@r2\nACGT\n+\nIIII\n");
        assert_eq!(d.class, FileClass::SequenceReadsFile);
        assert_eq!(d.record_count, Some(2));
        assert_eq!(mate_name("s_R1.fastq.gz").as_deref(), Some("s_R2.fastq.gz"));
        assert_eq!(index_targets("a/x.bam.bai")[0], "a/x.bam");
    }
}
