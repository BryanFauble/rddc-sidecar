//! Generation (spec sections 5 and 6): from a batch directory to a draft
//! sidecar. Every value the generator fills that is not read by a class's
//! deterministic detector carries a `valueOrigins` entry.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

use rayon::prelude::*;

use crate::artifacts;
use crate::batch;
use crate::detect::{self, split_key, DetectOptions, Detection, FhirSubject, SubjectKey};
use crate::error::{Error, Result};
use crate::ids;
use crate::manifest::Manifest;
use crate::model::*;
use crate::standards;
use crate::store::{BatchStore, LocalDir, ObjectMeta};

/// Sets with more members than this use `includes` globs only (spec Q1).
pub const HAS_PART_LIMIT: usize = 10_000;
/// Files with more subjects than this list them only in the subject table (spec Q1).
pub const FILE_SUBJECT_LIMIT: usize = 1_000;
/// Share of sampled child values that must be in the parent column (spec Q1).
pub const JOIN_OVERLAP: f64 = 0.95;

/// Where the batch identity comes from.
#[derive(Debug, Clone, Default)]
pub struct IdentityOptions {
    pub descriptor: Option<SourceDescriptor>,
    pub contributor_id: Option<String>,
    pub source_id: Option<String>,
    pub bucket: Option<String>,
    /// Batch prefix within the bucket; `{sourceId}` and `{batchId}` are substituted.
    pub prefix: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Identity {
    pub contributor_id: String,
    pub source_id: String,
    pub url: String,
    pub register_version: Option<String>,
    /// How the identity was filled, for `valueOrigins`.
    pub method: &'static str,
}

/// Resolve the identity from a descriptor or explicit options.
pub fn resolve_identity(o: &IdentityOptions, batch_id: &str) -> Result<Identity> {
    if let Some(d) = &o.descriptor {
        let conflict = |opt: &Option<String>, val: &str, name: &str| -> Result<()> {
            match opt {
                Some(v) if v != val => Err(Error::Usage(format!("--{name} {v:?} contradicts the source descriptor"))),
                _ => Ok(()),
            }
        };
        conflict(&o.contributor_id, &d.contributor_id, "contributor-id")?;
        conflict(&o.source_id, &d.source_id, "source-id")?;
        conflict(&o.bucket, &d.bucket, "bucket")?;
        if let Some(p) = &o.prefix {
            conflict(&Some(with_slash(&substitute(p, &d.source_id, batch_id))), &d.prefix_for(batch_id), "prefix")?;
        }
        return Ok(Identity {
            contributor_id: d.contributor_id.clone(),
            source_id: d.source_id.clone(),
            url: d.url_for(batch_id),
            register_version: Some(d.register_version.clone()),
            method: "source_descriptor",
        });
    }
    let missing: Vec<&str> = [
        ("--contributor-id", &o.contributor_id),
        ("--source-id", &o.source_id),
        ("--bucket", &o.bucket),
        ("--prefix", &o.prefix),
    ]
    .iter()
    .filter(|(_, v)| v.is_none())
    .map(|(n, _)| *n)
    .collect();
    if !missing.is_empty() {
        return Err(Error::Usage(format!("without --source, {} required", missing.join(", ") + " are")));
    }
    let source_id = o.source_id.clone().unwrap();
    let prefix = with_slash(&substitute(o.prefix.as_deref().unwrap(), &source_id, batch_id));
    Ok(Identity {
        contributor_id: o.contributor_id.clone().unwrap(),
        url: format!("s3://{}/{}", o.bucket.as_deref().unwrap(), prefix.trim_start_matches('/')),
        source_id,
        register_version: None,
        method: "option",
    })
}

fn substitute(p: &str, source_id: &str, batch_id: &str) -> String {
    p.replace("{sourceId}", source_id).replace("{batchId}", batch_id)
}

fn with_slash(p: &str) -> String {
    if p.is_empty() || p.ends_with('/') {
        p.to_string()
    } else {
        format!("{p}/")
    }
}

/// Options for `generate` (and `from-table`).
#[derive(Debug, Clone, Default)]
pub struct GenerateOptions {
    pub identity: IdentityOptions,
    pub batch_id: String,
    pub previous: Option<Sidecar>,
    pub correction: bool,
    pub retire_missing: bool,
    pub attest_direct_identifiers_removed: bool,
    pub synthetic: bool,
    pub declare: Vec<(Flag, bool)>,
    pub fhir_subject: FhirSubject,
    pub exclude: Vec<String>,
    /// Keys left out besides the defaults, such as the output file.
    pub skip_keys: Vec<String>,
    pub sidecar_id: Option<String>,
    pub created_at: Option<String>,
    pub export_time: Option<String>,
    pub vocabulary_version: Option<String>,
    pub cdm_source_name: Option<String>,
    pub cdm_version: Option<String>,
    /// US Core version for FHIR sets, or `none`.
    pub us_core: Option<String>,
    pub follow_symlinks: bool,
    pub manifest: Option<Manifest>,
}

/// A generated sidecar and notes for the contributor.
#[derive(Debug, Clone)]
pub struct Generated {
    pub sidecar: Sidecar,
    pub notes: Vec<String>,
}

/// Generate a sidecar for a batch directory. `progress` is called with
/// (files done, total).
pub fn generate(
    batch_dir: &Path,
    opts: &GenerateOptions,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Generated> {
    let store = LocalDir::new(batch_dir, opts.follow_symlinks)?;
    generate_from(&store, opts, progress)
}

struct Item {
    key: String,
    meta: ObjectMeta,
    det: Detection,
    id: String,
    /// `@id` of the earlier file this one replaces, in a correction.
    supersedes: Option<String>,
    /// Origins added after detection, relative to the file node.
    extra_origins: Vec<detect::OriginNote>,
    about: Option<Vec<String>>,
    index_of: Option<String>,
    paired_with: Option<String>,
    /// Subject IDs from the file name or a manifest, when content had none.
    subject_ids_override: Option<Vec<String>>,
    declared_subjects: Vec<SubjectKey>,
}

pub(crate) fn generate_from(
    store: &dyn BatchStore,
    opts: &GenerateOptions,
    progress: &(dyn Fn(usize, usize) + Sync),
) -> Result<Generated> {
    if opts.batch_id.is_empty() {
        return Err(Error::Usage("--batch-id is required".into()));
    }
    if opts.correction && opts.previous.is_none() {
        return Err(Error::Usage("--correction needs --previous".into()));
    }
    let identity = resolve_identity(&opts.identity, &opts.batch_id)?;
    let mut notes = Vec::new();
    if opts.identity.descriptor.is_none() {
        notes.push("no source descriptor: register checks are deferred to receipt (FR-29)".to_string());
    }

    let mut objs = batch::list(store, &opts.exclude, &opts.skip_keys)?;
    if let Some(m) = &opts.manifest {
        let present: BTreeSet<&str> = objs.iter().map(|o| o.key.as_str()).collect();
        let missing: Vec<&str> = m.rows.keys().map(String::as_str).filter(|k| !present.contains(k)).collect();
        if !missing.is_empty() {
            return Err(Error::Usage(format!(
                "manifest keys not found in the batch directory: {}",
                missing.join(", ")
            )));
        }
        let unlisted = objs.iter().filter(|o| !m.rows.contains_key(&o.key)).count();
        if unlisted > 0 {
            notes.push(format!("{unlisted} files in the directory are not in the manifest and are not described"));
        }
        objs.retain(|o| m.rows.contains_key(&o.key));
    }

    // Detection, in parallel; results stay in key order.
    let table_stems: BTreeSet<String> = objs
        .iter()
        .filter(|o| {
            let (_, name, _, _) = split_key(&o.key);
            matches!(detect::content_ext(&o.key).as_str(), "csv" | "tsv" | "tab") && !detect::is_dictionary_name(name)
        })
        .map(|o| detect::singular(split_key(&o.key).2))
        .collect();
    let dopts = DetectOptions { fhir_subject: opts.fhir_subject.clone(), table_stems, hash: true };
    let done = AtomicUsize::new(0);
    let total = objs.len();
    let dets: Vec<Detection> = objs
        .par_iter()
        .map(|o| {
            let raw = store.open(&o.key)?;
            let d = detect::detect(&o.key, raw, &dopts).map_err(|e| Error::Io { path: o.key.clone(), source: e })?;
            progress(done.fetch_add(1, Ordering::Relaxed) + 1, total);
            Ok(d)
        })
        .collect::<Result<_>>()?;

    let mut items: Vec<Item> = objs
        .into_iter()
        .zip(dets)
        .map(|(meta, det)| Item {
            key: meta.key.clone(),
            meta,
            det,
            id: String::new(),
            supersedes: None,
            extra_origins: Vec::new(),
            about: None,
            index_of: None,
            paired_with: None,
            subject_ids_override: None,
            declared_subjects: Vec::new(),
        })
        .collect();
    for it in &items {
        for n in &it.det.notes {
            notes.push(format!("{}: {n}", it.key));
        }
    }

    if let Some(m) = &opts.manifest {
        apply_manifest(&mut items, m)?;
    }

    // Identity of every file (spec 6.3), and the correction subset (6.5).
    let carried = assign_ids(&mut items, opts.previous.as_ref(), &identity.source_id, &opts.batch_id);
    let mut retired = Vec::new();
    if opts.correction {
        let prev = opts.previous.as_ref().unwrap();
        let unchanged: BTreeSet<String> = carried.unchanged.iter().cloned().collect();
        items.retain(|it| !unchanged.contains(&it.key));
        let missing: Vec<&FileObject> =
            prev.files().map(|(_, f)| f).filter(|f| !carried.matched_prev.contains(&f.id)).collect();
        if !missing.is_empty() {
            if opts.retire_missing {
                retired = missing.iter().map(|f| f.id.clone()).collect();
                retired.sort();
            } else {
                let keys: Vec<&str> = missing.iter().map(|f| f.content_url.as_str()).collect();
                return Err(Error::Usage(format!(
                    "files of the superseded batch are missing from the directory: {}. A correction cannot tell \
                     deleted from not re-uploaded; pass --retire-missing to retire them",
                    keys.join(", ")
                )));
            }
        }
    }

    resolve_cross_file(&mut items);

    // Subject table.
    let mut subjects: BTreeSet<SubjectKey> = BTreeSet::new();
    for it in &items {
        subjects.extend(it.det.subjects.iter().cloned());
        subjects.extend(it.declared_subjects.iter().cloned());
    }

    // Header sensitivity.
    let mut sensitivity = SensitivityDeclaration {
        direct_identifiers_removed: opts.attest_direct_identifiers_removed,
        synthetic: opts.synthetic.then_some(true),
        ..Default::default()
    };
    let mut header_origins = Vec::new();
    let declared: BTreeMap<Flag, bool> = opts.declare.iter().copied().collect();
    let detected: BTreeSet<Flag> = items.iter().flat_map(|it| it.det.flags.iter().copied()).collect();
    for f in Flag::ALL {
        if let Some(v) = declared.get(&f) {
            sensitivity.set_flag(f, Some(*v));
            header_origins.push(origin(
                &format!("/sensitivity/{}", f.as_str()),
                Origin::Declared,
                "option.declare",
                None,
            ));
        } else if detected.contains(&f) {
            sensitivity.set_flag(f, Some(true));
            header_origins.push(origin(&format!("/sensitivity/{}", f.as_str()), Origin::Detected, "content", None));
        }
    }
    header_origins.push(origin(
        "/sensitivity/directIdentifiersRemoved",
        Origin::Declared,
        if opts.attest_direct_identifiers_removed { "option.attest" } else { "default" },
        None,
    ));
    if opts.synthetic {
        header_origins.push(origin("/sensitivity/synthetic", Origin::Declared, "option.synthetic", None));
    }

    // File entries.
    let mut files: Vec<FileObject> = items.iter().map(|it| file_object(it, &sensitivity)).collect();
    files.sort_by(|a, b| a.content_url.cmp(&b.content_url));

    // File sets and joins.
    let all_keys: Vec<&str> = items.iter().map(|it| it.key.as_str()).collect();
    let sets = propose_sets(&items, &all_keys, opts)?;
    let (record_sets, join_origins) = propose_joins(&items, &sets);

    let mut distribution: Vec<DistributionItem> = files.into_iter().map(DistributionItem::File).collect();
    let mut sets: Vec<FileSet> = sets.into_iter().map(|(s, _)| s).collect();
    sets.sort_by(|a, b| a.id.cmp(&b.id));
    distribution.extend(sets.into_iter().map(DistributionItem::Set));

    let identity_origins = [
        ("/contributorId", true),
        ("/sourceId", true),
        ("/url", true),
        ("/registerVersion", identity.register_version.is_some()),
    ];
    let mut value_origins: Vec<ValueOrigin> = identity_origins
        .iter()
        .filter(|(_, present)| *present)
        .map(|(p, _)| origin(p, Origin::Declared, identity.method, None))
        .collect();
    value_origins.extend(header_origins);
    value_origins.extend(join_origins);

    let prev = opts.previous.as_ref().filter(|_| opts.correction);
    let sidecar = Sidecar {
        context: artifacts::context().clone(),
        id: opts.sidecar_id.clone().unwrap_or_else(ids::random_urn),
        type_: "sc:Dataset".into(),
        conforms_to: vec![artifacts::CROISSANT_URI.into(), artifacts::rddc_conforms_to()],
        name: format!("{}/{}", identity.source_id, opts.batch_id),
        description: None,
        url: identity.url.clone(),
        date_created: opts.created_at.clone().unwrap_or_else(now_utc),
        was_attributed_to: tool_agent(),
        sidecar_type: SidecarType::Deposit,
        contributor_id: identity.contributor_id.clone(),
        source_id: identity.source_id.clone(),
        batch_id: opts.batch_id.clone(),
        interaction: Interaction::Upsert,
        notice_ref: None,
        register_version: identity.register_version.clone(),
        supersedes: prev.map(|p| p.id.clone()),
        supersedes_batch: prev.map(|p| p.batch_id.clone()),
        retired_files: (!retired.is_empty()).then_some(retired),
        was_derived_from: None,
        sensitivity,
        subjects: subject_table(subjects),
        distribution,
        record_set: (!record_sets.is_empty()).then_some(record_sets),
        value_origins: (!value_origins.is_empty()).then_some(value_origins),
        additional_property: None,
    };
    Ok(Generated { sidecar, notes })
}

pub(crate) fn origin(path: &str, o: Origin, method: &str, confidence: Option<f64>) -> ValueOrigin {
    ValueOrigin {
        field_path: path.into(),
        origin: o,
        method: Some(method.into()),
        confidence,
        confirmed: (o == Origin::Inferred).then_some(false),
    }
}

pub(crate) fn tool_agent() -> Agent {
    Agent {
        type_: AgentType::SoftwareApplication,
        name: "rddc-sidecar".into(),
        software_version: Some(artifacts::TOOL_VERSION.into()),
    }
}

/// The current UTC time to the second, `YYYY-MM-DDThh:mm:ssZ`.
pub fn now_utc() -> String {
    let fmt = time::macros::format_description!("[year]-[month]-[day]T[hour]:[minute]:[second]Z");
    time::OffsetDateTime::now_utc().format(&fmt).expect("formats")
}

pub(crate) fn subject_table(subjects: BTreeSet<SubjectKey>) -> Vec<SubjectEntry> {
    let mut v: Vec<SubjectEntry> = subjects
        .into_iter()
        .map(|(id_system, uri, subject_id)| SubjectEntry {
            subject_id,
            id_system,
            identifier_system_uri: uri,
            consent_ref: None,
            additional_property: None,
        })
        .collect();
    v.sort_by(|a, b| {
        (a.id_system.as_str(), &a.subject_id, &a.identifier_system_uri).cmp(&(
            b.id_system.as_str(),
            &b.subject_id,
            &b.identifier_system_uri,
        ))
    });
    v
}

fn apply_manifest(items: &mut [Item], m: &Manifest) -> Result<()> {
    let mut mismatched = Vec::new();
    for it in items.iter_mut() {
        let row = &m.rows[&it.key];
        let dg = it.det.digests.as_ref().expect("generation hashes every file");
        if row.sha256.as_ref().is_some_and(|s| !s.eq_ignore_ascii_case(&dg.sha256))
            || row.md5.as_ref().is_some_and(|s| !s.eq_ignore_ascii_case(&dg.md5))
        {
            mismatched.push(it.key.clone());
        }
        if let Some(modality) = row.modality {
            it.det.modality = modality;
            it.extra_origins.push(note("/modality", Origin::Declared, "manifest", None));
        }
        if let Some(sid) = &row.subject_id {
            it.declared_subjects.push((IdSystem::Contributor, None, sid.clone()));
            it.subject_ids_override = Some(vec![sid.clone()]);
            it.extra_origins.push(note("/subjectIds", Origin::Declared, "manifest", None));
        }
    }
    if !mismatched.is_empty() {
        return Err(Error::Usage(format!(
            "checksums in the manifest do not match the files (integrity.checksum_mismatch): {}",
            mismatched.join(", ")
        )));
    }
    Ok(())
}

fn note(path: &str, origin: Origin, method: &str, confidence: Option<f64>) -> detect::OriginNote {
    detect::OriginNote { field_path: path.into(), origin, method: method.into(), confidence }
}

#[derive(Default)]
struct Carried {
    /// Keys of files identical to an earlier entry (same contentUrl and sha256).
    unchanged: Vec<String>,
    /// `@id`s of earlier entries matched by contentUrl or by a move.
    matched_prev: BTreeSet<String>,
}

/// Assign `@id`s (spec 6.3).
fn assign_ids(items: &mut [Item], prev: Option<&Sidecar>, source_id: &str, batch_id: &str) -> Carried {
    let mut carried = Carried::default();
    let prev_files: Vec<&FileObject> = prev.map(|p| p.files().map(|(_, f)| f).collect()).unwrap_or_default();
    let by_url: BTreeMap<&str, &FileObject> = prev_files.iter().map(|f| (f.content_url.as_str(), *f)).collect();
    let mut used: BTreeSet<&str> = BTreeSet::new();
    let sha = |it: &Item| it.det.digests.as_ref().expect("hashed").sha256.clone();
    // Exact matches first, so moves only consider unmatched entries.
    for it in items.iter_mut() {
        if let Some(f) = by_url.get(it.key.as_str()) {
            carried.matched_prev.insert(f.id.clone());
            if f.sha256 == sha(it) {
                it.id = f.id.clone();
                used.insert(f.id.as_str());
                carried.unchanged.push(it.key.clone());
            } else {
                it.supersedes = Some(f.id.clone());
                used.insert(f.id.as_str());
            }
        }
    }
    for it in items.iter_mut().filter(|it| it.id.is_empty()) {
        let s = sha(it);
        if it.supersedes.is_none() {
            let candidates: Vec<&&FileObject> =
                prev_files.iter().filter(|f| f.sha256 == s && !used.contains(f.id.as_str())).collect();
            if candidates.len() == 1 {
                let f = candidates[0];
                it.id = f.id.clone();
                used.insert(f.id.as_str());
                carried.matched_prev.insert(f.id.clone());
                continue;
            }
        }
        it.id = ids::file_urn(source_id, batch_id, &it.key, &s);
    }
    carried
}

/// Facts that depend on other files: index targets, mates, dictionaries,
/// manifests, subjects named in file names.
fn resolve_cross_file(items: &mut [Item]) {
    let by_key: BTreeMap<String, usize> = items.iter().enumerate().map(|(i, it)| (it.key.clone(), i)).collect();
    let ids: Vec<String> = items.iter().map(|it| it.id.clone()).collect();
    let known_subjects: BTreeMap<String, ()> =
        items.iter().flat_map(|it| it.det.subjects.iter().map(|s| (s.2.clone(), ()))).collect();
    let classes: Vec<FileClass> = items.iter().map(|it| it.det.class).collect();
    let modalities: Vec<Modality> = items.iter().map(|it| it.det.modality).collect();

    for i in 0..items.len() {
        let key = items[i].key.clone();
        let (dir, name, _, _) = split_key(&key);
        match items[i].det.class {
            FileClass::IndexFile => {
                let target = detect::index_targets(&key).into_iter().find_map(|t| by_key.get(&t).copied());
                match target {
                    Some(t) => items[i].index_of = Some(ids[t].clone()),
                    None => {
                        let it = &mut items[i];
                        it.det.class = FileClass::GenericFile;
                        it.det.notes.push("index file without its target; described as GenericFile".into());
                    }
                }
            }
            FileClass::SequenceReadsFile => {
                if let Some(t) = detect::mate_name(name).and_then(|m| by_key.get(&join(dir, &m)).copied()) {
                    items[i].paired_with = Some(ids[t].clone());
                    items[i].extra_origins.push(note("/pairedWith", Origin::Inferred, "name.mate", Some(0.8)));
                }
            }
            FileClass::AlignmentFile | FileClass::VariantFile if items[i].det.reference_genome.is_none() => {
                let it = &mut items[i];
                it.det.reference_genome = Some("unknown".into());
                it.extra_origins.push(note("/referenceGenome", Origin::Inferred, "none", Some(0.0)));
                it.det.notes.push("reference genome not found in the header; set referenceGenome".into());
            }
            FileClass::DocumentationFile => {
                if let Some(m) = items[i].det.bulk_manifest.clone() {
                    // Declared outputs present in the batch, matched by file name in
                    // the manifest's directory, else anywhere when unique.
                    let mut about = Vec::new();
                    for url in &m.outputs {
                        let base = url.rsplit('/').next().unwrap_or(url);
                        let t = by_key.get(&join(dir, base)).copied().or_else(|| {
                            let hits: Vec<usize> =
                                (0..items.len()).filter(|&j| split_key(&items[j].key).1 == base).collect();
                            (hits.len() == 1).then(|| hits[0])
                        });
                        if let Some(t) = t {
                            about.push(ids[t].clone());
                        }
                    }
                    let modality = about
                        .first()
                        .and_then(|id| ids.iter().position(|x| x == id))
                        .map_or(Modality::ClinicalFhir, |j| modalities[j]);
                    items[i].det.modality = modality;
                    items[i].about = Some(about);
                } else {
                    // A data dictionary documents the data files in its directory.
                    let siblings: Vec<usize> = (0..items.len())
                        .filter(|&j| j != i && split_key(&items[j].key).0 == dir)
                        .filter(|&j| matches!(classes[j], FileClass::TabularFile | FileClass::OmopTableFile))
                        .collect();
                    let siblings = if siblings.is_empty() {
                        (0..items.len())
                            .filter(|&j| {
                                j != i
                                    && split_key(&items[j].key).0 == dir
                                    && classes[j] != FileClass::DocumentationFile
                            })
                            .collect()
                    } else {
                        siblings
                    };
                    if let Some(&j) = siblings.first() {
                        items[i].det.modality = modalities[j];
                    }
                    items[i].about = Some(siblings.iter().map(|&j| ids[j].clone()).collect());
                    items[i].extra_origins.push(note("/about", Origin::Inferred, "name.dictionary", Some(0.7)));
                    if siblings.is_empty() {
                        items[i].det.notes.push("documentation file with nothing to document in its directory".into());
                    }
                }
            }
            FileClass::ClinicalDocumentFile
                if items[i].det.subjects.is_empty() && items[i].subject_ids_override.is_none() =>
            {
                // A known subject ID appearing in the file name.
                // Tokens split on `_ . space`, keeping hyphenated IDs such as
                // UUIDs whole, and also split on `-`.
                let coarse = name.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == ':'));
                let fine = name.split(|c: char| !(c.is_ascii_alphanumeric() || c == ':'));
                let tokens: BTreeSet<&str> = coarse.chain(fine).filter(|t| !t.is_empty()).collect();
                let hits: Vec<String> =
                    tokens.iter().filter(|t| known_subjects.contains_key(**t)).map(|t| t.to_string()).collect();
                if !hits.is_empty() {
                    items[i].subject_ids_override = Some(hits);
                    items[i].extra_origins.push(note("/subjectIds", Origin::Inferred, "name.subject_id", Some(0.8)));
                }
            }
            _ => {}
        }
    }
}

