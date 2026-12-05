# Open Issues

Issues raised from rddc-model for the tool to fix. The requirements are
`rddc-model/docs/sidecar_requirements.md`; the tool spec is
`rddc-model/docs/sidecar_tool_spec.md`.

## 1. Sidecar file name is `_sidecar.json`

**Status (2026-12-04): done.** No `_rddc_sidecar` remains in code, tests or docs.


The decided name is `_sidecar.json` at the root of the batch prefix
(requirements FR-1; tool spec sections 2 and 4, `--output` default). The tool
writes and looks for `_rddc_sidecar.json`.

Where:

- `crates/rddc-sidecar-core/src/artifacts.rs:25` (`SIDECAR_NAME`)
- `crates/rddc-sidecar/src/main.rs:60`, `:156` (help text)
- `crates/rddc-sidecar-core/tests/rules.rs`, `crates/rddc-sidecar/tests/cli.rs`
- `README.md`, `docs/implementation.md`
- the `confirm` backup, `_rddc_sidecar.json.bak`

Done when `generate`, `notice` and `from-table` write `_sidecar.json` by
default, reconciliation excludes `_sidecar.json` (and its `.bak`) from the
batch's data objects, and no `_rddc_sidecar` remains in code, tests or docs.

## 2. Re-vendor the schema from a tagged rddc-model release

**Status (2026-12-04): done.** Vendored `v0.1.0` (`MODEL_REF`), which also brings `data.yaml` for the class annotations; `make golden` and `make croissant` pass and the README shows the release. The subject table rule and the removed correction fields were already in place. v0.1.0 changed more than listed here (concrete format classes, class-fixed modality and sensitivity flags, `md5` required, `contributorContact`, `measurementTechnique`/`sequencingPlatform`, `containsSubStateGeography`); see `docs/implementation.md`.


`crates/rddc-sidecar-core/schema/MODEL_REF` is `UNRELEASED`. The vendored
JSON Schema, context and examples predate several model changes. Vendor from a
tag (`make vendor MODEL_REF=<tag>`), never from a branch.

Prerequisite: rddc-model must tag a release with these changes. The existing
`v0.2.0` tag is the earlier snake_case model and must not be vendored.

Model changes the tool must follow once vendored:

- **Interaction `add` replaces `upsert`.** See issue 3.
- **Subject table rule.** The table may be empty only for an `add` batch whose
  files all have modality `metadata`. Every other batch (`withdraw`,
  `restrict`, `consent`, or `add` with any non-`metadata` file) needs at least
  one subject. The tool spec (section 7) replaces the finding `subjects.required_for_notice`
  with `subjects.empty_table`; today `validate.rs:765` checks only notice and
  consent batches.
- **Correction fields removed.** The model rejects `supersedes`,
  `supersedesBatch` and `retiredFiles` (rddc-model `scripts/check_examples.py`,
  "removed …" cases). The vendored `examples/correction.json` and
  `generate --correction` / `--retire-missing` write them. How corrections and
  resubmissions work is still an open question for the model; until it is
  settled, these options should be removed or hidden rather than
  produce sidecars the model rejects.
- **Size estimate.** The model and tool spec now cite this repo's measurement
  (93 MB for 120,000 C-CDA files). The note in `docs/implementation.md` that
  contrasts it with "the 54 MB of spec section 9" can be dropped.

Done when `MODEL_REF` names the tag, `make golden` and `make croissant` pass on
the new artifacts, and `README.md` shows the bundled schema version.

## 3. Use `add` as the interaction for data batches

**Status (2026-12-04): done.** `upsert` remains only in the rejection message and its tests.


The model's interaction values are `add`, `withdraw`, `restrict` and
`consent`. `add` was proposed as `upsert` in the Infrastructure Plan and
renamed because a batch never updates data in place: changed content gets a
new file ID (FR-6). The schema lists `upsert` only as an alias for reference;
it is not valid input.

Where:

- `crates/rddc-sidecar-core/src/model.rs:44` (`Upsert = "upsert"`)
- `crates/rddc-sidecar/src/main.rs:127` (`--interaction` default and value parser)
- `crates/rddc-sidecar-core/src/notice.rs:66` (error message)
- golden files: `fixtures/golden/omop54.json`, `tabular_join.json`,
  `synthea_mixed.json`, `synthea_bulk.json`
- `docs/implementation.md` (`generate --interaction` note)

