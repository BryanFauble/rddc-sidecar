# Implementation notes

How this implementation reads `rddc-model/docs/sidecar_tool_spec.md` (Draft
0.1) where the spec leaves a choice open, where it departs from a suggestion,
and what the spec should be corrected on.

## Rule catalogue

The rules of spec 7.2, plus the rules this implementation adds (marked
*added*). Rule IDs are stable. E = error, W = warning, I = info.

| Rule | Sev | Check |
| --- | --- | --- |
| `syntax.utf8` *added* | E | The document is not UTF-8 |
| `syntax.json` *added* | E | The document is not JSON (line and column only) |
| `schema.invalid` *added* | E | A JSON Schema violation, from the root schema or the item's `$defs/<class>` |
| `schema.unknown_class` | E | `additionalType` missing or not an RDDC class (spec 7.3) |
| `schema.model` *added* | E | Passes the schema but cannot be read into the model (defensive; should not occur) |
| `schema.conforms_to` | E | `conformsTo` lacks Croissant 1.1 or an RDDC sidecar URI |
| `schema.version_unsupported` | E | RDDC version not readable by this build |
| `identity.duplicate_id` | E | `@id` reused across sidecar, items, record sets, fields |
| `identity.duplicate_content_url` | E | `contentUrl` listed twice |
| `identity.reserved_name` | E | An entry for `_rddc_sidecar.json` |
| `identity.url_batch_mismatch` | W | `url` does not end with `/<batchId>/` (when the prefix pattern ends with `{batchId}/`) |
| `reconciliation.missing_object` | E | Entry without a file |
| `reconciliation.unlisted_object` | E | File without an entry |
| `reconciliation.carried_over` *added* | I | In a correction validated with `--previous`: unchanged files of the superseded batch present in the directory (not unlisted) |
| `reconciliation.listing` *added* | E | The batch directory cannot be listed |
| `integrity.size_mismatch` | E | `contentSize` ≠ stored size |
| `integrity.checksum_mismatch` | E | `sha256` or `md5` mismatch |
| `integrity.skipped` | I | `--no-checksums` |
| `integrity.unreadable` *added* | E | A listed file cannot be read |
| `references.*` | | As spec 7.2 |
| `subjects.*` | | As spec 7.2 |
| `sensitivity.*` | | As spec 7.2 |
| `conformance.*` | | As spec 7.2 |
| `confirmation.unconfirmed_inferred` | E | As spec 7.2 |
| `register.*` | | As spec 7.2; see "Register checks" |
| `derived.provenance` | E | As spec 7.2 |

`tests/rules.rs` has one test per rule: the base batch passes it and a
mutation fails it. `schema.model`, `reconciliation.listing` and
`integrity.unreadable` have no test.

## Decisions

**Model types (spec 3.1).** Distribution items are two structs, `FileObject`
and `FileSet`, holding the union of their subclasses' fields, with
`additionalType` as an enum. Which fields a class requires or allows is
enforced by the schema stage, which always runs first and checks each item
against `$defs/<class>`. All structs keep `deny_unknown_fields`. This was the
"first spike" decision: it avoids `flatten` and 22 near-identical structs and
keeps generation and validation code free of per-class matching.

**`serde_json` with `preserve_order`.** The spec suggests it off. It is on so
the bundled context is embedded in its published key order and so `confirm`,
which edits the JSON form, keeps order. Field order still comes from the
structs; output is byte-identical across runs (tested).

**The context.** `rddc_sidecar.context.jsonld` is a context *document*
(`{"@context": {…}}`). The sidecar's `@context` is the inner object, as in
the rddc-model examples. The spec's "embed … verbatim as `@context`" should
say so.

**Crates.** No `parquet`, `noodles`, `dicom-object`, `infer` or `insta`:
Parquet columns and row counts come from a ~150-line Thrift compact reader of
the footer; VCF and BAM headers are parsed directly; magic numbers are a
table; golden files are compared byte for byte (`make golden` rewrites them).
This keeps the binary small and the build portable to musl.

**Value origins.** A `valueOrigins` entry is written for every value that is
declared (options, descriptor, manifest), inferred (needs confirmation), or
detected by a heuristic (for example `tableName` from the file stem, a
`cdmTable` matched by columns rather than name). Values read by a class's
deterministic detector (a Bundle's `bundleType`, an NDJSON `resourceType`,
checksums) carry none. Writing an entry per value per file would roughly
double a 120,000-file sidecar.