fn join(dir: &str, name: &str) -> String {
    if dir.is_empty() {
        name.to_string()
    } else {
        format!("{dir}/{name}")
    }
}

fn file_object(it: &Item, header: &SensitivityDeclaration) -> FileObject {
    let d = &it.det;
    let dg = d.digests.as_ref().expect("hashed");
    let mut f = FileObject::new(
        it.id.clone(),
        d.class,
        it.key.clone(),
        it.meta.size,
        d.encoding_format.clone(),
        dg.sha256.clone(),
        d.modality,
    );
    f.md5 = Some(dg.md5.clone());
    f.compression = d.compression;
    f.supersedes = it.supersedes.clone();
    f.record_count = d.record_count;
    match d.class {
        FileClass::FhirBundleFile => f.bundle_type = d.bundle_type.or(Some(BundleType::Collection)),
        FileClass::FhirResourceFile | FileClass::FhirNdjsonFile => f.resource_type = d.resource_type.clone(),
        FileClass::OmopTableFile => f.cdm_table = d.cdm_table.clone(),
        FileClass::CcdaDocumentFile => f.template_ids = d.template_ids.clone(),
        FileClass::TabularFile => f.table_name = d.table_name.clone(),
        FileClass::DocumentationFile => {
            f.about = Some(it.about.clone().unwrap_or_default().into_iter().map(NodeRef::new).collect())
        }
        FileClass::AlignmentFile | FileClass::VariantFile => f.reference_genome = d.reference_genome.clone(),
        FileClass::SequenceReadsFile => f.paired_with = it.paired_with.clone().map(NodeRef::new),
        FileClass::IndexFile => f.index_of = it.index_of.clone().map(NodeRef::new),
        _ => {}
    }
    // Subjects.
    let ids: Vec<String> = match &it.subject_ids_override {
        Some(v) => v.clone(),
        None => d.subjects.iter().map(|s| s.2.clone()).collect::<BTreeSet<_>>().into_iter().collect(),
    };
    if d.class.requires_subject_ids() || (!ids.is_empty() && ids.len() <= FILE_SUBJECT_LIMIT) {
        f.subject_ids = Some(ids);
    }
    // Per-file overrides in the restrictive direction (spec 6.2).
    let mut s = FileSensitivity::default();
    let mut origins: Vec<detect::OriginNote> = d.origins.iter().chain(it.extra_origins.iter()).cloned().collect();
    if d.class == FileClass::FhirBundleFile && d.bundle_type.is_none() {
        origins.push(note("/bundleType", Origin::Inferred, "default", Some(0.0)));
    }
    for flag in &d.flags {
        if header.flag(*flag) == Some(false) {
            s.set_flag(*flag, Some(true));
            origins.push(note(&format!("/sensitivity/{}", flag.as_str()), Origin::Detected, "content", None));
        }
    }
    if !s.is_empty() {
        f.sensitivity = Some(s);
    }
    origins.sort_by(|a, b| a.field_path.cmp(&b.field_path));
    if !origins.is_empty() {
        f.value_origins =
            Some(origins.into_iter().map(|o| origin(&o.field_path, o.origin, &o.method, o.confidence)).collect());
    }
    f
}

