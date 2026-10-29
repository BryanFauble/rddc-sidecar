# rddc-sidecar

`rddc-sidecar` is the tool contributors to the Rare Disease Data Commons run
on a batch directory to **generate** its metadata sidecar
(`_rddc_sidecar.json`), **validate** it, and fix what validation reports
before upload. It is a single self-contained binary: no runtime, no network
access, no Rust toolchain needed on the contributor's machine.

A sidecar is a Croissant 1.1 dataset extended with RDDC terms. The model is
governed in [rddc-model](../rddc-model) (`schema/rddc_sidecar.yaml`); this
tool vendors the generated JSON Schema, JSON-LD context and examples from a
tagged rddc-model release. The specification of this tool is
`rddc-model/docs/sidecar_tool_spec.md`.

| Bundled | Version |
| --- | --- |
| Sidecar schema | 0.1.0 |
| rddc-model release | see `crates/rddc-sidecar-core/schema/MODEL_REF` and `rddc-sidecar --version` |

## Install

Tagged releases publish binaries for Linux (x86_64, aarch64; static musl),
macOS (arm64, x86_64) and Windows (x86_64) as GitHub release assets with
SHA-256 sums (`.github/workflows/release.yml`). To build from source:

```bash
cargo build --release          # target/release/rddc-sidecar
```

## Use

The **source descriptor** (`rddc_source.json`) is issued by the ACT at
onboarding. It carries your contributor ID, source ID, bucket, prefix pattern
and registered modalities. With it, the generator fills the batch identity and
the validator runs the register checks offline.

```bash
# Draft the sidecar, then validate it (generate does both; exit 1 on errors)
rddc-sidecar generate ./batch --source rddc_source.json --batch-id 2026-10-b01 \
    --attest-direct-identifiers-removed

# Accept the values the generator inferred (joins, dictionary targets, …)
rddc-sidecar confirm ./batch/_rddc_sidecar.json --all-inferred
rddc-sidecar confirm ./batch/_rddc_sidecar.json --joins --reject     # or drop them

# Validate again: checksums, reconciliation with the directory, all rules
rddc-sidecar validate ./batch/_rddc_sidecar.json --source rddc_source.json
rddc-sidecar validate ./batch/_rddc_sidecar.json --format json      # machine-readable report

rddc-sidecar inspect ./batch/_rddc_sidecar.json
```

Then upload the data files first and the sidecar last (`aws s3 sync`, the
Synapse client or your own tooling). The tool does not upload. Do not upload
`_rddc_sidecar.json.bak`, which `confirm` keeps next to the sidecar.

Without a descriptor, name the register values yourself; register checks are
then deferred to receipt (a warning says so):

```bash
rddc-sidecar generate ./batch --contributor-id ta2-site-a --source-id src-ta2-01 \
    --bucket rddc-deposit-ta2 --prefix '{sourceId}/{batchId}/' --batch-id 2026-10-b01 \
    --attest-direct-identifiers-removed
```

Other commands:

```bash
# Corrections: carry file IDs forward and write only new or changed files
rddc-sidecar generate ./batch --source rddc_source.json --batch-id 2026-11-c01 \
    --previous old/_rddc_sidecar.json --correction [--retire-missing] --attest-direct-identifiers-removed

# File-free notices (subjects CSV: subjectId, idSystem[, identifierSystemUri, consentRef])
rddc-sidecar notice withdraw --subjects withdraw.csv --notice-ref govern:notice/2026-0117 \
    --source rddc_source.json --batch-id 2026-11-w01 --attest-direct-identifiers-removed

# Start from a manifest CSV (key[, modality, sha256, md5, subject_id]); checksums are verified
rddc-sidecar from-table manifest.csv ./batch --source rddc_source.json --batch-id b01 \
    --attest-direct-identifiers-removed

rddc-sidecar schema --json-schema | --descriptor-schema | --context | --version
```

Useful `generate` options: `--synthetic` (identifier findings become
warnings), `--declare containsZipCodes=false` (header sensitivity flags; the
generator never sets a flag to its permissive value itself), `--fhir-subject
identifier --identifier-system <uri>`, `--exclude <glob>`, `--export-time`,
`--vocabulary-version` / `--cdm-source-name` / `--cdm-version` (when the batch
lacks a bulk status manifest or a `cdm_source` table), `--us-core <version|none>`,
and `--sidecar-id` / `--created-at` for reproducible output.

