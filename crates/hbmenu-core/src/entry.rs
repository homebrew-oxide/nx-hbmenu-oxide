// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! One entry of the menu: a program, folder, theme or associated file.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

use bytemuck::Zeroable;
use nx_format::nacp::ApplicationControlProperty;
use nx_format::nro;

use crate::archive::Archive;
use crate::config::{self, Group, Value};
use crate::image;
use crate::lang::{Language, Text};
use crate::launch::Arguments;
use crate::storage::{Kind, ReadFile, Storage, join, read_part};
use crate::theme::{Id, Theme, truncated};

/// Where programs are. Folders in there can stand for one program.
pub const ROOT_PATH: &str = "sdmc:/switch";

/// The revision of the ABI of a current program.
pub const ABI_REVISION: u32 = 1;
const ABI_MAGIC: u32 = 0x3259_4e4c;

const NAME_LENGTH: usize = 0x200;
const AUTHOR_LENGTH: usize = 0x100;
const VERSION_LENGTH: usize = 0x10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum EntryType {
    #[default]
    File,
    Folder,
    Theme,
    /// A file that may be associated with a program.
    Other,
}

/// The icon in the two sizes that the screen shows, with 3 bytes for each pixel.
#[derive(Debug, PartialEq, Eq)]
pub struct Icon {
    pub large: Vec<u8>,
    pub small: Vec<u8>,
}

#[derive(Clone, Debug, Default)]
pub struct Entry {
    pub kind: EntryType,
    pub path: String,
    /// Empty if the entry cannot have a star.
    pub star_path: String,
    pub arguments: Arguments,
    pub name: String,
    pub author: String,
    pub version: String,
    pub abi_revision: u32,
    pub icon: Option<Arc<Icon>>,
    pub starred: bool,
    /// The computer that sent the program.
    pub nxlink_host: Option<Ipv4Addr>,
}

/// What a `fileassoc` file says about one kind of file.
#[derive(Clone, Debug)]
pub struct Association {
    /// The name of a whole file, or an extension with its dot.
    pub pattern: String,
    pub whole_name: bool,
    /// The program that opens such files, with its icon and arguments.
    pub program: Entry,
}

/// What loading an entry needs.
pub struct Loader<'a> {
    pub storage: &'a dyn Storage,
    pub theme: &'a Theme,
    pub language: Language,
    /// The language for the names of programs, which can differ from the one of the menu.
    pub system_language: u32,
    pub associations: &'a [Association],
    /// Where `@include` starts.
    pub include_dir: &'a str,
}

/// The part of a path from its last dot, or nothing.
pub fn extension(path: &str) -> &str {
    path.rfind('.').map_or("", |at| &path[at..])
}

/// The part of a path after its last slash.
pub fn file_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn has_extension(path: &str, wanted: &str) -> bool {
    extension(path).eq_ignore_ascii_case(wanted)
}

fn object<T: bytemuck::Pod>(file: &dyn ReadFile, offset: u64) -> Option<T> {
    let mut value = T::zeroed();
    file.read_exact_at(offset, bytemuck::bytes_of_mut(&mut value))
        .then_some(value)
}

/// The assets of a program and where they start.
fn assets(file: &dyn ReadFile) -> Option<(u64, nro::AssetHeader)> {
    let header: nro::Header = object(file, nro::Header::OFFSET)?;
    let start = u64::from(header.size);
    let assets: nro::AssetHeader = object(file, start)?;
    assets.is_valid().then_some((start, assets))
}

fn abi_revision(file: &dyn ReadFile) -> Option<u32> {
    let start: nro::Start = object(file, 0)?;
    let at = u64::from(start.mod_offset) + 0x34;
    let magic: u32 = object(file, at)?;
    (magic == ABI_MAGIC).then(|| object(file, at + 4))?
}

fn embedded_nacp(file: &dyn ReadFile) -> Option<Box<ApplicationControlProperty>> {
    let (start, assets) = assets(file)?;
    let size = size_of::<ApplicationControlProperty>() as u64;
    if assets.nacp.offset == 0 || assets.nacp.size < size {
        return None;
    }
    nacp_at(file, start.checked_add(assets.nacp.offset)?)
}

fn nacp_at(file: &dyn ReadFile, offset: u64) -> Option<Box<ApplicationControlProperty>> {
    let mut nacp = Box::new(ApplicationControlProperty::zeroed());
    file.read_exact_at(offset, bytemuck::bytes_of_mut(&mut *nacp))
        .then_some(nacp)
}

fn until_zero(bytes: &[u8], limit: usize) -> String {
    let length = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    truncated(&String::from_utf8_lossy(&bytes[..length]), limit)
}