/// File name extension used in globs: the last extension, plus the one
/// before it when the last is a compression suffix.
fn glob_ext(name: &str) -> Option<String> {
    let parts: Vec<&str> = name.split('.').collect();
    if parts.len() < 2 {
        return None;
    }
    let last = parts[parts.len() - 1];
    if parts.len() >= 3 && matches!(last, "gz" | "bz2" | "xz" | "zst" | "bgz") {
        Some(format!("{}.{last}", parts[parts.len() - 2]))
    } else {
        Some(last.to_string())
    }
}

/// `includes` globs that select exactly `members` among `all`.
pub(crate) fn globs_for(members: &[&str], all: &[&str]) -> Vec<String> {
    let member_set: BTreeSet<&str> = members.iter().copied().collect();
    let others: Vec<&str> = all.iter().copied().filter(|k| !member_set.contains(k)).collect();
    let selects_only_members = |pats: &[String]| -> bool {
        batch::glob_set(pats)
            .is_ok_and(|g| others.iter().all(|k| !g.is_match(k)) && members.iter().all(|k| g.is_match(k)))
    };
    let exts: Option<BTreeSet<String>> = members.iter().map(|k| glob_ext(split_key(k).1)).collect();
    // One directory prefix for the whole set.
    if let Some(exts) = &exts {
        let dirs: Vec<Vec<&str>> =
            members.iter().map(|k| split_key(k).0.split('/').filter(|s| !s.is_empty()).collect()).collect();
        let mut common: Vec<&str> = dirs.first().cloned().unwrap_or_default();
        for d in &dirs {
            let n = common.iter().zip(d).take_while(|(a, b)| a == b).count();
            common.truncate(n);
        }
        let flat = dirs.iter().all(|d| d.len() == common.len());
        let prefix = common.iter().map(|s| batch::escape(s)).collect::<Vec<_>>().join("/");
        let pats: Vec<String> = exts
            .iter()
            .map(|e| {
                let file = format!("*.{}", batch::escape(e));
                match (prefix.is_empty(), flat) {
                    (true, true) => file,
                    (true, false) => format!("**/{file}"),
                    (false, true) => format!("{prefix}/{file}"),
                    (false, false) => format!("{prefix}/**/{file}"),
                }
            })
            .collect();
        if selects_only_members(&pats) {
            return pats;
        }
    }
    // Per directory and extension; literal keys where a glob over-selects.
    let mut groups: BTreeMap<(String, Option<String>), Vec<&str>> = BTreeMap::new();
    for k in members {
        let (dir, name, _, _) = split_key(k);
        groups.entry((dir.to_string(), glob_ext(name))).or_default().push(k);
    }
    let mut out = BTreeSet::new();
    for ((dir, ext), keys) in groups {
        let pat = ext.map(|e| {
            let file = format!("*.{}", batch::escape(&e));
            if dir.is_empty() {
                file
            } else {
                format!("{}/{file}", batch::escape(&dir))
            }
        });
        match pat {
            Some(p)
                if batch::glob_set(std::slice::from_ref(&p)).is_ok_and(|g| others.iter().all(|k| !g.is_match(k))) =>
            {
                out.insert(p);
            }
            _ => out.extend(keys.iter().map(|k| batch::escape(k))),
        }
    }
    out.into_iter().collect()
}

