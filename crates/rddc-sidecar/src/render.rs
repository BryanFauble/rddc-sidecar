//! Human-readable output.

use std::collections::BTreeMap;
use std::fmt::Write;

use rddc_sidecar_core::inspect::Summary;
use rddc_sidecar_core::report::{Finding, Report, Severity};

fn paint(s: &str, code: &str, color: bool) -> String {
    if color {
        format!("\x1b[{code}m{s}\x1b[0m")
    } else {
        s.to_string()
    }
}

fn severity(s: Severity, color: bool) -> String {
    let (label, code) = match s {
        Severity::Error => ("error  ", "31"),
        Severity::Warning => ("warning", "33"),
        Severity::Info => ("info   ", "2"),
    };
    paint(label, code, color)
}

/// A file key that may itself be an identifier: keep the directory and the
/// extension, shorten the name.
fn shorten(key: &str) -> String {
    let (dir, name) = key.rsplit_once('/').map_or(("", key), |(d, n)| (d, n));
    let ext = name.split_once('.').map(|(_, e)| format!(".{e}")).unwrap_or_default();
    let head: String = name.chars().take(2).collect();
    let short = format!("{head}…{ext}");
    if dir.is_empty() {
        short
    } else {
        format!("{dir}/{short}")
    }
}

/// Findings grouped by file; document-level findings first.
pub fn report(r: &Report, color: bool, quiet: bool) -> String {
    let mut groups: BTreeMap<Option<&str>, Vec<&Finding>> = BTreeMap::new();
    for f in r.findings.iter().filter(|f| !quiet || f.severity == Severity::Error) {
        groups.entry(f.content_url.as_deref()).or_default().push(f);
    }
    let mut out = String::new();
    for (file, findings) in &groups {
        let heading = match file {
            None => "sidecar".to_string(),
            Some(k) if findings.iter().any(|f| f.rule == "sensitivity.identifier_in_key") => shorten(k),
            Some(k) => k.to_string(),
        };
        let _ = writeln!(out, "{}", paint(&heading, "1", color));
        for f in findings {
            let _ = writeln!(
                out,
                "  {} {}  {}  {}",
                severity(f.severity, color),
                f.rule,
                paint(&f.path, "2", color),
                f.message
            );
        }
    }
    let c = &r.counts;
    let status = if r.ok { paint("ok", "32", color) } else { paint("failed", "31", color) };
    let _ = writeln!(out, "{}: {status} ({} errors, {} warnings, {} info)", r.sidecar, c.error, c.warning, c.info);
    out
}

pub fn summary(s: &Summary) -> String {
    let mut o = String::new();
    let _ = writeln!(o, "{}  {}", s.name, s.id);
    let _ = writeln!(o, "url          {}", s.url);
    let _ = writeln!(o, "interaction  {} ({})", s.interaction, s.sidecar_type);
    let _ = writeln!(o, "files        {} ({} bytes)", s.files, s.bytes);
    for (k, v) in &s.by_class {
        let _ = writeln!(o, "  {k:<22} {v}");
    }
    let _ = writeln!(o, "modalities");
    for (k, v) in &s.by_modality {
        let _ = writeln!(o, "  {k:<22} {v}");
    }
    let _ = writeln!(o, "file sets    {}", s.sets.len());
    for set in &s.sets {
        let members = set.members.map_or("globs only".to_string(), |n| format!("{n} members"));
        let _ = writeln!(o, "  {:<22} {} ({members}; {})", set.id, set.class, set.includes.join(", "));
    }
    let _ = writeln!(o, "record sets  {}", s.record_sets);
    let _ = writeln!(o, "subjects     {}", s.subjects);
    for (k, v) in &s.subjects_by_id_system {
        let _ = writeln!(o, "  {k:<22} {v}");
    }
    let flag = |v: Option<bool>| v.map_or("unknown (read as true)".to_string(), |b| b.to_string());
    let sens = &s.sensitivity;
    let _ = writeln!(o, "sensitivity");
    let _ = writeln!(o, "  directIdentifiersRemoved {}", sens.direct_identifiers_removed);
    let _ = writeln!(o, "  synthetic                {}", sens.synthetic.unwrap_or(false));
    let _ = writeln!(o, "  containsDates            {}", flag(sens.contains_dates));
    let _ = writeln!(o, "  containsZipCodes         {}", flag(sens.contains_zip_codes));
    let _ = writeln!(o, "  containsFreeText         {}", flag(sens.contains_free_text));
    let _ = writeln!(o, "  containsBiometricIds     {}", flag(sens.contains_biometric_identifiers));
    let _ = writeln!(o, "  per-file overrides       {}", s.file_overrides);
    let _ = writeln!(o, "unconfirmed inferred values {}", s.unconfirmed_inferred);
    o
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortens_keys() {
        assert_eq!(shorten("fhir/Aliza77_Larkin917_x.json"), "fhir/Al….json");
        assert_eq!(shorten("x"), "x…");
    }
}
