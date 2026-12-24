// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The arguments of a program that the menu starts.

use alloc::string::String;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

/// The bytes that all arguments can have, with a zero after each one.
pub const MAX_BYTES: usize = 0x1000 - 4;
/// The room that the original has for them when it makes the command line.
const LINE_SOURCE: usize = 0x400 - 4;
/// The longest command line.
const MAX_LINE: usize = 0x400 - 1;

/// Arguments, each followed by a zero.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Arguments {
    bytes: Vec<u8>,
    count: u32,
}

impl Arguments {
    pub fn push(&mut self, argument: &str) {
        self.push_bytes(argument.as_bytes());
    }

    fn push_bytes(&mut self, argument: &[u8]) {
        if self.bytes.len() + argument.len() + 1 >= MAX_BYTES {
            return;
        }
        self.count += 1;
        self.bytes.extend_from_slice(argument);
        self.bytes.push(0);
    }

    /// Adds a list of arguments as nxlink sends it, cut to the room that is left.
    pub fn extend_from_list(&mut self, list: &[u8]) {
        let list = &list[..list.len().min(MAX_BYTES - 1 - self.bytes.len())];
        let list = list.strip_suffix(&[0]).unwrap_or(list);
        if !list.is_empty() {
            for argument in list.split(|&byte| byte == 0) {
                self.count += 1;
                self.bytes.extend_from_slice(argument);
                self.bytes.push(0);
            }
        }
    }

    /// The room that is left for [`extend_from_list`](Self::extend_from_list).
    pub fn room(&self) -> usize {
        MAX_BYTES - 1 - self.bytes.len()
    }

    pub fn iter(&self) -> impl Iterator<Item = &[u8]> {
        self.bytes
            .split(|&byte| byte == 0)
            .take(self.count as usize)
    }

    /// The command line for the loader: every argument in quotes, as far as they fit.
    pub fn command_line(&self) -> String {
        let mut line = Vec::new();
        let mut left = LINE_SOURCE;
        for (index, argument) in self.iter().enumerate() {
            if left < 2 {
                break;
            }
            let length = argument.len().min(left - 1);
            if length + 3 > MAX_LINE - line.len() {
                break;
            }
            line.push(b'"');
            line.extend_from_slice(&argument[..length]);
            line.push(b'"');
            left -= (length + 1).min(left);
            if index + 1 < self.count as usize {
                line.push(b' ');
            }
        }
        String::from_utf8_lossy(&line).into_owned()
    }

    /// The command line, with the address of the computer that sent the program.
    pub fn command_line_from(&self, nxlink_host: Option<Ipv4Addr>) -> String {
        match nxlink_host {
            Some(host) => {
                let mut arguments = self.clone();
                let address = u32::from_le_bytes(host.octets());
                arguments.push(&alloc::format!("{address:08x}_NXLINK_"));
                arguments.command_line()
            }
            None => self.command_line(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn arguments(list: &[&str]) -> Arguments {
        let mut arguments = Arguments::default();
        for argument in list {
            arguments.push(argument);
        }
        arguments
    }

    #[test]
    fn command_lines() {
        let arguments = arguments(&["sdmc:/switch/a b.nro", "", "x"]);
        assert_eq!(
            arguments.command_line(),
            "\"sdmc:/switch/a b.nro\" \"\" \"x\""
        );
        assert_eq!(
            arguments.command_line_from(Some(Ipv4Addr::new(192, 168, 1, 2))),
            "\"sdmc:/switch/a b.nro\" \"\" \"x\" \"0201a8c0_NXLINK_\""
        );
    }

    #[test]
    fn long_command_lines_are_cut() {
        let long = "a".repeat(600);
        let line = arguments(&["p", &long, &long]).command_line();
        // The second long argument does not fit any more.
        assert_eq!(line, alloc::format!("\"p\" \"{long}\" "));
        let longest = arguments(&[&"b".repeat(2000)]).command_line();
        assert_eq!(longest.len(), LINE_SOURCE - 1 + 2);
    }

    #[test]
    fn lists_of_nxlink() {
        let mut list = arguments(&["p"]);
        list.extend_from_list(b"one\0\0two\0");
        let all: Vec<_> = list.iter().collect();
        assert_eq!(all, [&b"p"[..], b"one", b"", b"two"]);
        list.extend_from_list(b"cut");
        assert_eq!(list.iter().last(), Some(&b"cut"[..]));
    }
}