/// Proposed file sets with their member indexes (spec 5.3).
fn propose_sets(items: &[Item], all_keys: &[&str], opts: &GenerateOptions) -> Result<Vec<(FileSet, Vec<usize>)>> {
    let mut groups: BTreeMap<(SetClass, String), Vec<usize>> = BTreeMap::new();
    let by_dir = |class: FileClass| -> BTreeMap<String, Vec<usize>> {
        let mut m: BTreeMap<String, Vec<usize>> = BTreeMap::new();
        for (i, it) in items.iter().enumerate().filter(|(_, it)| it.det.class == class) {
            m.entry(split_key(&it.key).0.to_string()).or_default().push(i);
        }
        m
    };
    for (dir, v) in by_dir(FileClass::FhirNdjsonFile) {
        groups.insert((SetClass::FhirBulkExport, dir), v);
    }
    for (dir, v) in by_dir(FileClass::OmopTableFile) {
        groups.insert((SetClass::OmopCdmInstance, dir), v);
    }
    for (dir, mut v) in by_dir(FileClass::TabularFile) {
        if v.len() >= 2 {
            // Dictionaries next to the tables belong to the dataset.
            v.extend(
                by_dir(FileClass::DocumentationFile)
                    .get(&dir)
                    .into_iter()
                    .flatten()
                    .filter(|&&j| items[j].det.bulk_manifest.is_none()),
            );
            v.sort();
            groups.insert((SetClass::TabularDataset, dir), v);
        }
    }
    let all_of = |class: FileClass| -> Vec<usize> {
        items.iter().enumerate().filter(|(_, it)| it.det.class == class).map(|(i, _)| i).collect()
    };
    let mut bundles = all_of(FileClass::FhirBundleFile);
    bundles.extend(all_of(FileClass::FhirResourceFile));
    bundles.sort();
    if !bundles.is_empty() {
        groups.insert((SetClass::FhirBundleCollection, String::new()), bundles);
    }
    let ccda = all_of(FileClass::CcdaDocumentFile);
    if !ccda.is_empty() {
        groups.insert((SetClass::CcdaDocumentSet, String::new()), ccda);
    }

    // Deterministic IDs: class name in snake_case, -2, -3 … in member order.
    let mut ordered: Vec<((SetClass, String), Vec<usize>)> = groups.into_iter().collect();
    ordered.sort_by(|a, b| (a.0 .0, &items[a.1[0]].key).cmp(&(b.0 .0, &items[b.1[0]].key)));
    let mut seen: BTreeMap<SetClass, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for ((class, dir), members) in ordered {
        let n = seen.entry(class).or_insert(0);
        *n += 1;
        let base = snake_case(class.local_name());
        let id = if *n == 1 { base } else { format!("{base}-{n}") };
        let keys: Vec<&str> = members.iter().map(|&i| items[i].key.as_str()).collect();
        let dirs: BTreeSet<&str> = keys.iter().map(|k| split_key(k).0).collect();
        let label = match class {
            SetClass::FhirBulkExport => "FHIR bulk export",
            SetClass::FhirBundleCollection => "FHIR bundles",
            SetClass::OmopCdmInstance => "OMOP CDM instance",
            SetClass::CcdaDocumentSet => "C-CDA documents",
            SetClass::TabularDataset => "Tabular dataset",
            SetClass::DocumentSet => "Documents",
            SetClass::FileCollection => "Files",
        };
        let name = match dirs.iter().next() {
            Some(d) if dirs.len() == 1 && !d.is_empty() => format!("{label} ({d}/)"),
            _ => label.to_string(),
        };
        let mut s = FileSet::new(id, class, name);
        let formats: BTreeSet<&str> = members.iter().map(|&i| items[i].det.encoding_format.as_str()).collect();
        if formats.len() == 1 {
            s.encoding_format = formats.into_iter().next().map(str::to_string);
        }
        s.includes = Some(globs_for(&keys, all_keys));
        if members.len() <= HAS_PART_LIMIT {
            let mut parts: Vec<NodeRef> = members.iter().map(|&i| NodeRef::new(items[i].id.clone())).collect();
            parts.sort_by(|a, b| {
                let ka = items.iter().find(|it| it.id == a.id).map(|it| &it.key);
                let kb = items.iter().find(|it| it.id == b.id).map(|it| &it.key);
                ka.cmp(&kb)
            });
            s.has_part = Some(parts);
        }
        let subj: BTreeSet<&SubjectKey> = members.iter().flat_map(|&i| items[i].det.subjects.iter()).collect();
        if !subj.is_empty() {
            s.subject_count = Some(subj.len() as u64);
        }
        let mut origins = Vec::new();
        match class {
            SetClass::FhirBulkExport | SetClass::FhirBundleCollection => {
                let mut c = vec![standards::FHIR_R4.to_string()];
                match opts.us_core.as_deref() {
                    Some("none") => {}
                    Some(v) => {
                        c.push(format!("{}{v}", standards::US_CORE_PREFIX));
                        origins.push(origin("/conformsTo", Origin::Declared, "option.us_core", None));
                    }
                    None if members.iter().any(|&i| items[i].det.us_core) => c.push(standards::US_CORE_61.into()),
                    None => {}
                }
                s.conforms_to = Some(c);
                if class == SetClass::FhirBulkExport {
                    let from_manifest = items
                        .iter()
                        .filter(|it| split_key(&it.key).0 == dir)
                        .find_map(|it| it.det.bulk_manifest.as_ref()?.export_time.clone());
                    s.export_time = match (from_manifest, &opts.export_time) {
                        (Some(t), _) => Some(t),
                        (None, Some(t)) => {
                            origins.push(origin("/exportTime", Origin::Declared, "option.export_time", None));
                            Some(t.clone())
                        }
                        (None, None) => {
                            return Err(Error::Usage(format!(
                                "the FHIR bulk export in {}/ has no status manifest with transactionTime; pass \
                                 --export-time",
                                dir
                            )))
                        }
                    };
                }
            }
            SetClass::OmopCdmInstance => {
                s.conforms_to = Some(vec![standards::OMOP_CDM_54.into()]);
                omop_set(&mut s, &members, items, opts, &mut origins)?;
            }
            SetClass::CcdaDocumentSet => {
                s.conforms_to = Some(vec![standards::CCDA_21.into()]);
                if members.iter().any(|&i| items[i].det.ccda_release.as_deref() != Some("2.1")) {
                    origins.push(origin("/conformsTo", Origin::Inferred, "ccda.us_realm_header", Some(0.5)));
                }
            }
            _ => {}
        }
        if !origins.is_empty() {
            s.value_origins = Some(origins);
        }
        out.push((s, members));
    }
    Ok(out)
}

