// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Receives a program from `nxlink`.
//!
//! The computer sends the length of the file name, the name and the length of the file, and gets a
//! status. The file follows as a zlib stream in chunks, each behind its length. After a second
//! status the computer sends the length and the bytes of the arguments. All integers are little
//! endian.

use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

use miniz_oxide::inflate::stream::{InflateState, inflate};
use miniz_oxide::{DataFormat, MZFlush, MZStatus};

use crate::entry::{Entry, EntryType, Loader, ROOT_PATH, extension};
use crate::storage::{IoError, WriteFile};

/// Port on which the console waits for programs.
pub const SERVER_PORT: u16 = 28280;
/// Port on which the computer waits for answers and for the output of the program.
pub const CLIENT_PORT: u16 = 28771;
/// What a computer calls into the network to find consoles, and the answer.
pub const PING: &[u8] = b"nxboot";
pub const PONG: &[u8] = b"bootnx";

const CHUNK: usize = 16 * 1024;
const PATH_LENGTH: usize = 4096;

/// What the netloader tells the user after it failed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Failure(pub String);

impl Failure {
    pub fn new(what: &str, code: i32, text: &str) -> Self {
        Self(alloc::format!("{what}: err={code}\n {text}\n"))
    }
}

/// Why the netloader stops.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stop {
    /// The user gave up.
    Cancelled,
    Failed(Failure),
}

/// The connection to the computer.
pub trait Connection {
    /// Waits for bytes. Returns 0 when the computer closed the connection, and
    /// [`Stop::Cancelled`] when the user gives up.
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Stop>;

    fn send(&mut self, data: &[u8]) -> Result<(), Stop>;
}

/// What the screen shows of a transfer.
pub trait Progress {
    fn length(&mut self, bytes: u64);
    fn received(&mut self, bytes: u64);
}

/// The path of the file, which cannot leave the folder of the programs.
pub fn destination(name: &[u8]) -> String {
    let name = &name[..name.iter().position(|&b| b == 0).unwrap_or(name.len())];
    let name = String::from_utf8_lossy(name);
    let mut parts: Vec<&str> = Vec::new();
    let mut names = name.trim_start_matches('/').split('/').peekable();
    while let Some(part) = names.next() {
        if names.peek().is_none() {
            // A last part of dots would name a directory.
            if !matches!(part, "." | "..") {
                parts.push(part);
            }
        } else if part.starts_with("..") {
            parts.pop();
        } else if !part.starts_with('.') && !part.is_empty() {
            parts.push(part);
        }
    }
    alloc::format!("{ROOT_PATH}/{}", parts.join("/"))
}

fn failed(what: &str, code: i32, text: &str) -> Stop {
    Stop::Failed(Failure::new(what, code, text))
}

fn io_failed(what: &str, error: IoError) -> Stop {
    failed(what, error.code, error.text)
}

fn receive_all(connection: &mut dyn Connection, buffer: &mut [u8], what: &str) -> Result<(), Stop> {
    let mut filled = 0;
    while filled < buffer.len() {
        match connection.receive(&mut buffer[filled..])? {
            0 => return Err(failed(what, 0, "Connection closed")),
            count => filled += count,
        }
    }
    Ok(())
}

fn receive_int(connection: &mut dyn Connection, what: &str) -> Result<i32, Stop> {
    let mut bytes = [0; 4];
    receive_all(connection, &mut bytes, what)?;
    Ok(i32::from_le_bytes(bytes))
}

