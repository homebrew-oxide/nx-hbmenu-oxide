// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The files of the console.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::cell::RefCell;

use hbmenu_core::storage::{IoError, Kind, ReadFile, Storage, WriteFile};
use nx::Horizon;
use nx::fs::{self, ErrorKind, SeekFrom};

type File = fs::File<Horizon>;

#[derive(Clone, Copy)]
pub struct Card;

fn io_error(error: &fs::Error) -> IoError {
    let (code, text) = match error.kind() {
        ErrorKind::NotFound => (2, "No such file or directory"),
        _ => (5, "I/O error"),
    };
    IoError { code, text }
}

struct Source {
    file: RefCell<File>,
    size: u64,
}

impl ReadFile for Source {
    fn size(&self) -> u64 {
        self.size
    }

    fn read_at(&self, offset: u64, buffer: &mut [u8]) -> usize {
        let mut file = self.file.borrow_mut();
        if file.seek(SeekFrom::Start(offset)).is_err() {
            return 0;
        }
        let mut filled = 0;
        while filled < buffer.len() {
            match file.read(&mut buffer[filled..]) {
                Ok(0) | Err(_) => break,
                Ok(count) => filled += count,
            }
        }
        filled
    }
}

struct Target(File);

impl WriteFile for Target {
    fn append(&mut self, data: &[u8]) -> Result<(), IoError> {
        self.0.write_all(data).map_err(|error| io_error(&error))
    }

    fn finish(&mut self) -> Result<(), IoError> {
        self.0.sync_all().map_err(|error| io_error(&error))
    }
}

impl Storage for Card {
    fn kind(&self, path: &str) -> Option<Kind> {
        let data = fs::metadata(path).ok()?;
        Some(if data.is_dir() {
            Kind::Directory
        } else {
            Kind::File
        })
    }

    fn read_dir(&self, path: &str) -> Option<Vec<(String, Kind)>> {
        let entries = fs::read_dir(path).ok()?.map_while(Result::ok);
        let kind = |entry: &fs::DirEntry| match entry.kind {
            fs::EntryKind::Directory => Kind::Directory,
            fs::EntryKind::File => Kind::File,
        };
        Some(entries.map(|e| (e.name.clone(), kind(&e))).collect())
    }

    fn open(&self, path: &str) -> Option<Box<dyn ReadFile>> {
        let file = File::open(path).ok()?;
        let size = file.metadata().ok()?.size;
        Some(Box::new(Source {
            file: RefCell::new(file),
            size,
        }))
    }

    fn create(&self, path: &str, size: u64) -> Result<Box<dyn WriteFile>, IoError> {
        let file = File::create(path).map_err(|error| io_error(&error))?;
        // Fails here, and not after the transfer, when the card is full.
        file.set_len(size).map_err(|_| IoError {
            code: 28,
            text: "No space left on device",
        })?;
        Ok(Box::new(Target(file)))
    }

    fn remove(&self, path: &str) {
        let _ = fs::remove_file(path);
    }

    fn create_dir(&self, path: &str) {
        let _ = fs::create_dir(path);
    }
}