**Inferred values the generator produces.** Joins between tables of a
`TabularDataset`; `about` of data dictionaries; `subjectIds` of clinical
documents taken from a known subject ID in the file name (Synthea notes);
`pairedWith` of FASTQ mates; a reference genome inferred from contig lengths;
`conformsTo` of a C-CDA set whose documents do not all declare R2.1; a
missing `bundleType`. When a required value cannot be found (VCF/BAM without a
reference) the generator writes `"unknown"` with an inferred origin of
confidence 0, so validation stops until someone edits or confirms it.

**Classes beyond the table in spec 5.** A Bulk Data status or `$import`
Parameters manifest is a `DocumentationFile` whose `about` lists the declared
outputs present in the batch, with the modality of those outputs (so register
checks pass). Data dictionaries take the modality of the tables they
document. FHIR NDJSON mixing resource types is a `GenericFile`
(`application/fhir+ndjson`) with a note; non-FHIR JSON Lines is a
`TabularFile`. An index file whose target is absent is a `GenericFile`.
`FhirResourceFile`s join the `FhirBundleCollection`, which the validator
accepts as members, so they are not `conformance.unassigned`.

**Compression.** BAM and index files are BGZF by format: they carry no
`compression` and `conformance.compression` does not flag their gzip magic.

**Identifier scans.** A column is reported by `sensitivity.identifier_column`
only when it holds a value (all rows at generation; the first 1,000 rows at
validation), so empty structural columns (OMOP `location.address_1`) do not
block a deposit. `sensitivity.identifier_in_key` flags a capitalised word
followed by digits (Synthea's `Aliza77`), two adjacent capitalised words that
are not known vocabulary (FHIR resource types, OMOP tables, …), and SSN, email
and phone patterns. A single capitalised word (`Claim.ndjson`) is not flagged.

**Validation without checksums.** `--no-checksums` still opens every file for
content sniffing, reading only its head (64 KiB). NDJSON `resourceType` is
then checked on the head's complete lines; with checksums it is checked on
every line during the hashing read. `generate` validates its own output
without re-hashing and without the `integrity.skipped` note.

**Corrections.** The spec says a correction lists only new or changed files
and that files of the superseded batch missing from the directory are errors
unless `--retire-missing`. That implies the directory holds the whole
corrected batch, so its unchanged files would be `unlisted_object` errors.
With `--previous`, validation reports them once as
`reconciliation.carried_over` (info) instead. They should not be uploaded to
the correction prefix. The spec should state the intended upload layout.

**Register checks.** `register.mismatch` checks the bucket and batch prefix
only for `deposit` sidecars; derived sidecars live in platform buckets.
`register.descriptor_stale` also fires when the sidecar has no
`registerVersion`.

**Supported versions.** "Current and previous major" is read with the minor
as the major for 0.x versions: this build reads 0.1.x and 0.0.x.

**`generate --interaction`.** Accepts only `upsert`; notices use `notice`. A
consent batch that carries files is not supported yet.

**`notice` output.** Defaults to `./_rddc_sidecar.json`.

**Thresholds (spec Q1).** `hasPart` up to 10,000 members, per-file
`subjectIds` up to 1,000 subjects, join overlap 95% of up to 2,000 sampled
child values against up to 200,000 distinct parent values. Constants in
`generate.rs` and `detect/tabular.rs`.

**Decompression.** Sniffing reads a bounded head (1 MiB decompressed at
generation, 64 KiB at validation). Detectors that need whole content (NDJSON,
delimited tables, FASTQ) stream it with bounded memory but no limit on
decompressed length.

## Measurements

`scripts/scale.sh` on a 120,000-file C-CDA batch (8-core laptop, SSD):

| Operation | Time | Peak RSS |
| --- | --- | --- |
| generate (hashing, detection) | 2.4 s | 1.06 GB |
| validate, no checksums | 1.5 s | 686 MB |
| validate, `--no-data` | 1.1 s | 657 MB |
| validate, checksums | 1.5 s | 687 MB |

The sidecar is 93 MB, not the 54 MB of spec section 9: entries carry `md5`,
two template IDs and `subjectIds` each.
