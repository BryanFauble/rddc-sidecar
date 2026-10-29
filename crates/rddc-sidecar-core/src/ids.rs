//! Sidecar and file identifiers (spec 6.3).

use std::sync::OnceLock;

use uuid::Uuid;

/// `uuid5(NAMESPACE_URL, "https://w3id.org/rddc/sidecar")`, as in the Python
/// prototype, so the file IDs it minted stay stable.
pub fn namespace() -> Uuid {
    static NS: OnceLock<Uuid> = OnceLock::new();
    *NS.get_or_init(|| Uuid::new_v5(&Uuid::NAMESPACE_URL, b"https://w3id.org/rddc/sidecar"))
}

/// A new file's `@id`: UUIDv5 of `"{sourceId}/{batchId}/{contentUrl}#sha256:{sha256}"`.
pub fn file_urn(source_id: &str, batch_id: &str, content_url: &str, sha256: &str) -> String {
    let name = format!("{source_id}/{batch_id}/{content_url}#sha256:{sha256}");
    format!("urn:uuid:{}", Uuid::new_v5(&namespace(), name.as_bytes()))
}

/// A random v4 UUID URN, for sidecar `@id`s.
pub fn random_urn() -> String {
    format!("urn:uuid:{}", Uuid::new_v4())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_python_prototype() {
        // uuid.uuid5(uuid.uuid5(uuid.NAMESPACE_URL, "https://w3id.org/rddc/sidecar"),
        //            "src/b1/a.csv#sha256:00")
        assert_eq!(file_urn("src", "b1", "a.csv", "00"), "urn:uuid:41d34860-85e6-5f3a-87ce-b668610edae5");
    }
}
