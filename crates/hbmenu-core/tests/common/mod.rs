// SPDX-License-Identifier: ISC

//! A memory card in a temporary folder.

use std::fs;
use std::io::Write as _;
use std::os::unix::fs::FileExt as _;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use hbmenu_core::storage::{IoError, Kind, ReadFile, Storage, WriteFile};

pub struct Card {
    pub root: PathBuf,
}

impl Card {
    pub fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let number = COUNT.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!("hbmenu-{}-{number}", std::process::id()));
        fs::create_dir(&root).expect("a new folder for the card");
        Self { root }
    }

    pub fn file(&self, path: &str) -> PathBuf {
        let path = path.strip_prefix("sdmc:/").expect("a path on the card");
        self.root.join(path)
    }

    pub fn put(&self, path: &str, data: &[u8]) {
        let path = self.file(path);
        fs::create_dir_all(path.parent().expect("a folder")).expect("folders");
        fs::write(path, data).expect("the file");
    }
}

impl Drop for Card {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}

fn error(_: std::io::Error) -> IoError {
    IoError {
        code: 5,
        text: "I/O error",
    }
}

struct File(fs::File);

impl ReadFile for File {
    fn size(&self) -> u64 {
        self.0.metadata().map_or(0, |data| data.len())
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> usize {
        let mut filled = 0;
        while filled < buffer.len() {
            match self
                .0
                .read_at(&mut buffer[filled..], offset + filled as u64)
            {
                Ok(0) | Err(_) => break,
                Ok(count) => filled += count,
            }
        }
        filled
    }
}

impl WriteFile for File {
    fn append(&mut self, data: &[u8]) -> Result<(), IoError> {
        self.0.write_all(data).map_err(error)
    }

    fn finish(&mut self) -> Result<(), IoError> {
        self.0.flush().map_err(error)
    }
}

impl Storage for &Card {
    fn kind(&self, path: &str) -> Option<Kind> {
        let data = fs::metadata(self.file(path)).ok()?;
        Some(if data.is_dir() {
            Kind::Directory
        } else {
            Kind::File
        })
    }

    fn read_dir(&self, path: &str) -> Option<Vec<(String, Kind)>> {
        let mut entries: Vec<_> = fs::read_dir(self.file(path))
            .ok()?
            .filter_map(|entry| {
                let entry = entry.ok()?;
                let kind = if entry.file_type().ok()?.is_dir() {
                    Kind::Directory
                } else {
                    Kind::File
                };
                Some((entry.file_name().into_string().ok()?, kind))
            })
            .collect();
        entries.sort_by(|a, b| a.0.cmp(&b.0));
        Some(entries)
    }

    fn open(&self, path: &str) -> Option<Box<dyn ReadFile>> {
        Some(Box::new(File(fs::File::open(self.file(path)).ok()?)))
    }

    fn create(&self, path: &str, _size: u64) -> Result<Box<dyn WriteFile>, IoError> {
        let path = self.file(path);
        Ok(Box::new(File(fs::File::create(path).map_err(error)?)))
    }

    fn remove(&self, path: &str) {
        let _ = fs::remove_file(self.file(path));
    }

    fn create_dir(&self, path: &str) {
        let _ = fs::create_dir(self.file(path));
    }
}

/// A program with control data and an icon.
pub fn program(name: &str, author: &str, version: &str) -> Vec<u8> {
    const NACP: usize = 0x4000;
    let icon = include_bytes!("../../../../icon.jpg");
    let code = 0x200;
    let mut data = vec![0; code];
    // The module header and the ABI revision.
    data[4..8].copy_from_slice(&0x100u32.to_le_bytes());
    data[0x134..0x138].copy_from_slice(b"LNY2");
    data[0x138..0x13c].copy_from_slice(&1u32.to_le_bytes());
    data[0x10..0x14].copy_from_slice(b"NRO0");
    data[0x18..0x1c].copy_from_slice(&(code as u32).to_le_bytes());

    let header = 0x38;
    let mut assets = vec![0; header];
    assets[..4].copy_from_slice(b"ASET");
    for (at, value) in [
        (8, header),
        (16, icon.len()),
        (24, header + icon.len()),
        (32, NACP),
    ] {
        assets[at..at + 8].copy_from_slice(&(value as u64).to_le_bytes());
    }
    let mut nacp = vec![0; NACP];
    nacp[..name.len()].copy_from_slice(name.as_bytes());
    nacp[0x200..0x200 + author.len()].copy_from_slice(author.as_bytes());
    nacp[0x3060..0x3060 + version.len()].copy_from_slice(version.as_bytes());
    [data, assets, icon.to_vec(), nacp].concat()
}