Done when `generate` writes `"interaction": "add"` by default, `validate`
rejects `upsert` with a message that names `add` (for example "`upsert` is
the plan's name for `add`"), and no `upsert` remains outside that message and
its test.

## 4. Remove the sidecar type and derived sidecars

**Status (2026-12-04): done in code.** `sidecarType` and `wasGeneratedBy` remain only in mutations that check the schema rejects them. Not checked: the tool spec's rule table, since rddc-model no longer carries the tool spec.


The model dropped FR-30. A sidecar describes a deposit only; pipeline outputs
do not get sidecars, because Synapse registers them with the provenance
tracked in Cirro (Infrastructure Plan §4.3). Once re-vendored (issue 2), the
schema rejects `sidecarType`, sidecar-level `wasDerivedFrom` and
`wasGeneratedBy`. A file's `wasDerivedFrom` now names only files in the same
sidecar, like a file set's.

Where:

- `crates/rddc-sidecar-core/src/model.rs:41` (`SidecarType`), `:185`
  (`sidecar_type`), `:374` (`Activity`), `:491` (`was_generated_by`), and the
  sidecar-level `was_derived_from`
- `crates/rddc-sidecar-core/src/validate.rs`: the `derived.provenance` rule
  (`:982`); `references.external_unresolved` and the input-sidecar checks
  (`:571`–`:605`), which file-level `wasDerivedFrom` now replaces with
  in-document resolution under `references.unknown_node`; the register check
  that skips the bucket comparison for non-deposit sidecars (`:1047`), which
  should now always run
- `crates/rddc-sidecar-core/src/notice.rs:111`, `:121`;
  `crates/rddc-sidecar-core/src/inspect.rs:25`, `:62`;
  `crates/rddc-sidecar/src/render.rs:75`; `report.rs:39` (`"derived"` stage)
- `validate --previous` (`crates/rddc-sidecar/src/main.rs:200`): only needed
  to resolve cross-sidecar references and the correction fields of issue 2;
  remove it from `validate` (`generate --previous` stays, for carrying file IDs
  forward)
- tests: `tests/conformance.rs:94`, `tests/rules.rs:186`, `:275`–`:293`,
  `:465`, `:517`
- vendored `examples/derived_omop.json` and `sidecarType` in the golden files
  (removed by re-vendoring and `make golden`)

Done when no `sidecarType`, `derived`, `wasGeneratedBy` or
`references.external_unresolved` remains in code, tests or fixtures, and the
tool spec's rule table (rddc-model `docs/sidecar_tool_spec.md` section 7)
matches the implemented rules.

## 5. Write file sets before data files in `distribution`

**Status (2026-12-04): done.** `make golden` kept every `@id`; the conformance mutations target the same entries at their new positions.


The tool spec (section 6.5) now orders `distribution` as file sets sorted by
`@id`, then data files sorted by `contentUrl`. This reverses the earlier
order. In a large batch (the 120,000-file C-CDA scale test), the file sets and
their `conformsTo`, `exportTime` and CDM details sit after every file entry;
with sets first, a reader sees the batch's structure at the top. Validation is
unaffected: the sidecar is loaded whole and references resolve anywhere in the
document. rddc-model's examples and site recipes already use the new order.

Where:

- `crates/rddc-sidecar-core/src/generate.rs:299`–`:302`: `distribution` is
  built from the sorted files, then extended with the sorted sets. `from-table`
  goes through the same path; `confirm` edits in place and keeps the existing
  order
- golden files: `fixtures/golden/omop54.json`, `tabular_join.json`,
  `synthea_mixed.json`, `synthea_bulk.json` (regenerate with `make golden`)
- `crates/rddc-sidecar-core/tests/conformance.rs:78`–`:149`: the must-fail
  mutations address `deposit_fhir_omop.json` entries by position. In the
  re-vendored example (issue 2), `Patient.ndjson` moves from
  `/distribution/0` to `/distribution/4` and the OMOP set from
  `/distribution/5` to `/distribution/1` (rddc-model
  `scripts/check_examples.py` made the same change)

Done when `generate` writes file sets first, `make golden` produces diffs that
change only the `distribution` order, the conformance mutations target the
same entries as before, and `make croissant` passes. The tool spec's plan to
archive the Python prototype once this tool passes the same golden-fixture
checks now assumes the new order: either the prototype changes too, or that
comparison ignores `distribution` order.
