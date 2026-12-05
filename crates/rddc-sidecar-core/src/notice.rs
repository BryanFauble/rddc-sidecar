//! `notice`: file-free sidecars for withdraw, restrict and consent (spec 4.4).

use std::collections::BTreeSet;
use std::path::Path;

use crate::artifacts;
use crate::error::{Error, Result};
use crate::generate::{now_utc, origin, resolve_identity, tool_agent, IdentityOptions};
use crate::ids;
use crate::model::*;

#[derive(Debug, Clone, Default)]
pub struct NoticeOptions {
    pub identity: IdentityOptions,
    pub batch_id: String,
    pub interaction: Option<Interaction>,
    pub notice_ref: Option<String>,
    pub attest_direct_identifiers_removed: bool,
    pub synthetic: bool,
    pub sidecar_id: Option<String>,
    pub created_at: Option<String>,
}

/// Read a subjects CSV: `subjectId`, `idSystem`, optional
/// `identifierSystemUri`, `consentRef`.
pub fn read_subjects(path: &Path) -> Result<Vec<SubjectEntry>> {
    let mut rdr = csv::ReaderBuilder::new()
        .trim(csv::Trim::All)
        .from_path(path)
        .map_err(|e| Error::input(path, e.to_string()))?;
    let headers: Vec<String> = rdr
        .headers()
        .map_err(|e| Error::input(path, e.to_string()))?
        .iter()
        .map(|h| h.trim_start_matches('\u{feff}').to_string())
        .collect();
    let col = |n: &str| headers.iter().position(|h| h == n);
    let (sid, sys) = match (col("subjectId"), col("idSystem")) {
        (Some(a), Some(b)) => (a, b),
        _ => return Err(Error::input(path, "subjects CSV needs subjectId and idSystem columns")),
    };
    let (uri, consent) = (col("identifierSystemUri"), col("consentRef"));
    let mut out = Vec::new();
    for (n, rec) in rdr.records().enumerate() {
        let rec = rec.map_err(|e| Error::input(path, e.to_string()))?;
        let line = n + 2;
        let get = |i: Option<usize>| i.and_then(|i| rec.get(i)).filter(|v| !v.is_empty()).map(str::to_string);
        let subject_id = get(Some(sid)).ok_or_else(|| Error::input(path, format!("line {line}: empty subjectId")))?;
        let s = get(Some(sys)).unwrap_or_default();
        let id_system =
            IdSystem::parse(&s).ok_or_else(|| Error::input(path, format!("line {line}: unknown idSystem {s:?}")))?;
        out.push(SubjectEntry {
            subject_id,
            id_system,
            identifier_system_uri: get(uri),
            consent_ref: get(consent),
            additional_property: None,
        });
    }
    Ok(out)
}

pub fn notice(subjects: Vec<SubjectEntry>, o: &NoticeOptions) -> Result<Sidecar> {
    let interaction = o.interaction.ok_or_else(|| Error::Usage("notice needs withdraw, restrict or consent".into()))?;
    if interaction == Interaction::Add {
        return Err(Error::Usage("add batches are written with generate".into()));
    }
    if matches!(interaction, Interaction::Withdraw | Interaction::Restrict) && o.notice_ref.is_none() {
        return Err(Error::Usage(format!("{interaction} needs --notice-ref")));
    }
    if interaction == Interaction::Consent && subjects.iter().any(|s| s.consent_ref.is_none()) {
        return Err(Error::Usage("consent needs a consentRef on every subject row".into()));
    }
    if subjects.is_empty() {
        return Err(Error::Usage("the subjects CSV has no rows".into()));
    }
    let identity = resolve_identity(&o.identity, &o.batch_id)?;
    // Keep each row; order as the generator does.
    let mut seen = BTreeSet::new();
    let mut rows = Vec::new();
    for s in subjects {
        if seen.insert((s.id_system, s.identifier_system_uri.clone(), s.subject_id.clone())) {
            rows.push(s);
        }
    }
    rows.sort_by(|a, b| {
        (a.id_system.as_str(), &a.subject_id, &a.identifier_system_uri).cmp(&(
            b.id_system.as_str(),
            &b.subject_id,
            &b.identifier_system_uri,
        ))
    });
    let mut origins = vec![
        origin("/contributorId", Origin::Declared, identity.method, None),
        origin("/contributorContact", Origin::Declared, identity.method, None),
        origin("/sourceId", Origin::Declared, identity.method, None),
        origin("/url", Origin::Declared, identity.method, None),
    ];
    if identity.register_version.is_some() {
        origins.push(origin("/registerVersion", Origin::Declared, identity.method, None));
    }
    Ok(Sidecar {
        context: artifacts::context().clone(),
        id: o.sidecar_id.clone().unwrap_or_else(ids::random_urn),
        type_: "sc:Dataset".into(),
        conforms_to: vec![artifacts::CROISSANT_URI.into(), artifacts::rddc_conforms_to()],
        name: format!("{}/{}", identity.source_id, o.batch_id),
        description: None,
        url: identity.url,
        date_created: o.created_at.clone().unwrap_or_else(now_utc),
        was_attributed_to: tool_agent(),
        contributor_id: identity.contributor_id,
        contributor_contact: identity.contributor_contact,
        source_id: identity.source_id,
        batch_id: o.batch_id.clone(),
        interaction: Some(interaction),
        notice_ref: o.notice_ref.clone(),
        register_version: identity.register_version,
        temporal_coverage: None,
        sensitivity: SensitivityDeclaration {
            direct_identifiers_removed: o.attest_direct_identifiers_removed,
            synthetic: o.synthetic.then_some(true),
            ..Default::default()
        },
        subjects: rows,
        distribution: Vec::new(),
        record_set: None,
        value_origins: Some(origins),
        additional_property: None,
    })
}
