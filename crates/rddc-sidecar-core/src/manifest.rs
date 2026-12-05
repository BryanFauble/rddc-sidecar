//! Contributor file tables for `from-table` and `generate --files`
//! (requirements FR-11): a CSV with a `key` column and optional `class`,
//! `sha256`, `md5`, `subject_id`, `id_system`. The `class` is an RDDC file
//! class (`ConsentFile` or `rddc:ConsentFile`); the class sets the modality.
//!
//! A file with several subjects repeats its key, one row per subject. The
//! other columns of a repeated row are empty or equal to the first row's.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::{FileClass, IdSystem};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ManifestRow {
    pub class: Option<FileClass>,
    pub sha256: Option<String>,
    pub md5: Option<String>,
    /// Subject IDs in row order.
    pub subject_ids: Vec<String>,
    /// `idSystem` of the subject IDs; `contributor` when absent.
    pub id_system: Option<IdSystem>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Manifest {
    pub rows: BTreeMap<String, ManifestRow>,
}

pub fn read_manifest(path: &Path) -> Result<Manifest> {
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(path)
        .map_err(|e| Error::input(path, e.to_string()))?;
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| Error::input(path, e.to_string()))?
        .iter()
        .map(|h| h.trim_start_matches('\u{feff}').to_lowercase())
        .collect();
    let col = |n: &str| headers.iter().position(|h| h == n);
    let key = col("key").ok_or_else(|| Error::input(path, "manifest needs a `key` column"))?;
    if col("modality").is_some() {
        return Err(Error::input(
            path,
            "the `modality` column is replaced by `class` (for example ConsentFile): the class sets the modality",
        ));
    }
    let (class, sha, md5, subject, id_system) =
        (col("class"), col("sha256"), col("md5"), col("subject_id"), col("id_system"));
    let mut m = Manifest::default();
    for (n, rec) in rdr.records().enumerate() {
        let rec = rec.map_err(|e| Error::input(path, e.to_string()))?;
        let line = n + 2;
        let get = |i: Option<usize>| i.and_then(|i| rec.get(i)).filter(|v| !v.is_empty()).map(str::to_string);
        let k = get(Some(key)).ok_or_else(|| Error::input(path, format!("line {line}: empty key")))?;
        let k = k.trim_start_matches("./").to_string();
        let class = match get(class) {
            Some(v) => {
                let curie = if v.starts_with("rddc:") { v.clone() } else { format!("rddc:{v}") };
                Some(
                    FileClass::parse(&curie)
                        .ok_or_else(|| Error::input(path, format!("line {line}: unknown file class {v:?}")))?,
                )
            }
            None => None,
        };
        let id_system = match get(id_system) {
            Some(v) => Some(IdSystem::parse(&v).ok_or_else(|| {
                let known: Vec<&str> = IdSystem::ALL.iter().map(|s| s.as_str()).collect();
                Error::input(path, format!("line {line}: unknown id_system {v:?}; one of {}", known.join(", ")))
            })?),
            None => None,
        };
        let subject_id = get(subject);
        if id_system.is_some() && subject_id.is_none() {
            return Err(Error::input(path, format!("line {line}: id_system without a subject_id")));
        }
        let row = ManifestRow {
            class,
            sha256: get(sha),
            md5: get(md5),
            subject_ids: subject_id.clone().into_iter().collect(),
            id_system,
        };
        let Some(first) = m.rows.get_mut(&k) else {
            m.rows.insert(k, row);
            continue;
        };
        // A repeated key adds a subject to the file.
        let Some(sid) = subject_id else {
            return Err(Error::input(path, format!("line {line}: duplicate key {k:?}")));
        };
        if first.subject_ids.is_empty() {
            return Err(Error::input(
                path,
                format!("line {line}: key {k:?} repeats, but its first row has no subject_id"),
            ));
        }
        if first.subject_ids.contains(&sid) {
            return Err(Error::input(path, format!("line {line}: duplicate key {k:?} with subject_id {sid:?}")));
        }
        for (name, differs) in [
            ("class", row.class.is_some() && row.class != first.class),
            ("sha256", row.sha256.is_some() && row.sha256 != first.sha256),
            ("md5", row.md5.is_some() && row.md5 != first.md5),
            ("id_system", row.id_system.is_some() && row.id_system != first.id_system),
        ] {
            if differs {
                return Err(Error::input(
                    path,
                    format!("line {line}: key {k:?} repeats with a different {name}; a file has one {name}"),
                ));
            }
        }
        first.subject_ids.push(sid);
    }
    Ok(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(csv: &str) -> Result<Manifest> {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("files.csv");
        std::fs::write(&p, csv).unwrap();
        read_manifest(&p)
    }

    #[test]
    fn repeated_key_adds_subjects() {
        let m =
            read("key,class,subject_id,id_system\na.json,IntakeFormFile,S1,fhir_patient_id\na.json,,S2,\nb.txt,,S1,\n")
                .unwrap();
        let a = &m.rows["a.json"];
        assert_eq!(a.class, Some(FileClass::IntakeFormFile));
        assert_eq!(a.subject_ids, ["S1", "S2"]);
        assert_eq!(a.id_system, Some(IdSystem::FhirPatientId));
        assert_eq!(m.rows["b.txt"].id_system, None);
    }

    #[test]
    fn repeated_key_must_agree() {
        for (csv, want) in [
            ("key,class,subject_id\na,ConsentFile,S1\na,TabularFile,S2\n", "different class"),
            ("key,subject_id\na,S1\na,S1\n", "duplicate key"),
            ("key,class\na,ConsentFile\na,ConsentFile\n", "duplicate key"),
            ("key,subject_id\na,\na,S1\n", "first row has no subject_id"),
            ("key,subject_id,id_system\na,S1,contributor\na,S2,omop_person_id\n", "different id_system"),
            ("key,subject_id,id_system\na,S1,mrn\n", "unknown id_system"),
            ("key,id_system\na,contributor\n", "without a subject_id"),
        ] {
            let e = read(csv).unwrap_err().to_string();
            assert!(e.contains(want), "{csv:?}: {e}");
        }
    }
}
