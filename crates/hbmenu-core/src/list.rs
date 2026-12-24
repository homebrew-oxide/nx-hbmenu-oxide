// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The entries of one directory and where the screen is in them.

use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Ordering;

use crate::entry::{Association, Entry, EntryType, Loader, extension};
use crate::lang::Text;
use crate::storage::{Kind, join};

#[derive(Default)]
pub struct List {
    pub entries: Vec<Entry>,
    /// The selected entry. Swiping can leave it one past the end.
    pub current: usize,
    pub x: i32,
    pub slide_speed: i32,
    pub path: String,
}

/// Starred entries first, then folders, then by name without case.
fn order(a: &Entry, b: &Entry) -> Ordering {
    let folded = |c: u8| c.to_ascii_lowercase();
    b.starred
        .cmp(&a.starred)
        .then_with(|| (b.kind == EntryType::Folder).cmp(&(a.kind == EntryType::Folder)))
        .then_with(|| a.name.bytes().map(folded).cmp(b.name.bytes().map(folded)))
}

impl List {
    pub fn selected(&self) -> Option<&Entry> {
        self.entries.get(self.current)
    }

    pub fn sort(&mut self) {
        self.entries.sort_by(order);
    }

    fn read(
        loader: &Loader<'_>,
        path: String,
        kind_of: impl Fn(&str, Kind) -> Option<EntryType>,
    ) -> Option<Self> {
        let names = loader.storage.read_dir(&path)?;
        let mut list = Self {
            path,
            ..Self::default()
        };
        for (name, kind) in names {
            if name.starts_with('.') {
                continue;
            }
            let Some(kind) = kind_of(&name, kind) else {
                continue;
            };
            let full = join(&list.path, &name);
            list.entries.extend(loader.load(kind, &full, &name));
        }
        list.sort();
        Some(list)
    }

    /// The programs, folders and associated files of a directory. `None` if it cannot be read.
    pub fn programs(loader: &Loader<'_>, path: String) -> Option<Self> {
        Self::read(loader, path, |name, kind| {
            Some(match kind {
                Kind::Directory => EntryType::Folder,
                Kind::File if extension(name).eq_ignore_ascii_case(".nro") => EntryType::File,
                Kind::File => EntryType::Other,
            })
        })
    }

    /// The themes of a directory, after the one of the menu.
    pub fn themes(loader: &Loader<'_>, path: String) -> Option<Self> {
        let mut list = Self::read(loader, path, |name, kind| {
            let packed = [".cfg", ".romfs", ".zip"]
                .iter()
                .any(|wanted| extension(name).eq_ignore_ascii_case(wanted));
            (kind == Kind::Directory || packed).then_some(EntryType::Theme)
        })?;
        let name = loader.language.text(Text::DefaultThemeName);
        if let Some(default) = loader.load(EntryType::Theme, "", name) {
            list.entries.insert(0, default);
        }
        Some(list)
    }
}

/// The associations of all `.cfg` files in a directory.
pub fn associations(loader: &Loader<'_>, path: &str) -> Vec<Association> {
    let mut found = Vec::new();
    for (name, _) in loader.storage.read_dir(path).unwrap_or_default() {
        if !name.starts_with('.') && extension(&name).eq_ignore_ascii_case(".cfg") {
            loader.associations_of(&join(path, &name), &mut found);
        }
    }
    found
}
