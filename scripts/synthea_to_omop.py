#!/usr/bin/env python3
"""Convert Synthea CSV output into a structurally valid OMOP CDM 5.4 snapshot.

This is a TEST FIXTURE GENERATOR, not an ETL. It produces tables with the
exact CDM 5.4 column sets so the sidecar tooling can detect an OMOP instance,
infer the CDM version, and extract subjects. Concept IDs are mostly 0 and
source values are kept; do not use the output for analysis.

Usage: synthea_to_omop.py <synthea_csv_dir> <out_dir> [--vocab-version "v5.0 25-AUG-2026"]
"""
from __future__ import annotations

import argparse
import csv
import sys
from datetime import date
from pathlib import Path

# Columns per CDM 5.4 table, in DDL order (same catalogue as the tool's omop_cdm.rs).
CDM54 = {
    'person': ['person_id', 'gender_concept_id', 'year_of_birth', 'month_of_birth', 'day_of_birth', 'birth_datetime', 'race_concept_id', 'ethnicity_concept_id', 'location_id', 'provider_id', 'care_site_id', 'person_source_value', 'gender_source_value', 'gender_source_concept_id', 'race_source_value', 'race_source_concept_id', 'ethnicity_source_value', 'ethnicity_source_concept_id'],
    'observation_period': ['observation_period_id', 'person_id', 'observation_period_start_date', 'observation_period_end_date', 'period_type_concept_id'],
    'visit_occurrence': ['visit_occurrence_id', 'person_id', 'visit_concept_id', 'visit_start_date', 'visit_start_datetime', 'visit_end_date', 'visit_end_datetime', 'visit_type_concept_id', 'provider_id', 'care_site_id', 'visit_source_value', 'visit_source_concept_id', 'admitted_from_concept_id', 'admitted_from_source_value', 'discharged_to_concept_id', 'discharged_to_source_value', 'preceding_visit_occurrence_id'],
    'visit_detail': ['visit_detail_id', 'person_id', 'visit_detail_concept_id', 'visit_detail_start_date', 'visit_detail_start_datetime', 'visit_detail_end_date', 'visit_detail_end_datetime', 'visit_detail_type_concept_id', 'provider_id', 'care_site_id', 'visit_detail_source_value', 'visit_detail_source_concept_id', 'admitted_from_concept_id', 'admitted_from_source_value', 'discharged_to_source_value', 'discharged_to_concept_id', 'preceding_visit_detail_id', 'parent_visit_detail_id', 'visit_occurrence_id'],
    'condition_occurrence': ['condition_occurrence_id', 'person_id', 'condition_concept_id', 'condition_start_date', 'condition_start_datetime', 'condition_end_date', 'condition_end_datetime', 'condition_type_concept_id', 'condition_status_concept_id', 'stop_reason', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'condition_source_value', 'condition_source_concept_id', 'condition_status_source_value'],
    'drug_exposure': ['drug_exposure_id', 'person_id', 'drug_concept_id', 'drug_exposure_start_date', 'drug_exposure_start_datetime', 'drug_exposure_end_date', 'drug_exposure_end_datetime', 'verbatim_end_date', 'drug_type_concept_id', 'stop_reason', 'refills', 'quantity', 'days_supply', 'sig', 'route_concept_id', 'lot_number', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'drug_source_value', 'drug_source_concept_id', 'route_source_value', 'dose_unit_source_value'],
    'procedure_occurrence': ['procedure_occurrence_id', 'person_id', 'procedure_concept_id', 'procedure_date', 'procedure_datetime', 'procedure_end_date', 'procedure_end_datetime', 'procedure_type_concept_id', 'modifier_concept_id', 'quantity', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'procedure_source_value', 'procedure_source_concept_id', 'modifier_source_value'],
    'device_exposure': ['device_exposure_id', 'person_id', 'device_concept_id', 'device_exposure_start_date', 'device_exposure_start_datetime', 'device_exposure_end_date', 'device_exposure_end_datetime', 'device_type_concept_id', 'unique_device_id', 'production_id', 'quantity', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'device_source_value', 'device_source_concept_id', 'unit_concept_id', 'unit_source_value', 'unit_source_concept_id'],
    'measurement': ['measurement_id', 'person_id', 'measurement_concept_id', 'measurement_date', 'measurement_datetime', 'measurement_time', 'measurement_type_concept_id', 'operator_concept_id', 'value_as_number', 'value_as_concept_id', 'unit_concept_id', 'range_low', 'range_high', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'measurement_source_value', 'measurement_source_concept_id', 'unit_source_value', 'unit_source_concept_id', 'value_source_value', 'measurement_event_id', 'meas_event_field_concept_id'],
    'observation': ['observation_id', 'person_id', 'observation_concept_id', 'observation_date', 'observation_datetime', 'observation_type_concept_id', 'value_as_number', 'value_as_string', 'value_as_concept_id', 'qualifier_concept_id', 'unit_concept_id', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'observation_source_value', 'observation_source_concept_id', 'unit_source_value', 'qualifier_source_value', 'value_source_value', 'observation_event_id', 'obs_event_field_concept_id'],
    'death': ['person_id', 'death_date', 'death_datetime', 'death_type_concept_id', 'cause_concept_id', 'cause_source_value', 'cause_source_concept_id'],
    'note': ['note_id', 'person_id', 'note_date', 'note_datetime', 'note_type_concept_id', 'note_class_concept_id', 'note_title', 'note_text', 'encoding_concept_id', 'language_concept_id', 'provider_id', 'visit_occurrence_id', 'visit_detail_id', 'note_source_value', 'note_event_id', 'note_event_field_concept_id'],
    'note_nlp': ['note_nlp_id', 'note_id', 'section_concept_id', 'snippet', 'offset', 'lexical_variant', 'note_nlp_concept_id', 'note_nlp_source_concept_id', 'nlp_system', 'nlp_date', 'nlp_datetime', 'term_exists', 'term_temporal', 'term_modifiers'],
    'specimen': ['specimen_id', 'person_id', 'specimen_concept_id', 'specimen_type_concept_id', 'specimen_date', 'specimen_datetime', 'quantity', 'unit_concept_id', 'anatomic_site_concept_id', 'disease_status_concept_id', 'specimen_source_id', 'specimen_source_value', 'unit_source_value', 'anatomic_site_source_value', 'disease_status_source_value'],
    'fact_relationship': ['domain_concept_id_1', 'fact_id_1', 'domain_concept_id_2', 'fact_id_2', 'relationship_concept_id'],
    'location': ['location_id', 'address_1', 'address_2', 'city', 'state', 'zip', 'county', 'location_source_value', 'country_concept_id', 'country_source_value', 'latitude', 'longitude'],
    'care_site': ['care_site_id', 'care_site_name', 'place_of_service_concept_id', 'location_id', 'care_site_source_value', 'place_of_service_source_value'],
    'provider': ['provider_id', 'provider_name', 'npi', 'dea', 'specialty_concept_id', 'care_site_id', 'year_of_birth', 'gender_concept_id', 'provider_source_value', 'specialty_source_value', 'specialty_source_concept_id', 'gender_source_value', 'gender_source_concept_id'],
    'payer_plan_period': ['payer_plan_period_id', 'person_id', 'payer_plan_period_start_date', 'payer_plan_period_end_date', 'payer_concept_id', 'payer_source_value', 'payer_source_concept_id', 'plan_concept_id', 'plan_source_value', 'plan_source_concept_id', 'sponsor_concept_id', 'sponsor_source_value', 'sponsor_source_concept_id', 'family_source_value', 'stop_reason_concept_id', 'stop_reason_source_value', 'stop_reason_source_concept_id'],
    'cost': ['cost_id', 'cost_event_id', 'cost_domain_id', 'cost_type_concept_id', 'currency_concept_id', 'total_charge', 'total_cost', 'total_paid', 'paid_by_payer', 'paid_by_patient', 'paid_patient_copay', 'paid_patient_coinsurance', 'paid_patient_deductible', 'paid_by_primary', 'paid_ingredient_cost', 'paid_dispensing_fee', 'payer_plan_period_id', 'amount_allowed', 'revenue_code_concept_id', 'revenue_code_source_value', 'drg_concept_id', 'drg_source_value'],
    'drug_era': ['drug_era_id', 'person_id', 'drug_concept_id', 'drug_era_start_date', 'drug_era_end_date', 'drug_exposure_count', 'gap_days'],
    'dose_era': ['dose_era_id', 'person_id', 'drug_concept_id', 'unit_concept_id', 'dose_value', 'dose_era_start_date', 'dose_era_end_date'],
    'condition_era': ['condition_era_id', 'person_id', 'condition_concept_id', 'condition_era_start_date', 'condition_era_end_date', 'condition_occurrence_count'],
    'episode': ['episode_id', 'person_id', 'episode_concept_id', 'episode_start_date', 'episode_start_datetime', 'episode_end_date', 'episode_end_datetime', 'episode_parent_id', 'episode_number', 'episode_object_concept_id', 'episode_type_concept_id', 'episode_source_value', 'episode_source_concept_id'],
    'episode_event': ['episode_id', 'event_id', 'episode_event_field_concept_id'],
    'metadata': ['metadata_id', 'metadata_concept_id', 'metadata_type_concept_id', 'name', 'value_as_string', 'value_as_concept_id', 'value_as_number', 'metadata_date', 'metadata_datetime'],
    'cdm_source': ['cdm_source_name', 'cdm_source_abbreviation', 'cdm_holder', 'source_description', 'source_documentation_reference', 'cdm_etl_reference', 'source_release_date', 'cdm_release_date', 'cdm_version', 'cdm_version_concept_id', 'vocabulary_version'],
    'concept': ['concept_id', 'concept_name', 'domain_id', 'vocabulary_id', 'concept_class_id', 'standard_concept', 'concept_code', 'valid_start_date', 'valid_end_date', 'invalid_reason'],
    'vocabulary': ['vocabulary_id', 'vocabulary_name', 'vocabulary_reference', 'vocabulary_version', 'vocabulary_concept_id'],
    'domain': ['domain_id', 'domain_name', 'domain_concept_id'],
    'concept_class': ['concept_class_id', 'concept_class_name', 'concept_class_concept_id'],
    'concept_relationship': ['concept_id_1', 'concept_id_2', 'relationship_id', 'valid_start_date', 'valid_end_date', 'invalid_reason'],
    'relationship': ['relationship_id', 'relationship_name', 'is_hierarchical', 'defines_ancestry', 'reverse_relationship_id', 'relationship_concept_id'],
    'concept_synonym': ['concept_id', 'concept_synonym_name', 'language_concept_id'],
    'concept_ancestor': ['ancestor_concept_id', 'descendant_concept_id', 'min_levels_of_separation', 'max_levels_of_separation'],
    'source_to_concept_map': ['source_code', 'source_concept_id', 'source_vocabulary_id', 'source_code_description', 'target_concept_id', 'target_vocabulary_id', 'valid_start_date', 'valid_end_date', 'invalid_reason'],
    'drug_strength': ['drug_concept_id', 'ingredient_concept_id', 'amount_value', 'amount_unit_concept_id', 'numerator_value', 'numerator_unit_concept_id', 'denominator_value', 'denominator_unit_concept_id', 'box_size', 'valid_start_date', 'valid_end_date', 'invalid_reason'],
    'cohort': ['cohort_definition_id', 'subject_id', 'cohort_start_date', 'cohort_end_date'],
    'cohort_definition': ['cohort_definition_id', 'cohort_definition_name', 'cohort_definition_description', 'definition_type_concept_id', 'cohort_definition_syntax', 'subject_concept_id', 'cohort_initiation_date'],
}

