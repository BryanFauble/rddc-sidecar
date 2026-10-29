//! Parquet: column names and row count from the footer, read with a minimal
//! Thrift compact-protocol decoder (only `FileMetaData.schema` and
//! `num_rows`). The file is streamed once; only its tail is kept.

use std::collections::VecDeque;
use std::io::{self, BufRead};

use super::{media, DetectOptions, Detection};
use crate::model::{FileClass, Modality, Origin};
use crate::omop_cdm;

/// Largest footer read.
const FOOTER_LIMIT: usize = 16 * 1024 * 1024;

pub(super) fn detect(stem: &str, r: &mut dyn BufRead, _opts: &DetectOptions) -> io::Result<Detection> {
    let tail = read_tail(r, FOOTER_LIMIT + 8)?;
    let meta = footer(&tail);
    let columns = meta.as_ref().map(|m| m.columns.clone()).unwrap_or_default();
    let mut det = match omop_cdm::match_table(&columns, stem) {
        Some(m) => {
            let mut d = Detection::new(FileClass::OmopTableFile, media::PARQUET, Modality::ClinicalOmop);
            d.cdm_table = Some(m.table.to_string());
            d.cdm_version_hint = m.version_hint;
            if !m.name_matched {
                d.origin("/cdmTable", Origin::Detected, "omop.header_match", Some((m.overlap * 100.0).round() / 100.0));
            }
            d
        }
        None => {
            let mut d = Detection::new(FileClass::TabularFile, media::PARQUET, Modality::ClinicalTabular);
            d.table_name = Some(stem.to_string());
            d.origin("/tableName", Origin::Detected, "file_stem", Some(0.9));
            d
        }
    };
    if meta.is_none() {
        det.notes.push("Parquet footer could not be read; columns unknown".into());
    }
    det.record_count = meta.as_ref().and_then(|m| m.num_rows);
    det.columns = columns;
    Ok(det)
}

fn read_tail(r: &mut dyn BufRead, keep: usize) -> io::Result<Vec<u8>> {
    let mut tail: VecDeque<u8> = VecDeque::new();
    loop {
        let buf = r.fill_buf()?;
        if buf.is_empty() {
            break;
        }
        tail.extend(buf.iter());
        let n = buf.len();
        r.consume(n);
        if tail.len() > keep {
            tail.drain(..tail.len() - keep);
        }
    }
    Ok(tail.into())
}

#[derive(Debug, Default)]
struct Meta {
    columns: Vec<String>,
    num_rows: Option<u64>,
}

fn footer(tail: &[u8]) -> Option<Meta> {
    let n = tail.len();
    if n < 8 || &tail[n - 4..] != b"PAR1" {
        return None;
    }
    let len = u32::from_le_bytes(tail[n - 8..n - 4].try_into().ok()?) as usize;
    let start = (n - 8).checked_sub(len)?;
    let mut c = Compact { buf: &tail[start..n - 8], pos: 0 };
    let mut meta = Meta::default();
    let mut elements: Vec<(String, i32)> = Vec::new();
    c.read_struct(&mut |c, id, ty| {
        match (id, ty) {
            (2, LIST) => {
                let (size, et) = c.list_header()?;
                for _ in 0..size {
                    if et != STRUCT {
                        c.skip(et)?;
                        continue;
                    }
                    let (mut name, mut children) = (String::new(), 0i32);
                    c.read_struct(&mut |c, id, ty| {
                        match (id, ty) {
                            (4, BINARY) => name = String::from_utf8_lossy(c.binary()?).into_owned(),
                            (5, I32) => children = c.varint_i64()? as i32,
                            _ => c.skip(ty)?,
                        }
                        Some(())
                    })?;
                    elements.push((name, children));
                }
            }
            (3, I64) => meta.num_rows = u64::try_from(c.varint_i64()?).ok(),
            _ => c.skip(ty)?,
        }
        Some(())
    })?;
    // Top-level fields are the root's children; skip nested subtrees.
    fn subtree(el: &[(String, i32)], i: usize) -> usize {
        let mut next = i + 1;
        for _ in 0..el.get(i).map_or(0, |e| e.1.max(0)) {
            next = subtree(el, next);
        }
        next
    }
    let root_children = elements.first()?.1.max(0);
    let mut i = 1;
    for _ in 0..root_children {
        if let Some((name, _)) = elements.get(i) {
            meta.columns.push(name.clone());
        }
        i = subtree(&elements, i);
    }
    Some(meta)
}

