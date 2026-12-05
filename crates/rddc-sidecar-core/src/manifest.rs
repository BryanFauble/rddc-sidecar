//! Contributor manifests for `from-table` (requirements FR-11): a CSV with a
//! `key` column and optional `class`, `sha256`, `md5`, `subject_id`. The
//! `class` is an RDDC file class (`ConsentFile` or `rddc:ConsentFile`); the
//! class sets the modality.

use std::collections::BTreeMap;
use std::path::Path;

use crate::error::{Error, Result};
use crate::model::FileClass;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ManifestRow {
    pub class: Option<FileClass>,
    pub sha256: Option<String>,
    pub md5: Option<String>,
    pub subject_id: Option<String>,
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
    let (class, sha, md5, subject) = (col("class"), col("sha256"), col("md5"), col("subject_id"));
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
        let row = ManifestRow { class, sha256: get(sha), md5: get(md5), subject_id: get(subject) };
        if m.rows.insert(k.clone(), row).is_some() {
            return Err(Error::input(path, format!("line {line}: duplicate key {k:?}")));
        }
    }
    Ok(m)
}
