//! Validation findings and the machine-readable report (spec section 7.4).
//!
//! Findings never carry data values: only rule IDs, JSON pointers, file keys
//! and column names.

use serde::Serialize;

use crate::artifacts;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    Error,
    Warning,
    Info,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Error => "error",
            Severity::Warning => "warning",
            Severity::Info => "info",
        }
    }
}

/// The validation stage a rule belongs to, from its ID prefix (spec 7.1).
pub fn stage_of(rule: &str) -> u8 {
    match rule.split('.').next().unwrap_or("") {
        "syntax" => 1,
        "schema" => 2,
        "identity" => 3,
        "reconciliation" => 4,
        "integrity" => 5,
        "references" => 6,
        "subjects" => 7,
        "sensitivity" => 8,
        "conformance" | "derived" => 9,
        "confirmation" => 10,
        "register" => 11,
        _ => 12,
    }
}

/// A JSON pointer as sortable segments: array indexes compare numerically.
fn path_key(p: &str) -> Vec<(u64, &str)> {
    p.split('/').map(|s| s.parse::<u64>().map_or((u64::MAX, s), |n| (n, ""))).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Finding {
    pub severity: Severity,
    pub rule: String,
    pub path: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub content_url: Option<String>,
    pub message: String,
}

impl Finding {
    pub fn new(severity: Severity, rule: &str, path: impl Into<String>, message: impl Into<String>) -> Self {
        Finding { severity, rule: rule.to_string(), path: path.into(), content_url: None, message: message.into() }
    }
    pub fn file(mut self, content_url: &str) -> Self {
        self.content_url = Some(content_url.to_string());
        self
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Counts {
    pub error: usize,
    pub warning: usize,
    pub info: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct ToolInfo {
    pub name: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub tool: ToolInfo,
    pub schema_version: &'static str,
    pub sidecar: String,
    pub ok: bool,
    pub counts: Counts,
    pub findings: Vec<Finding>,
}

impl Report {
    /// Build a report: findings sorted by severity, stage and path.
    pub fn new(sidecar: String, mut findings: Vec<Finding>) -> Self {
        findings.sort_by(|a, b| {
            (a.severity, stage_of(&a.rule), path_key(&a.path), &a.content_url, &a.rule, &a.message).cmp(&(
                b.severity,
                stage_of(&b.rule),
                path_key(&b.path),
                &b.content_url,
                &b.rule,
                &b.message,
            ))
        });
        findings.dedup();
        let count = |s| findings.iter().filter(|f| f.severity == s).count();
        let counts =
            Counts { error: count(Severity::Error), warning: count(Severity::Warning), info: count(Severity::Info) };
        Report {
            tool: ToolInfo { name: "rddc-sidecar", version: artifacts::TOOL_VERSION },
            schema_version: artifacts::schema_version(),
            sidecar,
            ok: counts.error == 0,
            counts,
            findings,
        }
    }

    pub fn has_rule(&self, rule: &str) -> bool {
        self.findings.iter().any(|f| f.rule == rule)
    }
}