fn omop_set(
    s: &mut FileSet,
    members: &[usize],
    items: &[Item],
    opts: &GenerateOptions,
    origins: &mut Vec<ValueOrigin>,
) -> Result<()> {
    let row = members.iter().find_map(|&i| items[i].det.cdm_source_row.clone()).unwrap_or_default();
    let get = |k: &str| row.get(k).filter(|v| !v.is_empty()).cloned();
    let mut missing = Vec::new();
    s.vocabulary_version = get("vocabulary_version").or_else(|| {
        let v = opts.vocabulary_version.clone();
        if v.is_some() {
            origins.push(origin("/vocabularyVersion", Origin::Declared, "option.vocabulary_version", None));
        }
        v
    });
    if s.vocabulary_version.is_none() {
        missing.push("--vocabulary-version");
    }
    let name = get("cdm_source_name").or_else(|| {
        let v = opts.cdm_source_name.clone();
        if v.is_some() {
            origins.push(origin("/cdmSource/cdmSourceName", Origin::Declared, "option.cdm_source_name", None));
        }
        v
    });
    if name.is_none() {
        missing.push("--cdm-source-name");
    }
    let hints: BTreeSet<&str> = members.iter().filter_map(|&i| items[i].det.cdm_version_hint).collect();
    let version = get("cdm_version").map(|v| v.trim_start_matches(['v', 'V']).to_string()).or_else(|| {
        if let Some(v) = &opts.cdm_version {
            origins.push(origin("/cdmSource/cdmVersion", Origin::Declared, "option.cdm_version", None));
            return Some(v.clone());
        }
        if hints.len() == 1 {
            origins.push(origin("/cdmSource/cdmVersion", Origin::Inferred, "omop.version_columns", Some(0.8)));
            return hints.iter().next().map(|h| h.to_string());
        }
        None
    });
    if version.is_none() {
        missing.push("--cdm-version");
    }
    if !missing.is_empty() {
        let dir = split_key(&items[members[0]].key).0;
        return Err(Error::Usage(format!(
            "the OMOP CDM instance in {dir}/ has no usable cdm_source table; pass {}",
            missing.join(", ")
        )));
    }
    let date = |k: &str| {
        let fmt = time::macros::format_description!("[year]-[month]-[day]");
        get(k).filter(|v| time::Date::parse(v, &fmt).is_ok())
    };
    s.cdm_source = Some(CdmSource {
        cdm_source_name: name.unwrap(),
        cdm_source_abbreviation: get("cdm_source_abbreviation"),
        cdm_holder: get("cdm_holder"),
        cdm_etl_reference: get("cdm_etl_reference"),
        source_release_date: date("source_release_date"),
        cdm_release_date: date("cdm_release_date"),
        cdm_version: version.unwrap(),
    });
    Ok(())
}