Global options: `--format text|json`, `--quiet`, `--threads N`, `--no-color`.
Exit status: 0 no errors (warnings allowed), 1 errors, 2 usage or I/O failure.

Reports never contain data values, only rule IDs, JSON pointers, file keys and
column names. Text output shortens file keys that are themselves flagged as
identifiers.

## What it detects

| Content | Class |
| --- | --- |
| FHIR Bundle JSON / other FHIR JSON / FHIR NDJSON | `FhirBundleFile` / `FhirResourceFile` / `FhirNdjsonFile` |
| Bulk Data `$export` status or `$import` Parameters manifest | `DocumentationFile` about the declared outputs |
| CSV/TSV/Parquet matching a CDM 5.4 table | `OmopTableFile` |
| C-CDA `ClinicalDocument` | `CcdaDocumentFile` |
| Other tables, JSON Lines | `TabularFile` (joins inferred within a directory) |
| `*dictionary*`, `*codebook*`, `README*` | `DocumentationFile` |
| Text, PDF, RTF | `ClinicalDocumentFile` |
| FASTQ, BAM/CRAM, VCF, `.bai/.crai/.tbi/.csi` | `SequenceReadsFile`, `AlignmentFile`, `VariantFile`, `IndexFile` |
| DICOM, PNG, JPEG, TIFF / MP4, WAV, … | `ImagingFile` / `MediaFile` |
| Anything else | `GenericFile` |

gzip, bzip2, xz and zstd are detected from the magic number; detection runs on
the decompressed stream while the checksums cover the stored bytes. File sets
(`FhirBulkExport`, `FhirBundleCollection`, `OmopCdmInstance`,
`CcdaDocumentSet`, `TabularDataset`) are proposed with `includes` globs, and
`hasPart` up to 10,000 members. See [docs/implementation.md](docs/implementation.md)
for the rule catalogue and the decisions taken where the spec left room.

## Repository layout

| Path | Contents |
| --- | --- |
| `crates/rddc-sidecar-core` | Library: model types, detection, generation, validation, reports. Not a published API |
| `crates/rddc-sidecar-core/schema/` | Vendored rddc-model artifacts and examples (`make vendor`) |
| `crates/rddc-sidecar` | The CLI |
| `fixtures/` | Small Synthea, OMOP 5.4 and tabular fixtures; `golden/` holds the expected sidecars |
| `fuzz/` | `cargo fuzz` targets for the sidecar parser and the detectors |
| `scripts/` | Fixture cutting, Synthea → OMOP fixture generator, mlcroissant cross-check, scale check |

## Development

```bash
make test        # unit, conformance, rule, golden and CLI tests
make lint        # rustfmt + clippy -D warnings
make golden      # rewrite fixtures/golden/ after an intended output change; review the diff
make croissant   # every golden and vendored example through mlcroissant 1.1.x (needs uv)
make scale       # 120,000-file C-CDA batch: timings and peak RSS
```

### Schema updates

The schema is authoritative. Change it in rddc-model first, tag a release,
then vendor that tag. Never vendor from a branch:

```bash
make vendor MODEL_REF=v0.1.0          # from ../rddc-model; MODEL_URL=… to fetch over HTTPS
make golden && make test
```

Bump the tool version in the same commit when the bundled schema changes.

### Test data

Synthea data is generated with the jar under `synthea/` (not committed), for
example a Bulk Data export plus CSV:

```bash
java -jar synthea/synthea-with-dependencies.jar -p 30 -s 7 \
  --exporter.baseDirectory=./testdata/synthea_bulk/ \
  --exporter.fhir.bulk_data=true --exporter.csv.export=true Massachusetts
python3 scripts/synthea_to_omop.py testdata/synthea_bulk/csv testdata/omop54
scripts/make_fixtures.sh      # re-cut fixtures/ from synthea/output and testdata/
```

Synthea file names contain patient names; they are expected to trigger
`sensitivity.identifier_in_key`.

## License

Apache-2.0.
