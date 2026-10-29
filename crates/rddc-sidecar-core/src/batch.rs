//! Listing a batch and matching globs, shared by generation and validation.

use globset::{Glob, GlobBuilder, GlobSet, GlobSetBuilder};

use crate::artifacts::SIDECAR_NAME;
use crate::error::{Error, Result};
use crate::store::{is_hidden, BatchStore, ObjectMeta};

/// Build a matcher for Croissant-style globs: `*` stays within a path
/// segment, `**` crosses segments.
pub fn glob_set(patterns: &[String]) -> Result<GlobSet> {
    let mut b = GlobSetBuilder::new();
    for p in patterns {
        b.add(glob(p)?);
    }
    b.build().map_err(|e| Error::Usage(format!("invalid glob: {e}")))
}

pub fn glob(pattern: &str) -> Result<Glob> {
    GlobBuilder::new(pattern)
        .literal_separator(true)
        .build()
        .map_err(|e| Error::Usage(format!("invalid glob {pattern:?}: {e}")))
}

/// Keys that are never part of a batch's description: hidden files, the
/// sidecar at the root, its `confirm` backup, and `skip`.
pub(crate) fn excluded_by_default(key: &str, skip: &[String]) -> bool {
    is_hidden(key) || key == SIDECAR_NAME || key == format!("{SIDECAR_NAME}.bak") || skip.iter().any(|s| s == key)
}

/// The objects of a batch, sorted by key, without default exclusions and
/// `--exclude` globs.
pub(crate) fn list(store: &dyn BatchStore, exclude: &[String], skip: &[String]) -> Result<Vec<ObjectMeta>> {
    let ex = glob_set(exclude)?;
    let mut objs: Vec<ObjectMeta> =
        store.list()?.into_iter().filter(|o| !excluded_by_default(&o.key, skip) && !ex.is_match(&o.key)).collect();
    objs.sort();
    Ok(objs)
}

/// Escape glob metacharacters so a key matches itself literally.
pub fn escape(key: &str) -> String {
    let mut s = String::with_capacity(key.len());
    for c in key.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '{' | '}' | '\\') {
            s.push('[');
            s.push(c);
            s.push(']');
        } else {
            s.push(c);
        }
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn croissant_globs() {
        let g = glob_set(&["fhir/*.ndjson".into(), "ccda/**/*.xml".into()]).unwrap();
        assert!(g.is_match("fhir/Patient.ndjson"));
        assert!(!g.is_match("fhir/sub/Patient.ndjson"));
        assert!(g.is_match("ccda/doc.xml"));
        assert!(g.is_match("ccda/0000/doc.xml"));
        let lit = glob_set(&[escape("a/[x]*.csv")]).unwrap();
        assert!(lit.is_match("a/[x]*.csv"));
        assert!(!lit.is_match("a/x1.csv"));
    }
}
