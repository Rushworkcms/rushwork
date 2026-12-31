//! Writes a ZIP while it is read, without packing anything smaller: pictures and videos are that already.

use std::collections::BTreeSet;

use crc32fast::Hasher;

/// Without ZIP64, neither the sum nor one file may reach 4 GB.
pub const MOST_BYTES: i64 = 2 * 1024 * 1024 * 1024;

struct Written {
    name: String,
    at: u32,
    sum: u32,
    bytes: u32,
}

#[derive(Default)]
pub struct Zip {
    files: Vec<Written>,
    names: BTreeSet<String>,
    at: u32,
    sum: Hasher,
    bytes: u32,
}

/// The files became larger than they were said to be.
#[derive(Debug)]
pub struct TooLarge;

impl Zip {
    /// A second file with the same name gets a number.
    fn free(&mut self, name: &str) -> String {
        let (start, end) = match name.rsplit_once('.') {
            Some((start, end)) => (start, format!(".{end}")),
            None => (name, String::new()),
        };
        let mut free = name.to_owned();
        let mut number = 2;
        while !self.names.insert(free.to_lowercase()) {
            free = format!("{start} ({number}){end}");
            number += 1;
        }
        free
    }

    fn step(&mut self, bytes: usize) -> Result<(), TooLarge> {
        let bytes = u32::try_from(bytes).map_err(|_| TooLarge)?;
        self.at = self.at.checked_add(bytes).ok_or(TooLarge)?;
        Ok(())
    }

    fn head(mark: &[u8], made_by: Option<u16>, name: &str, facts: [u32; 3]) -> Vec<u8> {
        let mut bytes = mark.to_vec();
        for number in made_by
            .into_iter()
            // Version 2.0, the sizes stand behind the file, the name is UTF-8, not packed, 1 January 1980.
            .chain([20, 1 << 3 | 1 << 11, 0, 0, 0x21])
        {
            bytes.extend(number.to_le_bytes());
        }
        for number in facts {
            bytes.extend(number.to_le_bytes());
        }
        let length = u16::try_from(name.len()).unwrap_or(u16::MAX);
        bytes.extend(length.to_le_bytes());
        bytes.extend([0, 0]);
        bytes
    }

    pub fn start(&mut self, name: &str) -> Result<Vec<u8>, TooLarge> {
        let name = self.free(name);
        let mut bytes = Self::head(b"PK\x03\x04", None, &name, [0; 3]);
        bytes.extend_from_slice(name.as_bytes());
        self.files.push(Written {
            name,
            at: self.at,
            sum: 0,
            bytes: 0,
        });
        (self.sum, self.bytes) = (Hasher::new(), 0);
        self.step(bytes.len())?;
        Ok(bytes)
    }

    /// Call it for every piece that is sent on.
    pub fn add(&mut self, piece: &[u8]) -> Result<(), TooLarge> {
        self.sum.update(piece);
        let before = self.at;
        self.step(piece.len())?;
        self.bytes += self.at - before;
        Ok(())
    }

    pub fn end(&mut self) -> Result<Vec<u8>, TooLarge> {
        let sum = std::mem::take(&mut self.sum).finalize();
        let mut bytes = b"PK\x07\x08".to_vec();
        for number in [sum, self.bytes, self.bytes] {
            bytes.extend(number.to_le_bytes());
        }
        if let Some(file) = self.files.last_mut() {
            (file.sum, file.bytes) = (sum, self.bytes);
        }
        self.step(bytes.len())?;
        Ok(bytes)
    }

    /// The list of files, which stands at the end.
    pub fn finish(mut self) -> Result<Vec<u8>, TooLarge> {
        let start = self.at;
        let mut bytes = Vec::new();
        for file in &self.files {
            let facts = [file.sum, file.bytes, file.bytes];
            bytes.extend(Self::head(b"PK\x01\x02", Some(20), &file.name, facts));
            // No comment, the first disk, and nothing special about the file.
            bytes.extend([0; 10]);
            bytes.extend(file.at.to_le_bytes());
            bytes.extend_from_slice(file.name.as_bytes());
        }
        self.step(bytes.len())?;
        let list = self.at - start;
        let count = u16::try_from(self.files.len()).map_err(|_| TooLarge)?;
        bytes.extend_from_slice(b"PK\x05\x06\0\0\0\0");
        bytes.extend([count.to_le_bytes(), count.to_le_bytes()].concat());
        bytes.extend(list.to_le_bytes());
        bytes.extend(start.to_le_bytes());
        bytes.extend([0, 0]);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::modules::media::archive;

    fn pack(files: &[(&str, &[u8])]) -> Vec<u8> {
        let (mut zip, mut bytes) = (Zip::default(), Vec::new());
        for (name, content) in files {
            bytes.extend(zip.start(name).unwrap());
            for piece in content.chunks(3) {
                zip.add(piece).unwrap();
                bytes.extend_from_slice(piece);
            }
            bytes.extend(zip.end().unwrap());
        }
        bytes.extend(zip.finish().unwrap());
        bytes
    }

    #[test]
    fn our_own_check_accepts_it_and_no_name_comes_twice() {
        let bytes = pack(&[("a.txt", b"first"), ("A.txt", b"second one"), ("b", b"")]);
        let total = bytes.len() as u64;
        let list = archive::find(&bytes, total).unwrap();
        let from = list.from as usize;
        let names = &bytes[from..from + list.bytes as usize];
        assert_eq!(archive::check(names, list, "zip"), Ok(()));
        let text = String::from_utf8_lossy(names);
        assert!(text.contains("a.txt") && text.contains("A (2).txt"));
    }

    /// Needs `unzip`, which compares every checksum.
    #[test]
    #[ignore = "needs unzip"]
    fn another_program_can_open_it() {
        let place = std::env::temp_dir().join(format!("{}.zip", uuid::Uuid::now_v7()));
        std::fs::write(&place, pack(&[("Größe.txt", b"hello"), ("b.txt", b"")])).unwrap();
        let tested = std::process::Command::new("unzip")
            .arg("-t")
            .arg(&place)
            .output()
            .unwrap();
        std::fs::remove_file(&place).unwrap();
        assert!(tested.status.success(), "{tested:?}");
    }
}