fn snake_case(s: &str) -> String {
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if c.is_ascii_uppercase() {
            if i > 0 {
                out.push('_');
            }
            out.push(c.to_ascii_lowercase());
        } else {
            out.push(c);
        }
    }
    out
}

/// A local ID from a free-form name: letters, digits and `. _ - /` only.
fn local_id(s: &str) -> String {
    let id: String =
        s.chars().map(|c| if c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-') { c } else { '_' }).collect();
    if id.is_empty() {
        "_".into()
    } else {
        id
    }
}

/// Joins between tables of each tabular dataset (spec 5.4): record sets and
/// the sidecar-level origins of their `references`.
fn propose_joins(items: &[Item], sets: &[(FileSet, Vec<usize>)]) -> (Vec<RecordSet>, Vec<ValueOrigin>) {
    struct Join {
        child: usize,
        child_col: String,
        child_int: bool,
        parent: usize,
        parent_col: String,
        parent_int: bool,
        overlap: f64,
    }
    let mut joins = Vec::new();
    for (_, members) in sets.iter().filter(|(s, _)| s.additional_type == SetClass::TabularDataset) {
        let tables: Vec<usize> =
            members.iter().copied().filter(|&i| items[i].det.class == FileClass::TabularFile).collect();
        for &a in &tables {
            for cs in &items[a].det.join_samples {
                let c = cs.column.to_lowercase();
                let mut best: Option<Join> = None;
                for &b in tables.iter().filter(|&&b| b != a) {
                    let sb = detect::singular(split_key(&items[b].key).2);
                    if c != sb && c != format!("{sb}_id") {
                        continue;
                    }
                    for ps in &items[b].det.join_samples {
                        let p = ps.column.to_lowercase();
                        let Some(distinct) = &ps.distinct else { continue };
                        if !(p == "id" || p == format!("{sb}_id")) || !ps.unique || ps.overflow || cs.head.is_empty() {
                            continue;
                        }
                        let hit = cs.head.iter().filter(|v| distinct.contains(*v)).count();
                        let overlap = hit as f64 / cs.head.len() as f64;
                        if overlap >= JOIN_OVERLAP && best.as_ref().is_none_or(|j| overlap > j.overlap) {
                            best = Some(Join {
                                child: a,
                                child_col: cs.column.clone(),
                                child_int: cs.all_integers,
                                parent: b,
                                parent_col: ps.column.clone(),
                                parent_int: ps.all_integers,
                                overlap,
                            });
                        }
                    }
                }
                joins.extend(best);
            }
        }
    }
    if joins.is_empty() {
        return (Vec::new(), Vec::new());
    }

    // One record set per participating table; IDs unique among all @ids.
    let mut taken: BTreeSet<String> = items.iter().map(|it| it.id.clone()).collect();
    for (s, _) in sets {
        taken.insert(s.id.clone());
    }
    let mut rs_id: BTreeMap<usize, String> = BTreeMap::new();
    let mut participants: Vec<usize> = joins.iter().flat_map(|j| [j.child, j.parent]).collect();
    participants.sort_by(|a, b| items[*a].key.cmp(&items[*b].key));
    participants.dedup();
    for &t in &participants {
        let base = local_id(items[t].det.table_name.as_deref().unwrap_or(split_key(&items[t].key).2));
        let mut id = base.clone();
        let mut n = 1;
        while taken.contains(&id) {
            n += 1;
            id = format!("{base}-{n}");
        }
        taken.insert(id.clone());
        rs_id.insert(t, id);
    }
    let data_type = |int: bool| vec![if int { "sc:Integer" } else { "sc:Text" }.to_string()];
    let field = |t: usize, col: &str, int: bool| RecordSetField {
        id: format!("{}/{}", rs_id[&t], local_id(col)),
        type_: "cr:Field".into(),
        name: col.to_string(),
        description: None,
        data_type: data_type(int),
        source: FieldSource {
            file_object: Some(NodeRef::new(items[t].id.clone())),
            file_set: None,
            extract: Extract { column: col.to_string() },
        },
        references: None,
    };
    let mut record_sets: BTreeMap<usize, RecordSet> = BTreeMap::new();
    for &t in &participants {
        record_sets.insert(
            t,
            RecordSet {
                id: rs_id[&t].clone(),
                type_: "cr:RecordSet".into(),
                name: items[t].det.table_name.clone().unwrap_or_else(|| rs_id[&t].clone()),
                description: None,
                key: None,
                field: Vec::new(),
            },
        );
    }
    for j in &joins {
        let pf = field(j.parent, &j.parent_col, j.parent_int);
        let prs = record_sets.get_mut(&j.parent).unwrap();
        if !prs.field.iter().any(|f| f.id == pf.id) {
            prs.key = Some(vec![NodeRef::new(pf.id.clone())]);
            prs.field.insert(0, pf.clone());
        }
        let mut cf = field(j.child, &j.child_col, j.child_int);
        cf.description = Some(format!(
            "Join to {}.{}; inferred from value overlap.",
            items[j.parent].det.table_name.as_deref().unwrap_or(""),
            j.parent_col
        ));
        cf.references = Some(FieldReference { field: NodeRef::new(pf.id.clone()) });
        let crs = record_sets.get_mut(&j.child).unwrap();
        match crs.field.iter_mut().find(|f| f.id == cf.id) {
            Some(existing) => {
                existing.references = cf.references.clone();
                existing.description = cf.description.clone();
            }
            None => crs.field.push(cf),
        }
    }
    let mut record_sets: Vec<RecordSet> = record_sets.into_values().collect();
    record_sets.sort_by(|a, b| a.id.cmp(&b.id));
    for rs in &mut record_sets {
        let key = rs.key.as_ref().and_then(|k| k.first()).map(|k| k.id.clone());
        rs.field.sort_by(|a, b| (Some(&a.id) != key.as_ref(), &a.name).cmp(&(Some(&b.id) != key.as_ref(), &b.name)));
    }
    let mut origins = Vec::new();
    for (i, rs) in record_sets.iter().enumerate() {
        for (k, f) in rs.field.iter().enumerate() {
            if f.references.is_none() {
                continue;
            }
            let j = joins
                .iter()
                .find(|j| rs_id[&j.child] == rs.id && f.name == j.child_col)
                .expect("every reference comes from a join");
            origins.push(origin(
                &format!("/recordSet/{i}/field/{k}/references"),
                Origin::Inferred,
                "join.value_overlap",
                Some((j.overlap * 100.0).round() / 100.0),
            ));
        }
    }
    (record_sets, origins)
}

#[cfg(test)]
pub(crate) mod tests_support {
    use super::*;

    pub(crate) fn options() -> GenerateOptions {
        GenerateOptions {
            identity: IdentityOptions {
                contributor_id: Some("ta2-site-a".into()),
                source_id: Some("src-1".into()),
                bucket: Some("rddc-deposit".into()),
                prefix: Some("{sourceId}/{batchId}/".into()),
                ..Default::default()
            },
            batch_id: "b01".into(),
            sidecar_id: Some("urn:uuid:00000000-0000-4000-8000-000000000000".into()),
            created_at: Some("2026-10-28T00:00:00Z".into()),
            attest_direct_identifiers_removed: true,
            export_time: Some("2026-10-27T08:00:00Z".into()),
            ..Default::default()
        }
    }

    pub(crate) fn sample_batch() -> BTreeMap<String, Vec<u8>> {
        let mut m = BTreeMap::new();
        m.insert("fhir/Patient.ndjson".into(), b"{\"resourceType\":\"Patient\",\"id\":\"p1\"}\n".to_vec());
        m.insert("fhir/Observation.ndjson".into(), b"{\"resourceType\":\"Observation\",\"id\":\"o1\"}\n".to_vec());
        m.insert("registry/patients.csv".into(), b"id,sex\np1,F\np2,M\n".to_vec());
        m.insert("registry/visits.csv".into(), b"id,patient_id\nv1,p1\nv2,p2\nv3,p1\n".to_vec());
        m.insert("notes/p1-note.txt".into(), b"Seen today.\n".to_vec());
        m.insert(".hidden".into(), b"x".to_vec());
        m
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::*;
    use super::*;
    use crate::store::mem::MemStore;

    fn opts() -> GenerateOptions {
        options()
    }

    #[test]
    fn generates_sets_joins_and_subjects() {
        let store = MemStore::new(sample_batch());
        let g = generate_from(&store, &opts(), &|_, _| {}).unwrap();
        let s = &g.sidecar;
        assert_eq!(s.url, "s3://rddc-deposit/src-1/b01/");
        let urls: Vec<&str> = s.files().map(|(_, f)| f.content_url.as_str()).collect();
        assert_eq!(
            urls,
            vec![
                "fhir/Observation.ndjson",
                "fhir/Patient.ndjson",
                "notes/p1-note.txt",
                "registry/patients.csv",
                "registry/visits.csv"
            ]
        );
        let set_ids: Vec<&str> = s.sets().map(|(_, f)| f.id.as_str()).collect();
        assert_eq!(set_ids, vec!["fhir_bulk_export", "tabular_dataset"]);
        let fhir = s.sets().next().unwrap().1;
        assert_eq!(fhir.includes.as_deref().unwrap(), ["fhir/*.ndjson"]);
        let rs = s.record_sets();
        assert_eq!(rs.len(), 2);
        assert_eq!(rs[1].field[0].references.as_ref().unwrap().field.id, "patients/id");
        let inferred: Vec<&ValueOrigin> =
            s.value_origins.as_ref().unwrap().iter().filter(|o| o.origin == Origin::Inferred).collect();
        assert_eq!(inferred.len(), 1);
        assert_eq!(inferred[0].field_path, "/recordSet/1/field/0/references");
        // The note names subject p1 in its file name.
        let note = s.files().find(|(_, f)| f.content_url == "notes/p1-note.txt").unwrap().1;
        assert_eq!(note.subject_ids.as_deref().unwrap(), ["p1"]);
    }

    #[test]
    fn deterministic_ids() {
        let store = MemStore::new(sample_batch());
        let a = generate_from(&store, &opts(), &|_, _| {}).unwrap();
        let f = a.sidecar.files().next().unwrap().1;
        assert_eq!(f.id, ids::file_urn("src-1", "b01", &f.content_url, &f.sha256));
    }

    #[test]
    fn globs_select_exactly() {
        let all = ["a/x.csv", "a/y.csv", "a/z.txt", "b/c/w.csv"];
        assert_eq!(globs_for(&["a/x.csv", "a/y.csv"], &all), vec!["a/*.csv"]);
        assert_eq!(globs_for(&["a/x.csv"], &all), vec!["a/x.csv"]);
        assert_eq!(globs_for(&["a/x.csv", "a/y.csv", "b/c/w.csv"], &all), vec!["**/*.csv"]);
    }
}

#[cfg(test)]
mod determinism {
    use super::tests_support::*;
    use super::*;
    use crate::io::to_canonical_json;
    use crate::store::mem::MemStore;
    use proptest::prelude::*;

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(24))]
        /// Shuffled listings and thread counts give identical output.
        #[test]
        fn shuffled_listing_and_threads(seed in any::<u64>(), threads in 1usize..6) {
            let files = sample_batch();
            let reference = {
                let store = MemStore::new(files.clone());
                to_canonical_json(&generate_from(&store, &options(), &|_, _| {}).unwrap().sidecar)
            };
            let mut store = MemStore::new(files);
            // Fisher–Yates with a small LCG, so the case is reproducible from the seed.
            let mut s = seed | 1;
            for i in (1..store.order.len()).rev() {
                s = s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
                store.order.swap(i, (s >> 33) as usize % (i + 1));
            }
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let out = pool.install(|| to_canonical_json(&generate_from(&store, &options(), &|_, _| {}).unwrap().sidecar));
            prop_assert_eq!(out, reference);
        }
    }
}
