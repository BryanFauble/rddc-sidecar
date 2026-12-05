.PHONY: build release test lint golden croissant scale vendor fixtures

# Schema source: a tagged release of rddc-model. Never vendor from a branch.
# Local sibling checkout by default; set MODEL_URL to fetch release files over HTTPS
# (MODEL_URL/MODEL_REF/<path>, e.g. a raw.githubusercontent.com base URL).
MODEL_REPO ?= ../rddc-model
MODEL_REF  ?=
MODEL_URL  ?=
VENDOR_DIR  = crates/rddc-sidecar-core/schema
ARTIFACTS   = schema/generated/rddc_sidecar.schema.json \
              schema/generated/rddc_source_descriptor.schema.json \
              schema/generated/rddc_sidecar.context.jsonld \
              schema/data.yaml
EXAMPLES    = ccda_document_set deposit_fhir_omop source_descriptor withdraw
CROISSANT_PY ?= uv run --no-project --with 'mlcroissant>=1.1,<1.2' python

build:
	cargo build

release:
	cargo build --release

test:
	cargo test --all

lint:
	cargo fmt --all --check
	cargo clippy --all-targets -- -D warnings

# Regenerate fixtures/golden/ after an intended output change; review the diff.
golden:
	UPDATE_GOLDEN=1 cargo test -p rddc-sidecar-core --test golden

# Cross-check goldens and vendored examples with mlcroissant (CI runs this).
croissant:
	$(CROISSANT_PY) -I scripts/check_croissant.py fixtures/golden/*.json \
		$(filter-out %source_descriptor.json,$(wildcard $(VENDOR_DIR)/examples/*.json))

scale: release
	scripts/scale.sh 120000

fixtures:
	scripts/make_fixtures.sh

vendor:
ifeq ($(MODEL_REF),)
	$(error set MODEL_REF to an rddc-model tag, e.g. make vendor MODEL_REF=v0.1.0)
endif
ifeq ($(MODEL_URL),)
	@git -C $(MODEL_REPO) rev-parse -q --verify "refs/tags/$(MODEL_REF)" >/dev/null || \
		{ echo "$(MODEL_REF) is not a tag of $(MODEL_REPO)"; exit 1; }
	@for f in $(ARTIFACTS); do git -C $(MODEL_REPO) show $(MODEL_REF):$$f > $(VENDOR_DIR)/$$(basename $$f) || exit 1; done
	@for e in $(EXAMPLES); do git -C $(MODEL_REPO) show $(MODEL_REF):examples/$$e.json > $(VENDOR_DIR)/examples/$$e.json || exit 1; done
else
	@for f in $(ARTIFACTS); do curl -fsSL $(MODEL_URL)/$(MODEL_REF)/$$f -o $(VENDOR_DIR)/$$(basename $$f) || exit 1; done
	@for e in $(EXAMPLES); do curl -fsSL $(MODEL_URL)/$(MODEL_REF)/examples/$$e.json -o $(VENDOR_DIR)/examples/$$e.json || exit 1; done
endif
	@echo $(MODEL_REF) > $(VENDOR_DIR)/MODEL_REF
	@echo "vendored rddc-model $(MODEL_REF); bump the tool version, run make golden and review"