fn receive_file(
    connection: &mut dyn Connection,
    file: &mut dyn WriteFile,
    progress: &mut dyn Progress,
) -> Result<(), Stop> {
    let mut state = InflateState::new_boxed(DataFormat::Zlib);
    let mut chunk = vec![0; CHUNK];
    let mut out = vec![0; CHUNK];
    let mut total = 0;
    loop {
        let length = receive_int(connection, "Error getting chunk size")?;
        let Some(input) = usize::try_from(length)
            .ok()
            .and_then(|length| chunk.get_mut(..length))
        else {
            return Err(failed("Invalid chunk size", length, "Invalid argument"));
        };
        receive_all(connection, input, "remote closed socket.")?;
        let mut rest = &*input;
        loop {
            let result = inflate(&mut state, rest, &mut out, MZFlush::None);
            rest = &rest[result.bytes_consumed..];
            let written = &out[..result.bytes_written];
            // Needing more input is no error here.
            let done = match result.status {
                Ok(status) => status == MZStatus::StreamEnd,
                Err(miniz_oxide::MZError::Buf) => false,
                Err(_) => return Err(failed("inflate error", -3, "Invalid data")),
            };
            file.append(written)
                .map_err(|error| io_failed("file write error", error))?;
            total += written.len() as u64;
            progress.received(total);
            if done {
                return file
                    .finish()
                    .map_err(|error| io_failed("file write error", error));
            }
            if result.bytes_written < out.len() && rest.is_empty() {
                break;
            }
        }
    }
}

/// Talks to the computer until the file is there. Returns the entry to start.
pub fn receive(
    connection: &mut dyn Connection,
    loader: &Loader<'_>,
    progress: &mut dyn Progress,
) -> Result<Entry, Stop> {
    let length = receive_int(connection, "Error getting name length")?;
    let Some(length) = usize::try_from(length).ok().filter(|&n| n < PATH_LENGTH) else {
        return Err(failed("File-path length is too large", 0, "Success"));
    };
    let mut name = vec![0; length];
    receive_all(connection, &mut name, "Error getting file-path")?;
    let size = receive_int(connection, "Error getting file length")?;
    progress.length(u64::from(size.cast_unsigned()));
    let path = destination(&name);

    let mut entry = Entry {
        kind: EntryType::File,
        path: path.clone(),
        ..Entry::default()
    };
    // What cannot be taken is refused with a status before the file comes.
    let mut open = || {
        if extension(&path).eq_ignore_ascii_case(".nro") {
            entry.arguments.push(&path);
        } else {
            // Another file is for the program that is associated with it.
            let unknown = || {
                let what = "File-extension/filename not recognized";
                (-3, failed(what, 0, "Invalid argument"))
            };
            entry = loader
                .load(EntryType::Other, &path, "")
                .ok_or_else(unknown)?;
        }
        let size =
            u64::try_from(size).map_err(|_| (-2, failed("ftruncate", 22, "Invalid argument")))?;
        loader
            .storage
            .create(&path, size)
            .map_err(|error| (-1, io_failed("open", error)))
    };
    let mut file = match open() {
        Ok(file) => file,
        Err((status, stop)) => {
            connection.send(&i32::to_le_bytes(status))?;
            return Err(stop);
        }
    };
    connection.send(&0i32.to_le_bytes())?;

    let result = transfer(connection, &mut *file, &mut entry, progress);
    drop(file);
    if result.is_err() {
        loader.storage.remove(&path);
    }
    result.map(|()| entry)
}

fn transfer(
    connection: &mut dyn Connection,
    file: &mut dyn WriteFile,
    entry: &mut Entry,
    progress: &mut dyn Progress,
) -> Result<(), Stop> {
    receive_file(connection, file, progress)?;
    connection.send(&0i32.to_le_bytes())?;
    let length = receive_int(connection, "Error getting netloaded_cmdlen")?;
    let length = usize::try_from(length).map_or(0, |length| length.min(entry.arguments.room()));
    let mut list = vec![0; length];
    receive_all(connection, &mut list, "Error getting args")?;
    entry.arguments.extend_from_list(&list);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_stay_in_the_folder() {
        for (name, path) in [
            ("a.nro", "a.nro"),
            ("/dir/./a.nro", "dir/a.nro"),
            ("dir/../../../a.nro", "a.nro"),
            ("x/.hidden/..y/a.nro", "a.nro"),
            ("x/y/..", "x/y"),
            (".a.nro", ".a.nro"),
        ] {
            assert_eq!(
                destination(name.as_bytes()),
                alloc::format!("{ROOT_PATH}/{path}")
            );
        }
        assert_eq!(destination(b"a.nro\0b"), "sdmc:/switch/a.nro");
    }
}
