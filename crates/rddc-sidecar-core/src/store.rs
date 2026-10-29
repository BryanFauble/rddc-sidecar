//! Read access to a batch. One local implementation; the trait is a seam for
//! tests (an in-memory store) and possible later reuse.

use std::io::Read;
use std::path::{Path, PathBuf};

use crate::error::{Error, Result};

/// One object of a batch: its key relative to the batch root, and size.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct ObjectMeta {
    pub key: String,
    pub size: u64,
}

pub(crate) trait BatchStore: Sync {
    /// Every object, in no particular order.
    fn list(&self) -> Result<Vec<ObjectMeta>>;
    fn open(&self, key: &str) -> Result<Box<dyn Read + Send>>;
}

/// A batch directory on local disk.
pub(crate) struct LocalDir {
    root: PathBuf,
    follow_symlinks: bool,
}

impl LocalDir {
    pub fn new(root: &Path, follow_symlinks: bool) -> Result<Self> {
        let root = root.canonicalize().map_err(|e| Error::io(root, e))?;
        if !root.is_dir() {
            return Err(Error::Usage(format!("{} is not a directory", root.display())));
        }
        Ok(LocalDir { root, follow_symlinks })
    }

    fn path(&self, key: &str) -> PathBuf {
        self.root.join(key)
    }
}

impl BatchStore for LocalDir {
    fn list(&self) -> Result<Vec<ObjectMeta>> {
        let mut out = Vec::new();
        let walker = walkdir::WalkDir::new(&self.root).follow_links(self.follow_symlinks).min_depth(1);
        for entry in walker {
            let entry = entry.map_err(|e| Error::Usage(format!("cannot list batch directory: {e}")))?;
            let ft = entry.file_type();
            if ft.is_dir() || ft.is_symlink() {
                // Unfollowed symlinks are skipped; followed ones resolve to their target type.
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            if self.follow_symlinks {
                // Stay confined to the batch directory.
                let real = entry.path().canonicalize().map_err(|e| Error::io(entry.path(), e))?;
                if !real.starts_with(&self.root) {
                    continue;
                }
            }
            let rel = entry.path().strip_prefix(&self.root).expect("walkdir yields paths under root");
            let Some(key) = rel_key(rel) else {
                return Err(Error::Usage(format!("file name is not valid UTF-8: {}", rel.display())));
            };
            let size = entry.metadata().map_err(|e| Error::Usage(format!("{key}: {e}")))?.len();
            out.push(ObjectMeta { key, size });
        }
        Ok(out)
    }

    fn open(&self, key: &str) -> Result<Box<dyn Read + Send>> {
        let p = self.path(key);
        let f = std::fs::File::open(&p).map_err(|e| Error::io(&p, e))?;
        Ok(Box::new(f))
    }
}

/// A path relative to the batch root as a forward-slash key.
fn rel_key(rel: &Path) -> Option<String> {
    let parts: Option<Vec<&str>> = rel.components().map(|c| c.as_os_str().to_str()).collect();
    Some(parts?.join("/"))
}

/// Whether a key is hidden: any segment starts with a dot.
pub fn is_hidden(key: &str) -> bool {
    key.split('/').any(|s| s.starts_with('.'))
}

#[cfg(test)]
pub(crate) mod mem {
    use super::*;
    use std::collections::BTreeMap;

    /// In-memory store for tests; `order` permutes the listing.
    pub struct MemStore {
        pub files: BTreeMap<String, Vec<u8>>,
        pub order: Vec<usize>,
    }

    impl MemStore {
        pub fn new(files: BTreeMap<String, Vec<u8>>) -> Self {
            let order = (0..files.len()).collect();
            MemStore { files, order }
        }
    }

    impl BatchStore for MemStore {
        fn list(&self) -> Result<Vec<ObjectMeta>> {
            let all: Vec<ObjectMeta> =
                self.files.iter().map(|(k, v)| ObjectMeta { key: k.clone(), size: v.len() as u64 }).collect();
            Ok(self.order.iter().map(|&i| all[i].clone()).collect())
        }
        fn open(&self, key: &str) -> Result<Box<dyn Read + Send>> {
            let data = self.files.get(key).ok_or_else(|| Error::Usage(format!("no such key {key}")))?.clone();
            Ok(Box::new(std::io::Cursor::new(data)))
        }
    }
}
