// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The files that the menu works with. Paths name a device, as in `sdmc:/switch`.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// The largest file that is read as a whole.
const MAX_FILE: u64 = 32 << 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    File,
    Directory,
}

/// Why a file could not be written, with the number and text that C programs have for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IoError {
    pub code: i32,
    pub text: &'static str,
}

pub trait ReadFile {
    fn size(&self) -> u64;

    /// Returns the number of bytes, which is only smaller than the buffer at the end.
    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> usize;

    /// Fills the whole buffer, or returns false.
    fn read_exact_at(&self, offset: u64, buffer: &mut [u8]) -> bool {
        self.read_at(offset, buffer) == buffer.len()
    }
}

pub trait WriteFile {
    /// Writes after what was written before.
    fn append(&mut self, data: &[u8]) -> Result<(), IoError>;

    /// Makes sure that everything is on the card.
    fn finish(&mut self) -> Result<(), IoError>;
}

pub trait Storage {
    fn kind(&self, path: &str) -> Option<Kind>;

    /// The names in a directory, in the order of the file system.
    fn read_dir(&self, path: &str) -> Option<Vec<(String, Kind)>>;

    fn open(&self, path: &str) -> Option<Box<dyn ReadFile>>;

    /// Creates or replaces a file and makes room for `size` bytes.
    fn create(&self, path: &str, size: u64) -> Result<Box<dyn WriteFile>, IoError>;

    fn remove(&self, path: &str);

    fn create_dir(&self, path: &str);

    fn is_file(&self, path: &str) -> bool {
        self.kind(path) == Some(Kind::File)
    }

    fn read(&self, path: &str) -> Option<Vec<u8>> {
        let file = self.open(path)?;
        read_part(&*file, 0, file.size())
    }

    fn read_text(&self, path: &str) -> Option<String> {
        Some(String::from_utf8_lossy(&self.read(path)?).into_owned())
    }

    fn write(&self, path: &str, data: &[u8]) -> Result<(), IoError> {
        let mut file = self.create(path, data.len() as u64)?;
        file.append(data)?;
        file.finish()
    }
}

/// Reads `size` bytes at `offset`, if the file has them and they are not too many.
pub fn read_part(file: &dyn ReadFile, offset: u64, size: u64) -> Option<Vec<u8>> {
    if size > MAX_FILE || offset.checked_add(size)? > file.size() {
        return None;
    }
    let mut data = vec![0; size as usize];
    file.read_exact_at(offset, &mut data).then_some(data)
}

/// The path of `target` seen from the directory `base`.
pub fn join(base: &str, target: &str) -> String {
    let full;
    let target = if target.contains(':') {
        target
    } else if target.starts_with('/') {
        let device = base.split_once(':').map_or("", |(device, _)| device);
        full = alloc::format!("{device}:{target}");
        &full
    } else {
        full = alloc::format!("{}/{target}", base.trim_end_matches('/'));
        &full
    };
    let (device, path) = target.split_once(':').unwrap_or(("", target));
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    alloc::format!("{device}:/{}", parts.join("/"))
}
