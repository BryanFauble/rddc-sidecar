//! Every detector, reached through the dispatcher, on arbitrary content under
//! names that select each format.
#![no_main]

use libfuzzer_sys::fuzz_target;
use rddc_sidecar_core::detect::{detect, DetectOptions};

const KEYS: &[&str] = &[
    "a.json", "a.ndjson", "a.ndjson.gz", "a.xml", "a.csv", "a.tsv", "person.csv", "a.parquet", "a.vcf", "a.bam",
    "a_R1.fastq", "a.bam.bai", "a.txt", "a.bin",
];

fuzz_target!(|data: &[u8]| {
    let opts = DetectOptions { hash: true, table_stems: ["patient".to_string()].into(), ..Default::default() };
    for key in KEYS {
        let _ = detect(key, Box::new(std::io::Cursor::new(data.to_vec())), &opts);
    }
});