const BOOL_TRUE: u8 = 1;
const BOOL_FALSE: u8 = 2;
const BYTE: u8 = 3;
const I16: u8 = 4;
const I32: u8 = 5;
const I64: u8 = 6;
const DOUBLE: u8 = 7;
const BINARY: u8 = 8;
const LIST: u8 = 9;
const SET: u8 = 10;
const MAP: u8 = 11;
const STRUCT: u8 = 12;

struct Compact<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Compact<'a> {
    fn byte(&mut self) -> Option<u8> {
        let b = *self.buf.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }
    fn varint(&mut self) -> Option<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            v |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Some(v);
            }
        }
        None
    }
    fn varint_i64(&mut self) -> Option<i64> {
        let v = self.varint()?;
        Some((v >> 1) as i64 ^ -((v & 1) as i64))
    }
    fn binary(&mut self) -> Option<&'a [u8]> {
        let len = usize::try_from(self.varint()?).ok()?;
        let s = self.buf.get(self.pos..self.pos.checked_add(len)?)?;
        self.pos += len;
        Some(s)
    }
    fn list_header(&mut self) -> Option<(usize, u8)> {
        let h = self.byte()?;
        let size = if h >> 4 == 15 { usize::try_from(self.varint()?).ok()? } else { usize::from(h >> 4) };
        Some((size, h & 0x0f))
    }
    fn read_struct(&mut self, f: &mut dyn FnMut(&mut Self, i16, u8) -> Option<()>) -> Option<()> {
        let mut last: i16 = 0;
        loop {
            let h = self.byte()?;
            if h == 0 {
                return Some(());
            }
            let ty = h & 0x0f;
            let delta = h >> 4;
            let id = if delta == 0 { self.varint_i64()? as i16 } else { last.checked_add(i16::from(delta))? };
            last = id;
            f(self, id, ty)?;
        }
    }
    fn skip(&mut self, ty: u8) -> Option<()> {
        match ty {
            BOOL_TRUE | BOOL_FALSE => {}
            BYTE => {
                self.byte()?;
            }
            I16 | I32 | I64 => {
                self.varint()?;
            }
            DOUBLE => self.pos = self.pos.checked_add(8).filter(|p| *p <= self.buf.len())?,
            BINARY => {
                self.binary()?;
            }
            LIST | SET => {
                let (size, et) = self.list_header()?;
                for _ in 0..size {
                    if et == BOOL_TRUE || et == BOOL_FALSE {
                        self.byte()?;
                    } else {
                        self.skip(et)?;
                    }
                }
            }
            MAP => {
                let size = self.varint()?;
                if size > 0 {
                    let kv = self.byte()?;
                    for _ in 0..size {
                        self.skip(kv >> 4)?;
                        self.skip(kv & 0x0f)?;
                    }
                }
            }
            STRUCT => self.read_struct(&mut |c, _, ty| c.skip(ty))?,
            _ => return None,
        }
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hand-encoded footer: schema [root(2 children), person_id, year_of_birth], num_rows 7.
    fn sample_footer() -> Vec<u8> {
        let mut m = vec![
            0x15, 0x02, // field 1 i32 version = 1
            0x19, 0x3c, // field 2 list, 3 structs
        ];
        // root: name "schema" (field 4 binary), num_children 2 (field 5 i32)
        m.extend([0x48, 6]);
        m.extend(b"schema");
        m.extend([0x15, 0x04, 0x00]);
        for name in ["person_id", "year_of_birth"] {
            m.extend([0x48, name.len() as u8]);
            m.extend(name.as_bytes());
            m.push(0x00);
        }
        m.extend([0x16, 0x0e]); // field 3 i64 num_rows = 7
        m.push(0x00);
        let mut file = b"PAR1".to_vec();
        file.extend(&m);
        file.extend((m.len() as u32).to_le_bytes());
        file.extend(b"PAR1");
        file
    }

    #[test]
    fn reads_columns_and_rows() {
        let meta = footer(&sample_footer()).unwrap();
        assert_eq!(meta.columns, vec!["person_id", "year_of_birth"]);
        assert_eq!(meta.num_rows, Some(7));
    }

    #[test]
    fn garbage_is_none() {
        assert!(footer(b"PAR1\xff\xff\xff\xffPAR1").is_none());
    }
}
