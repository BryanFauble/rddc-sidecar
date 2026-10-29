//! Validation of arbitrary bytes as a sidecar must not panic.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rddc_sidecar_core::validate::{validate_document, ValidateOptions};

fuzz_target!(|data: &[u8]| {
    let _ = validate_document(data, "fuzz", &ValidateOptions::default());
});