GENDER = {"M": "8507", "F": "8532"}
RACE = {"white": "8527", "black": "8516", "asian": "8515", "native": "8657", "other": "0", "hawaiian": "8557"}
ETH = {"hispanic": "38003563", "nonhispanic": "38003564"}
VISIT = {"ambulatory": "9202", "outpatient": "9202", "wellness": "9202", "emergency": "9203",
         "inpatient": "9201", "urgentcare": "9203", "hospice": "8546", "snf": "8863", "home": "581476", "virtual": "581399"}


def d(s: str) -> str:
    return s[:10] if s else ""


def dt(s: str) -> str:
    return s.replace("Z", "") if s else ""


def write(out: Path, table: str, rows: list[dict[str, str]]) -> None:
    cols = CDM54[table]
    with open(out / f"{table}.csv", "w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=cols, extrasaction="ignore")
        w.writeheader()
        for r in rows:
            w.writerow({c: r.get(c, "") for c in cols})


def read(src: Path, name: str) -> list[dict[str, str]]:
    p = src / name
    if not p.exists():
        return []
    with open(p, encoding="utf-8", newline="") as fh:
        return list(csv.DictReader(fh))


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("synthea_csv_dir", type=Path)
    ap.add_argument("out_dir", type=Path)
    ap.add_argument("--vocab-version", default="v5.0 25-AUG-2026")
    ap.add_argument("--source-name", default="Synthea synthetic population (test fixture)")
    a = ap.parse_args()
    src, out = a.synthea_csv_dir, a.out_dir
    out.mkdir(parents=True, exist_ok=True)

    patients = read(src, "patients.csv")
    pid = {p["Id"]: i + 1 for i, p in enumerate(patients)}      # person_id integers
    enc = read(src, "encounters.csv")
    vid = {e["Id"]: i + 1 for i, e in enumerate(enc)}
    orgs = read(src, "organizations.csv")
    cid = {o["Id"]: i + 1 for i, o in enumerate(orgs)}
    provs = read(src, "providers.csv")
    prid = {p["Id"]: i + 1 for i, p in enumerate(provs)}

    person, obs_period, death, location = [], [], [], []
    for p in patients:
        i = pid[p["Id"]]
        by = p["BIRTHDATE"].split("-")
        location.append({"location_id": str(i), "city": "", "state": p.get("STATE", ""), "zip": (p.get("ZIP") or "")[:3],
                         "county": p.get("COUNTY", ""), "location_source_value": "", "country_concept_id": "42046186",
                         "country_source_value": "US"})
        person.append({
            "person_id": str(i), "gender_concept_id": GENDER.get(p["GENDER"], "0"),
            "year_of_birth": by[0], "month_of_birth": str(int(by[1])), "day_of_birth": str(int(by[2])),
            "birth_datetime": "", "race_concept_id": RACE.get(p["RACE"], "0"),
            "ethnicity_concept_id": ETH.get(p["ETHNICITY"], "0"), "location_id": str(i), "provider_id": "", "care_site_id": "",
            "person_source_value": p["Id"], "gender_source_value": p["GENDER"], "gender_source_concept_id": "0",
            "race_source_value": p["RACE"], "race_source_concept_id": "0",
            "ethnicity_source_value": p["ETHNICITY"], "ethnicity_source_concept_id": "0",
        })
        if p.get("DEATHDATE"):
            death.append({"person_id": str(i), "death_date": p["DEATHDATE"], "death_type_concept_id": "32817",
                          "cause_concept_id": "0"})
    # observation periods from encounters
    span: dict[str, list[str]] = {}
    for e in enc:
        s = span.setdefault(e["PATIENT"], [d(e["START"]), d(e["STOP"] or e["START"])])
        s[0] = min(s[0], d(e["START"]))
        s[1] = max(s[1], d(e["STOP"] or e["START"]))
    for n, (p, (s, e_)) in enumerate(sorted(span.items()), 1):
        if p in pid:
            obs_period.append({"observation_period_id": str(n), "person_id": str(pid[p]),
                               "observation_period_start_date": s, "observation_period_end_date": e_,
                               "period_type_concept_id": "32817"})
    care_site = [{"care_site_id": str(cid[o["Id"]]), "care_site_name": "", "place_of_service_concept_id": "0",
                  "location_id": "", "care_site_source_value": o["Id"]} for o in orgs]
    provider = [{"provider_id": str(prid[p["Id"]]), "provider_name": "", "npi": "", "specialty_concept_id": "0",
                 "care_site_id": str(cid.get(p["ORGANIZATION"], "")), "gender_concept_id": GENDER.get(p["GENDER"], "0"),
                 "provider_source_value": p["Id"], "specialty_source_value": p["SPECIALITY"],
                 "gender_source_value": p["GENDER"]} for p in provs]
    visit = []
    for e in enc:
        if e["PATIENT"] not in pid:
            continue
        visit.append({"visit_occurrence_id": str(vid[e["Id"]]), "person_id": str(pid[e["PATIENT"]]),
                      "visit_concept_id": VISIT.get(e["ENCOUNTERCLASS"], "0"), "visit_start_date": d(e["START"]),
                      "visit_start_datetime": dt(e["START"]), "visit_end_date": d(e["STOP"] or e["START"]),
                      "visit_end_datetime": dt(e["STOP"]), "visit_type_concept_id": "32817",
                      "provider_id": str(prid.get(e["PROVIDER"], "")), "care_site_id": str(cid.get(e["ORGANIZATION"], "")),
                      "visit_source_value": e["CODE"], "visit_source_concept_id": "0",
                      "admitted_from_concept_id": "0", "discharged_to_concept_id": "0"})

    def ev(rows, idcol_prefix, start, stop, code, table_rows, extra):
        for n, r in enumerate(rows, 1):
            if r["PATIENT"] not in pid:
                continue
            base = {f"{idcol_prefix}_id": str(n), "person_id": str(pid[r["PATIENT"]]),
                    "visit_occurrence_id": str(vid.get(r.get("ENCOUNTER", ""), "")), "provider_id": ""}
            base.update(extra(r))
            table_rows.append(base)

    cond, drug, proc, meas, obs, dev = [], [], [], [], [], []
    ev(read(src, "conditions.csv"), "condition_occurrence", "START", "STOP", "CODE", cond, lambda r: {
        "condition_concept_id": "0", "condition_start_date": d(r["START"]), "condition_end_date": d(r["STOP"]),
        "condition_type_concept_id": "32817", "condition_source_value": r["CODE"], "condition_source_concept_id": "0"})
    ev(read(src, "medications.csv"), "drug_exposure", "START", "STOP", "CODE", drug, lambda r: {
        "drug_concept_id": "0", "drug_exposure_start_date": d(r["START"]), "drug_exposure_end_date": d(r["STOP"]) or d(r["START"]),
        "drug_type_concept_id": "32817", "quantity": r.get("DISPENSES", ""), "drug_source_value": r["CODE"], "drug_source_concept_id": "0"})
    ev(read(src, "procedures.csv"), "procedure_occurrence", "START", "STOP", "CODE", proc, lambda r: {
        "procedure_concept_id": "0", "procedure_date": d(r["START"]), "procedure_datetime": dt(r["START"]),
        "procedure_end_date": d(r.get("STOP", "")), "procedure_type_concept_id": "32817",
        "procedure_source_value": r["CODE"], "procedure_source_concept_id": "0"})
    ev(read(src, "devices.csv"), "device_exposure", "START", "STOP", "CODE", dev, lambda r: {
        "device_concept_id": "0", "device_exposure_start_date": d(r["START"]), "device_exposure_end_date": d(r["STOP"]),
        "device_type_concept_id": "32817", "unique_device_id": r.get("UDI", ""), "device_source_value": r["CODE"],
        "device_source_concept_id": "0"})
    for r in read(src, "observations.csv"):
        if r["PATIENT"] not in pid:
            continue
        target = meas if r.get("CATEGORY") in ("laboratory", "vital-signs") else obs
        n = len(target) + 1
        if target is meas:
            meas.append({"measurement_id": str(n), "person_id": str(pid[r["PATIENT"]]), "measurement_concept_id": "0",
                         "measurement_date": d(r["DATE"]), "measurement_datetime": dt(r["DATE"]),
                         "measurement_type_concept_id": "32817", "value_as_number": r["VALUE"] if r["TYPE"] == "numeric" else "",
                         "unit_concept_id": "0", "visit_occurrence_id": str(vid.get(r["ENCOUNTER"], "")),
                         "measurement_source_value": r["CODE"], "measurement_source_concept_id": "0",
                         "unit_source_value": r.get("UNITS", ""), "value_source_value": r["VALUE"],
                         "meas_event_field_concept_id": "0"})
        else:
            obs.append({"observation_id": str(n), "person_id": str(pid[r["PATIENT"]]), "observation_concept_id": "0",
                        "observation_date": d(r["DATE"]), "observation_datetime": dt(r["DATE"]),
                        "observation_type_concept_id": "32817",
                        "value_as_number": r["VALUE"] if r["TYPE"] == "numeric" else "",
                        "value_as_string": r["VALUE"] if r["TYPE"] != "numeric" else "",
                        "visit_occurrence_id": str(vid.get(r["ENCOUNTER"], "")),
                        "observation_source_value": r["CODE"], "observation_source_concept_id": "0",
                        "unit_source_value": r.get("UNITS", ""), "value_source_value": r["VALUE"],
                        "obs_event_field_concept_id": "0"})

    cdm_source = [{"cdm_source_name": a.source_name, "cdm_source_abbreviation": "SYNTHEA_TEST", "cdm_holder": "RDDC test",
                   "source_description": "Synthea CSV converted by scripts/synthea_to_omop.py (structure only)",
                   "cdm_etl_reference": "https://github.com/rare-disease-data-commons/rddc-sidecar/scripts/synthea_to_omop.py",
                   "source_release_date": date.today().isoformat(), "cdm_release_date": date.today().isoformat(),
                   "cdm_version": "v5.4", "cdm_version_concept_id": "756265", "vocabulary_version": a.vocab_version}]

    for t, rows in (("person", person), ("observation_period", obs_period), ("visit_occurrence", visit),
                    ("condition_occurrence", cond), ("drug_exposure", drug), ("procedure_occurrence", proc),
                    ("device_exposure", dev), ("measurement", meas), ("observation", obs), ("death", death),
                    ("location", location), ("care_site", care_site), ("provider", provider), ("cdm_source", cdm_source)):
        write(out, t, rows)
        print(f"{t}: {len(rows)} rows")


if __name__ == "__main__":
    main()
