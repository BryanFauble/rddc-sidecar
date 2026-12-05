//! Reading file content once: hashing the stored bytes while detectors read
//! the (decompressed) content.

use std::io::{self, BufRead, BufReader, Read};
use std::sync::{Arc, Mutex};

use md5::Md5;
use sha2::{Digest, Sha256};

use crate::model::Compression;

/// Head size used for sniffing (spec section 5).
pub const HEAD_BYTES: usize = 1024 * 1024;
/// Upper bound on decompressed bytes read while sniffing a compressed head.
pub const SNIFF_DECOMPRESSED_LIMIT: u64 = 64 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Digests {
    pub sha256: String,
    pub md5: String,
    pub size: u64,
}

#[derive(Default)]
struct HashState {
    sha256: Sha256,
    md5: Md5,
    size: u64,
}

/// A reader that hashes every byte read from the stored object.
pub struct HashingReader<R> {
    inner: R,
    state: Option<Arc<Mutex<HashState>>>,
}

/// Handle to finish hashing after the content has been consumed.
pub struct HashHandle {
    state: Option<Arc<Mutex<HashState>>>,
}

impl<R: Read> HashingReader<R> {
    pub fn new(inner: R, hash: bool) -> (Self, HashHandle) {
        let state = hash.then(|| Arc::new(Mutex::new(HashState::default())));
        (HashingReader { inner, state: state.clone() }, HashHandle { state })
    }
}

impl<R: Read> Read for HashingReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        if let Some(s) = &self.state {
            let mut s = s.lock().expect("hash state lock");
            s.sha256.update(&buf[..n]);
            s.md5.update(&buf[..n]);
            s.size += n as u64;
        }
        Ok(n)
    }
}

impl HashHandle {
    pub fn finish(self) -> Option<Digests> {
        let state = self.state?;
        let s = Arc::try_unwrap(state).ok()?.into_inner().ok()?;
        Some(Digests { sha256: hex(&s.sha256.finalize()), md5: hex(&s.md5.finalize()), size: s.size })
    }
}

pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes.iter().fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
        let _ = write!(s, "{b:02x}");
        s
    })
}

/// Compression from the magic number at the start of the stored bytes.
pub fn compression_from_magic(head: &[u8]) -> Option<Compression> {
    if head.starts_with(&[0x1f, 0x8b]) {
        // BGZF: gzip with FEXTRA set and a `BC` subfield first (SAM spec 4.1).
        let bgzf = head.len() >= 14 && head[3] & 0x04 != 0 && &head[12..14] == b"BC";
        Some(if bgzf { Compression::Bgzf } else { Compression::Gzip })
    } else if head.starts_with(b"BZh") && head.len() > 3 && head[3].is_ascii_digit() {
        Some(Compression::Bzip2)
    } else if head.starts_with(&[0xfd, b'7', b'z', b'X', b'Z', 0x00]) {
        Some(Compression::Xz)
    } else if head.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) {
        Some(Compression::Zstd)
    } else {
        None
    }
}

/// Wrap a stored stream in the matching decompressor.
pub fn decompress<'a>(r: impl Read + Send + 'a, c: Option<Compression>) -> io::Result<Box<dyn Read + Send + 'a>> {
    Ok(match c {
        None => Box::new(r),
        Some(Compression::Gzip | Compression::Bgzf) => Box::new(flate2::read::MultiGzDecoder::new(r)),
        Some(Compression::Bzip2) => Box::new(bzip2::read::MultiBzDecoder::new(r)),
        Some(Compression::Xz) => Box::new(liblzma::read::XzDecoder::new_multi_decoder(r)),
        Some(Compression::Zstd) => Box::new(zstd::stream::read::Decoder::new(r)?),
    })
}

/// An opened object: the stored-bytes magic, and a buffered reader over the
/// decompressed content. Every byte of the stored object passes through the
/// hasher when hashing is on.
pub struct Opened<'a> {
    pub compression: Option<Compression>,
    pub reader: BufReader<Box<dyn Read + Send + 'a>>,
    stored: Option<Box<dyn FnOnce() -> io::Result<()> + 'a>>,
}

/// Open a stored stream: hash it, detect compression, decompress.
pub fn open<'a>(raw: Box<dyn Read + Send + 'a>, hash: bool) -> io::Result<(Opened<'a>, HashHandle)> {
    let (hr, handle) = HashingReader::new(raw, hash);
    let mut buffered = BufReader::with_capacity(256 * 1024, hr);
    let head = buffered.fill_buf()?;
    let compression = compression_from_magic(head);
    // Hashing sits below every buffer, so each stored byte is hashed once when
    // first read. Detectors may stop early; the shared handle lets `finish`
    // drain the rest of the stored stream so the digests cover every byte.
    let shared = Arc::new(Mutex::new(buffered));
    let content = decompress(SharedReader(shared.clone()), compression)?;
    let drain = move || -> io::Result<()> {
        let mut r = shared.lock().expect("reader lock");
        io::copy(&mut *r, &mut io::sink())?;
        Ok(())
    };
    Ok((
        Opened { compression, reader: BufReader::with_capacity(256 * 1024, content), stored: Some(Box::new(drain)) },
        handle,
    ))
}

impl Opened<'_> {
    /// Read the stored stream to its end so the digests cover every byte.
    pub fn finish(mut self) -> io::Result<()> {
        // Drop the decompressor first; it holds a clone of the shared reader.
        let drain = self.stored.take().expect("finish called once");
        drop(self.reader);
        drain()
    }
}

struct SharedReader<R>(Arc<Mutex<R>>);

impl<R: BufRead> Read for SharedReader<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.lock().expect("reader lock").read(buf)
    }
}

/// Read up to `limit` bytes.
pub fn read_head(r: &mut (impl BufRead + ?Sized), limit: usize) -> io::Result<Vec<u8>> {
    let mut v = Vec::with_capacity(limit.min(64 * 1024));
    r.take(limit as u64).read_to_end(&mut v)?;
    Ok(v)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bgzf_is_told_from_plain_gzip() {
        // A BGZF block header: gzip, FLG.FEXTRA, XLEN 6, subfield `BC`.
        let bgzf = [0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 0, 0xff, 6, 0, b'B', b'C', 2, 0];
        assert_eq!(compression_from_magic(&bgzf), Some(Compression::Bgzf));
        let gzip = [0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 0, 0, 0, 0];
        assert_eq!(compression_from_magic(&gzip), Some(Compression::Gzip));
    }
}
