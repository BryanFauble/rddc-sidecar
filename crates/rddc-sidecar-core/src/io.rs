//! Reading and writing sidecars and source descriptors.

use std::path::Path;

use serde_json::Value;

use crate::artifacts;
use crate::error::{Error, Result};
use crate::model::{Sidecar, SourceDescriptor};
use crate::schema;

/// Serialize a sidecar in the canonical form (spec 6.6): the bundled context,
/// two-space indent, LF, one trailing newline. Key order is struct order.
pub fn to_canonical_json(sidecar: &Sidecar) -> String {
    let mut s = sidecar.clone();
    s.context = artifacts::context().clone();
    let mut out = serde_json::to_string_pretty(&s).expect("sidecar serializes");
    out.push('\n');
    out
}

/// Write a sidecar. Refuses to overwrite unless `force`.
pub fn write_sidecar(path: &Path, sidecar: &Sidecar, force: bool) -> Result<()> {
    if path.exists() && !force {
        return Err(Error::Usage(format!("{} exists; use --force to overwrite", path.display())));
    }
    write_atomic(path, to_canonical_json(sidecar).as_bytes())
}

/// Write through a temporary file in the same directory, then rename.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let dir = path.parent().filter(|p| !p.as_os_str().is_empty()).unwrap_or(Path::new("."));
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("sidecar");
    let tmp = dir.join(format!(".{name}.tmp-{}", std::process::id()));
    std::fs::write(&tmp, bytes).map_err(|e| Error::io(&tmp, e))?;
    std::fs::rename(&tmp, path).map_err(|e| Error::io(path, e))
}

/// Read a sidecar that must be well formed (for `--previous`, `confirm`,
/// `inspect`): syntax, schema and typed deserialization must pass.
pub fn read_sidecar(path: &Path) -> Result<Sidecar> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let v: Value = serde_json::from_slice(&bytes).map_err(|e| Error::input(path, format!("not valid JSON: {e}")))?;
    let errors = schema::check(&v);
    if let Some(f) = errors.first() {
        return Err(Error::input(
            path,
            format!(
                "does not conform to the sidecar schema ({} errors; first at {}: {})",
                errors.len(),
                f.path,
                f.message
            ),
        ));
    }
    serde_json::from_value(v).map_err(|e| Error::input(path, format!("cannot be read: {e}")))
}

/// Read and check a source descriptor. A descriptor that fails its schema is
/// a usage error, not a finding (spec section 8).
pub fn read_descriptor(path: &Path) -> Result<SourceDescriptor> {
    let bytes = std::fs::read(path).map_err(|e| Error::io(path, e))?;
    let v: Value = serde_json::from_slice(&bytes)
        .map_err(|e| Error::input(path, format!("source descriptor is not valid JSON: {e}")))?;
    let errors = schema::check_descriptor(&v);
    if !errors.is_empty() {
        return Err(Error::input(path, format!("source descriptor fails its schema: {}", errors.join("; "))));
    }
    let d: SourceDescriptor =
        serde_json::from_value(v).map_err(|e| Error::input(path, format!("source descriptor cannot be read: {e}")))?;
    if !d.conforms_to.iter().any(|c| c.starts_with(artifacts::RDDC_DESCRIPTOR_URI_PREFIX)) {
        return Err(Error::input(
            path,
            format!("source descriptor conformsTo must include {}<version>", artifacts::RDDC_DESCRIPTOR_URI_PREFIX),
        ));
    }
    Ok(d)
}