impl Loader<'_> {
    /// Turns a JPEG file into the two icons. It has to have the size that the theme says.
    pub fn icon(&self, data: &[u8]) -> Option<Arc<Icon>> {
        let large = self.theme.layout(Id::MenuActiveEntryIcon);
        let small = self.theme.layout(Id::MenuListIcon);
        let size = |pair: [i32; 2]| (pair[0].max(0) as usize, pair[1].max(0) as usize);
        let source = size(large.image_size);
        let pixels = image::jpeg(data, source.0 as u32, source.1 as u32, 3)?;
        Some(Arc::new(Icon {
            large: image::downscale(&pixels, source, size(large.size), 3),
            small: image::downscale(&pixels, source, size(small.size), 3),
        }))
    }

    fn nacp_names(&self, entry: &mut Entry, nacp: &ApplicationControlProperty) {
        entry.version = until_zero(&nacp.display_version, VERSION_LENGTH);
        if let Some(title) = nacp.title(self.system_language) {
            entry.name = until_zero(&title.name, NAME_LENGTH);
            entry.author = until_zero(&title.author, AUTHOR_LENGTH);
        }
    }

    /// The program that stands for a folder: the one with its name, the only one in it, or a file
    /// that an association names.
    fn program_in(&self, path: &str, name: &str) -> Option<(String, EntryType)> {
        let named = alloc::format!("{path}/{name}.nro");
        if self.storage.is_file(&named) {
            return Some((named, EntryType::File));
        }
        if !path
            .strip_prefix(ROOT_PATH)
            .is_some_and(|rest| rest.starts_with('/'))
        {
            return None;
        }
        let entries = self.storage.read_dir(path)?;
        let visible = || entries.iter().filter(|(name, _)| !name.starts_with('.'));
        let mut programs = visible().filter(|(name, _)| has_extension(name, ".nro"));
        if let (Some((only, Kind::File)), None) = (programs.next(), programs.next()) {
            return Some((alloc::format!("{path}/{only}"), EntryType::File));
        }
        visible()
            .find(|(name, kind)| {
                *kind == Kind::File
                    && self
                        .associations
                        .iter()
                        .any(|a| a.whole_name && a.pattern == *name)
            })
            .map(|(name, _)| (alloc::format!("{path}/{name}"), EntryType::Other))
    }

    /// Fills an entry for `path`. `None` if the menu has nothing to show for it.
    pub fn load(&self, kind: EntryType, path: &str, name: &str) -> Option<Entry> {
        let mut entry = Entry {
            kind,
            path: path.into(),
            name: truncated(name, NAME_LENGTH),
            ..Entry::default()
        };
        if entry.kind == EntryType::Folder
            && let Some((program, kind)) = self.program_in(path, name)
        {
            entry.path = program;
            entry.kind = kind;
        }
        match entry.kind {
            EntryType::File => self.load_program(&mut entry),
            EntryType::Theme => self.load_theme(&mut entry),
            EntryType::Other => return self.load_associated(entry),
            EntryType::Folder => {}
        }
        let (directory, file) = entry
            .path
            .rsplit_once('/')
            .map_or(("", entry.path.as_str()), |(d, f)| (d, f));
        if !file.is_empty() {
            entry.star_path = alloc::format!("{directory}/.{file}.star");
            entry.starred = self.storage.is_file(&entry.star_path);
        }
        Some(entry)
    }

    fn load_program(&self, entry: &mut Entry) {
        entry.author = self.language.text(Text::DefaultPublisher).into();
        entry.version = "1.0.0".into();
        entry.arguments.push(&entry.path);
        let Some(file) = self.storage.open(&entry.path) else {
            return;
        };
        if let Some((start, assets)) = assets(&*file)
            && !assets.icon.is_empty()
            && let Some(offset) = start.checked_add(assets.icon.offset)
            && let Some(data) = read_part(&*file, offset, assets.icon.size)
        {
            entry.icon = self.icon(&data);
        }
        entry.abi_revision = abi_revision(&*file).unwrap_or(0);
        if let Some(nacp) = embedded_nacp(&*file) {
            self.nacp_names(entry, &nacp);
        }
    }

    /// The configuration of a theme, and the archive that it is in.
    fn theme_config(&self, path: &str) -> (Option<Group>, Option<Archive<'_>>) {
        let lower = path.to_ascii_lowercase();
        let archive = (!path.is_empty() && !lower.ends_with(".cfg"))
            .then(|| Archive::open(self.storage, path))
            .flatten();
        let text = match &archive {
            Some(archive) => archive.read("theme.cfg"),
            None if lower.ends_with(".cfg") => self.storage.read(path),
            None => None,
        };
        let include = |name: &str| self.storage.read_text(&join(self.include_dir, name));
        let root =
            text.and_then(|text| config::parse(&String::from_utf8_lossy(&text), &include).ok());
        (root, archive)
    }

    fn load_theme(&self, entry: &mut Entry) {
        let (root, archive) = self.theme_config(&entry.path);
        entry.author = self.language.text(Text::DefaultPublisher).into();
        entry.version = "1.0.0".into();
        let Some(root) = root else { return };
        if let Some(info) = root.get("themeInfo").and_then(Value::as_group) {
            let read = |key, target: &mut String, limit| {
                if let Some(value) = info.str(key) {
                    *target = truncated(value, limit);
                }
            };
            read("name", &mut entry.name, NAME_LENGTH);
            read("author", &mut entry.author, AUTHOR_LENGTH);
            read("version", &mut entry.version, VERSION_LENGTH);
        }
        if let Some(data) = archive.and_then(|archive| archive.read("icon.jpg")) {
            entry.icon = self.icon(&data);
        }
    }

    /// Makes a program entry out of a file that an association names.
    fn load_associated(&self, mut entry: Entry) -> Option<Entry> {
        let association = self.associations.iter().find(|association| {
            let part = if association.whole_name {
                file_name(&entry.path)
            } else {
                extension(&entry.path)
            };
            part == association.pattern
        })?;
        let program = &association.program;
        entry.kind = EntryType::File;

        // Files next to the associated one can give it an icon and names of its own.
        let sibling = |wanted: &str| {
            let at = entry.path.rfind('.')?;
            Some(alloc::format!("{}{wanted}", &entry.path[..at]))
        };
        let own_icon = sibling(".jpg").and_then(|path| self.storage.read(&path));
        entry.icon = own_icon
            .and_then(|data| self.icon(&data))
            .or_else(|| program.icon.clone());
        let own_nacp = sibling(".nacp")
            .and_then(|path| self.storage.open(&path))
            .and_then(|file| nacp_at(&*file, 0));
        match own_nacp {
            Some(nacp) => self.nacp_names(&mut entry, &nacp),
            None => {
                entry.author = program.author.clone();
                entry.version = program.version.clone();
            }
        }

        let mut has_place = false;
        for (index, argument) in program.arguments.iter().enumerate() {
            let argument = String::from_utf8_lossy(argument);
            if index > 0
                && let Some(at) = argument.find('%')
                && argument[at + 1..].starts_with('f')
                && !argument[..at].ends_with('\\')
            {
                let (before, after) = (&argument[..at], &argument[at + 2..]);
                entry
                    .arguments
                    .push(&alloc::format!("{before}{}{after}", entry.path));
                has_place = true;
                continue;
            }
            entry.arguments.push(&argument);
        }
        if !has_place {
            let path = entry.path.clone();
            entry.arguments.push(&path);
        }
        entry.path = program.path.clone();
        entry.abi_revision = program.abi_revision;
        Some(entry)
    }

    /// Reads one `fileassoc` file.
    pub fn associations_of(&self, path: &str, found: &mut Vec<Association>) {
        let include = |name: &str| self.storage.read_text(&join(self.include_dir, name));
        let Some(root) = self
            .storage
            .read_text(path)
            .and_then(|text| config::parse(&text, &include).ok())
        else {
            return;
        };
        let Some(group) = root.get("fileassoc").and_then(Value::as_group) else {
            return;
        };
        let on_card = |path: &str| alloc::format!("sdmc:{path}");
        let (Some(app_path), Some(targets)) = (group.str("app_path"), group.get("targets")) else {
            return;
        };
        let app_path = on_card(app_path);
        if targets.is_empty() || !self.storage.is_file(&app_path) {
            return;
        }
        let Some(app) = self.load(EntryType::File, &app_path, file_name(&app_path)) else {
            return;
        };
        let main_icon = group.str("icon_path").map(on_card);

        for index in 0..targets.len() {
            let Some(target) = targets.element(index).and_then(Value::as_group) else {
                continue;
            };
            let extension = target.str("file_extension").unwrap_or_default();
            let name = target.str("filename").unwrap_or_default();
            // Exactly one of the two has to be set.
            if extension.is_empty() == name.is_empty() {
                continue;
            }
            let own_icon = target
                .str("icon_path")
                .map(on_card)
                .and_then(|path| self.storage.read(&path));
            let icon_file = own_icon.or_else(|| self.storage.read(main_icon.as_deref()?));
            let mut program = Entry {
                path: app_path.clone(),
                author: app.author.clone(),
                version: app.version.clone(),
                ..Entry::default()
            };
            program.icon = match icon_file {
                // An icon of the wrong size leaves the files without one.
                Some(data) => self.icon(&data),
                None => app.icon.clone(),
            };
            program.arguments.push(&app_path);
            if let Some(list) = target.get("app_args").or_else(|| group.get("app_args")) {
                for argument in (0..list.len()).filter_map(|i| list.element(i)?.as_str()) {
                    program.arguments.push(argument);
                }
            }
            program.abi_revision = self
                .storage
                .open(&app_path)
                .and_then(|file| abi_revision(&*file))
                .unwrap_or(0);
            found.push(Association {
                pattern: if name.is_empty() { extension } else { name }.into(),
                whole_name: !name.is_empty(),
                program,
            });
        }
    }
}
