#!/usr/bin/env bash
# Cut the committed test fixtures from locally generated data.
#
#   synthea/output/      Synthea run (see README: "Test data")
#   testdata/synthea_bulk  Synthea bulk export (exporter.fhir.bulk_data=true)
#   testdata/omop54      OMOP CDM 5.4 tables from scripts/synthea_to_omop.py
#
# Usage: scripts/make_fixtures.sh   (from the repository root)
set -euo pipefail
out=fixtures
rm -rf "$out"/synthea_mixed "$out"/synthea_bulk "$out"/omop54
mkdir -p "$out"/synthea_mixed/{fhir,ccda,notes} "$out"/synthea_bulk/fhir "$out"/omop54

# Two patients: one bundle plain, one gzipped; their C-CDA documents and notes.
a=Ezekiel373_Walter473_4f083ce3-f12b-bb4b-7353-e17f0cd55b0a
b=Wilfredo622_Fritsch593_aee7bbe1-0c45-c028-1e62-1f4cdb30c273
cp synthea/output/fhir/$a.json "$out"/synthea_mixed/fhir/
gzip -n -c synthea/output/fhir/$b.json > "$out"/synthea_mixed/fhir/$b.json.gz
for p in $a $b; do
  cp synthea/output/ccda/$p.xml "$out"/synthea_mixed/ccda/
  cp synthea/output/notes/$p.txt "$out"/synthea_mixed/notes/
done

# Bulk export: a few resources per type, Observation gzipped.
head -n 5 testdata/synthea_bulk/fhir/Patient.ndjson > "$out"/synthea_bulk/fhir/Patient.ndjson
head -n 10 testdata/synthea_bulk/fhir/Encounter.ndjson > "$out"/synthea_bulk/fhir/Encounter.ndjson
head -n 10 testdata/synthea_bulk/fhir/Condition.ndjson > "$out"/synthea_bulk/fhir/Condition.ndjson
head -n 20 testdata/synthea_bulk/fhir/Observation.ndjson | gzip -n > "$out"/synthea_bulk/fhir/Observation.ndjson.gz
cat > "$out"/synthea_bulk/fhir/export_status.json <<'JSON'
{
  "transactionTime": "2026-10-28T21:39:38Z",
  "request": "http://localhost:8000/$export",
  "requiresAccessToken": false,
  "output": [
    {"type": "Patient", "url": "http://localhost:8000/Patient.ndjson"},
    {"type": "Encounter", "url": "http://localhost:8000/Encounter.ndjson"},
    {"type": "Condition", "url": "http://localhost:8000/Condition.ndjson"},
    {"type": "Observation", "url": "http://localhost:8000/Observation.ndjson.gz"}
  ],
  "error": []
}
JSON

# OMOP CDM 5.4: header and five rows per table.
for f in testdata/omop54/*.csv; do head -n 6 "$f" > "$out"/omop54/"$(basename "$f")"; done
echo "fixtures written to $out/"
