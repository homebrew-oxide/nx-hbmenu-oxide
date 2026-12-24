// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The places that a theme can be packed in: a directory, a ZIP file or a RomFS image.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

use nx_format::romfs::{RomFs, Source};

use crate::storage::{Kind, ReadFile, Storage, read_part};

/// The largest file of a theme after unpacking.
const MAX_UNPACKED: usize = 32 << 20;

struct Image(Box<dyn ReadFile>);

impl Source for Image {
    type Error = ();

    fn read(&self, offset: u64, buffer: &mut [u8]) -> Result<usize, ()> {
        Ok(self.0.read_at(offset, buffer))
    }
}

enum Inner<'a> {
    Directory(&'a dyn Storage, String),
    Zip(Box<dyn ReadFile>, Vec<ZipEntry>),
    RomFs(RomFs<Image>),
}

pub struct Archive<'a>(Inner<'a>);

struct ZipEntry {
    name: Vec<u8>,
    method: u16,
    packed: u32,
    size: u32,
    header: u32,
}

fn u16_at(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

/// The list of files at the end of a ZIP file.
fn zip_entries(file: &dyn ReadFile) -> Option<Vec<ZipEntry>> {
    // The end record has 22 bytes and a comment of up to 65535.
    let tail = file.size().min(22 + 0xffff);
    let data = read_part(file, file.size() - tail, tail)?;
    let end = (0..=data.len().checked_sub(22)?)
        .rev()
        .find(|&at| data[at..].starts_with(b"PK\x05\x06"))?;
    let count = u16_at(&data, end + 10)?;
    let size = u32_at(&data, end + 12)?;
    let offset = u32_at(&data, end + 16)?;
    let directory = read_part(file, offset.into(), size.into())?;
    let mut entries = Vec::new();
    let mut at = 0;
    for _ in 0..count {
        if !directory.get(at..)?.starts_with(b"PK\x01\x02") {
            return None;
        }
        let name_length = usize::from(u16_at(&directory, at + 28)?);
        let extra = usize::from(u16_at(&directory, at + 30)?);
        let comment = usize::from(u16_at(&directory, at + 32)?);
        entries.push(ZipEntry {
            name: directory.get(at + 46..at + 46 + name_length)?.to_vec(),
            method: u16_at(&directory, at + 10)?,
            packed: u32_at(&directory, at + 20)?,
            size: u32_at(&directory, at + 24)?,
            header: u32_at(&directory, at + 42)?,
        });
        at += 46 + name_length + extra + comment;
    }
    Some(entries)
}

fn unpack(file: &dyn ReadFile, entry: &ZipEntry) -> Option<Vec<u8>> {
    if entry.size as usize > MAX_UNPACKED {
        return None;
    }
    let header = read_part(file, entry.header.into(), 30)?;
    if !header.starts_with(b"PK\x03\x04") {
        return None;
    }
    let skip = 30 + u64::from(u16_at(&header, 26)?) + u64::from(u16_at(&header, 28)?);
    let packed = read_part(file, u64::from(entry.header) + skip, entry.packed.into())?;
    let data = match entry.method {
        0 => packed,
        8 => {
            miniz_oxide::inflate::decompress_to_vec_with_limit(&packed, entry.size as usize).ok()?
        }
        _ => return None,
    };
    (data.len() == entry.size as usize).then_some(data)
}

impl<'a> Archive<'a> {
    /// Opens a theme that is not a plain configuration file.
    pub fn open(storage: &'a dyn Storage, path: &str) -> Option<Self> {
        if storage.kind(path)? == Kind::Directory {
            return Some(Self(Inner::Directory(storage, path.into())));
        }
        let file = storage.open(path)?;
        if path.to_ascii_lowercase().ends_with(".romfs") {
            return Some(Self(Inner::RomFs(RomFs::new(Image(file), 0).ok()?)));
        }
        let entries = zip_entries(&*file)?;
        Some(Self(Inner::Zip(file, entries)))
    }

    /// Reads a file. The name cannot leave the archive.
    pub fn read(&self, name: &str) -> Option<Vec<u8>> {
        let parts: Vec<&str> = name.split('/').filter(|part| !part.is_empty()).collect();
        if parts.is_empty() || parts.iter().any(|&part| part == "." || part == "..") {
            return None;
        }
        let name = parts.join("/");
        match &self.0 {
            Inner::Directory(storage, path) => {
                storage.read(&alloc::format!("{}/{name}", path.trim_end_matches('/')))
            }
            Inner::Zip(file, entries) => {
                let entry = entries.iter().find(|entry| entry.name == name.as_bytes())?;
                unpack(&**file, entry)
            }
            Inner::RomFs(image) => {
                let file = image.open(&alloc::format!("/{name}")).ok()?;
                if file.size() > MAX_UNPACKED as u64 {
                    return None;
                }
                let mut data = alloc::vec![0; file.size() as usize];
                let read = file.read_at(0, &mut data).ok()?;
                (read == data.len()).then_some(data)
            }
        }
    }
}
