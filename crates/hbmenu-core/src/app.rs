// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The state of the menu and what buttons, the touch screen and the netloader do to it.

use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::net::Ipv4Addr;

use crate::assets::AssetId;
use crate::color::Color;
use crate::entry::{Association, Entry, EntryType, Icon, Loader, ROOT_PATH};
use crate::image;
use crate::lang::{Language, Text, format};
use crate::list::{List, associations};
use crate::netloader::SERVER_PORT;
use crate::storage::{Storage, join};
use crate::text::Fonts;
use crate::theme::{self, CONFIG_DIR, ID_COUNT, Id, Preset, Theme, truncated};

/// The buttons that went down in this frame, or repeat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Buttons {
    pub a: bool,
    pub b: bool,
    pub x: bool,
    pub y: bool,
    pub plus: bool,
    pub minus: bool,
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
    pub zl: bool,
    pub zr: bool,
}

/// The fingers on the screen. The place is that of the first one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Touch {
    pub count: usize,
    pub x: i32,
    pub y: i32,
}

/// What the console has to do.
pub enum Action {
    StartNetloader(Box<Context>),
    CancelNetloader,
    /// Tell the loader to start this program, then end. [`App::launch_failed`] takes its error.
    Launch {
        path: String,
        command_line: String,
    },
}

/// What the netloader needs to know of the menu while it runs.
pub struct Context {
    theme: Theme,
    language: Language,
    system_language: u32,
    associations: Vec<Association>,
}

impl Context {
    pub fn loader<'a>(&'a self, storage: &'a dyn Storage) -> Loader<'a> {
        Loader {
            storage,
            theme: &self.theme,
            language: self.language,
            system_language: self.system_language,
            associations: &self.associations,
            include_dir: ROOT_PATH,
        }
    }
}

/// The netloader as it is in this frame.
#[derive(Default)]
pub struct NetState {
    /// It waits for a computer or receives from one.
    pub active: bool,
    pub connected: bool,
    pub length: u64,
    pub received: u64,
    pub error: Option<String>,
    /// A received program, only once.
    pub launch: Option<Box<Entry>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mode {
    Programs,
    Netloader,
    Themes,
}

/// A box in the middle of the screen. Its colors are those of the theme at the time it opened.
pub(crate) struct MessageBox {
    pub width: i32,
    pub height: i32,
    pub background: Color,
    pub separator: Color,
    /// The row of the separator.
    pub separator_row: i32,
    pub text: String,
}

/// What the netloader puts into the message box.
pub(crate) struct Transfer {
    pub text: String,
    /// From 0 to 1 while a file arrives.
    pub progress: Option<f32>,
}

/// Where a button was drawn.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Place {
    pub at: [i32; 2],
    pub text_size: [u32; 2],
}

#[derive(Default)]
struct Gesture {
    active: bool,
    is_tap: bool,
    first: (i32, i32),
    previous: (i32, i32),
    last_speed: i32,
}

pub struct Settings {
    /// The language of the texts and the number of the language of the system.
    pub language: Language,
    pub system_language: u32,
    pub preset: Preset,
    pub address: Ipv4Addr,
}

pub struct App<S> {
    pub(crate) storage: S,
    pub(crate) language: Language,
    system_language: u32,
    pub(crate) theme: Theme,
    pub(crate) fonts: Fonts,
    associations: Vec<Association>,
    pub(crate) list: List,
    pub(crate) mode: Mode,
    pub(crate) message: Option<MessageBox>,
    pub(crate) transfer: Option<Transfer>,
    pub(crate) folder_icon: Arc<Icon>,
    pub(crate) invalid_icon: Arc<Icon>,
    pub(crate) theme_icon: Arc<Icon>,
    /// The colors of the front wave, by row.
    pub(crate) gradient: Vec<Color>,
    /// The phase of the waves and of the pulse of the selection.
    pub(crate) timer: f64,
    pub(crate) scroll_speed: i32,
    pub(crate) places: [Place; ID_COUNT],
    gesture: Gesture,
    address: Ipv4Addr,
    actions: Vec<Action>,
}

const THEMES_DIR: &str = "sdmc:/config/nx-hbmenu/themes";
const ASSOCIATIONS_DIR: &str = "sdmc:/config/nx-hbmenu/fileassoc";

macro_rules! loader {
    ($app:ident) => {
        Loader {
            storage: &$app.storage,
            theme: &$app.theme,
            language: $app.language,
            system_language: $app.system_language,
            associations: &$app.associations,
            include_dir: &$app.list.path,
        }
    };
}

fn empty_icon() -> Arc<Icon> {
    Arc::new(Icon {
        large: Vec::new(),
        small: Vec::new(),
    })
}

impl<S: Storage> App<S> {
    /// Creates the folders of the menu, loads the chosen theme and shows the programs.
    pub fn new(storage: S, fonts: Fonts, settings: Settings) -> Self {
        for directory in [
            ROOT_PATH,
            "sdmc:/config",
            CONFIG_DIR,
            THEMES_DIR,
            ASSOCIATIONS_DIR,
        ] {
            if storage.kind(directory).is_none() {
                storage.create_dir(directory);
            }
        }
        let path = theme::chosen_path(&storage, "sdmc:/");
        let theme = Theme::load(&storage, settings.preset, &path, "sdmc:/");
        let mut app = Self {
            storage,
            language: settings.language,
            system_language: settings.system_language,
            theme,
            fonts,
            associations: Vec::new(),
            list: List {
                path: "sdmc:/".into(),
                ..List::default()
            },
            mode: Mode::Programs,
            message: None,
            transfer: None,
            folder_icon: empty_icon(),
            invalid_icon: empty_icon(),
            theme_icon: empty_icon(),
            gradient: alloc::vec![Color::default(); 720],
            timer: 0.0,
            scroll_speed: 0,
            places: [Place::default(); ID_COUNT],
            gesture: Gesture::default(),
            address: settings.address,
            actions: Vec::new(),
        };
        app.load_associations();
        app.scan(ROOT_PATH);
        app.load_theme_parts();
        app
    }

    pub fn set_address(&mut self, address: Ipv4Addr) {
        self.address = address;
    }

    /// What the console has to do since the last call.
    pub fn take_actions(&mut self) -> Vec<Action> {
        core::mem::take(&mut self.actions)
    }

    pub fn netloader_is_active(&self) -> bool {
        self.mode == Mode::Netloader
    }

    /// The directory that the menu shows.
    pub fn path(&self) -> &str {
        &self.list.path
    }

    pub fn entries(&self) -> &[Entry] {
        &self.list.entries
    }

    pub fn selected(&self) -> usize {
        self.list.current
    }

    pub fn theme(&self) -> &Theme {
        &self.theme
    }

    /// The text of the message box, if one is open.
    pub fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|message| match &self.transfer {
            Some(transfer) => transfer.text.as_str(),
            None => message.text.as_str(),
        })
    }

    fn load_associations(&mut self) {
        // The programs of the associations load without associations, as at the start.
        self.associations = Vec::new();
        let loader = loader!(self);
        self.associations = associations(&loader, ASSOCIATIONS_DIR);
    }

    /// The pictures and colors that depend on the theme.
    fn load_theme_parts(&mut self) {
        let large = *self.theme.layout(Id::MenuActiveEntryIcon);
        let small = *self.theme.layout(Id::MenuListIcon);
        let theme_icon = match self.theme.preset {
            Preset::Light => AssetId::ThemeIconLight,
            Preset::Dark => AssetId::ThemeIconDark,
        };
        let scaled = |id| {
            let Some(picture) = self.theme.picture(id) else {
                return empty_icon();
            };
            let size = |pair: [i32; 2]| (pair[0].max(0) as usize, pair[1].max(0) as usize);
            let source = (picture.width as usize, picture.height as usize);
            let scale =
                |target| image::downscale(&picture.data, source, size(target), picture.channels);
            Arc::new(Icon {
                large: scale(large.size),
                small: scale(small.size),
            })
        };
        let icons = [AssetId::FolderIcon, AssetId::InvalidIcon, theme_icon].map(scaled);
        [self.folder_icon, self.invalid_icon, self.theme_icon] = icons;

        let height = self.theme.layout(Id::FrontWave).size[1];
        if (0..=720).contains(&height) {
            let base = self.theme.front_wave;
            for (y, color) in (0..).zip(&mut self.gradient) {
                let below: i32 = y - (720 - height);
                *color = if below < 0 {
                    base
                } else {
                    let dark = ((below - 50) as f32 / height as f32).clamp(0.0, 1.0);
                    let darker = |c: u8| (f32::from(c) - 75.0 * dark) as u8;
                    Color::rgb(darker(base.r), darker(base.g), darker(base.b))
                };
            }
        }
    }

    /// Shows another directory, if it can be read.
    fn scan(&mut self, target: &str) {
        let path = join(&self.list.path, target);
        let loader = loader!(self);
        if let Some(list) = List::programs(&loader, path) {
            self.list = list;
        }
    }

    fn scan_themes(&mut self, path: &str) {
        let path = String::from(path);
        let loader = loader!(self);
        if let Some(list) = List::themes(&loader, path) {
            self.list = list;
        }
        let chosen = theme::chosen_path(&self.storage, &self.list.path);
        if chosen.is_empty() {
            self.list.current = 0;
        } else if let Some(index) = self.list.entries.iter().position(|e| e.path == chosen) {
            self.list.current = index;
        }
    }

    pub fn open_message(&mut self, width: i32, height: i32, text: &str) {
        if self.message.is_some() {
            return;
        }
        let offset = self.theme.layout(Id::MsgBoxSeparator).start[1];
        self.message = Some(MessageBox {
            width,
            height,
            background: self.theme.background,
            separator: self.theme.separator,
            separator_row: height.saturating_add(offset),
            text: text.into(),
        });
    }

    fn close_message(&mut self) {
        self.message = None;
    }

    fn open_error(&mut self, text: Text, result: u32) {
        let (module, description) = (result & 0x1ff, (result >> 9) & 0x1fff);
        let message = alloc::format!(
            "{}\n2{module:03}-{description:04}",
            self.language.text(text)
        );
        self.open_message(780, 300, &message);
    }

    /// Tells the user that the program before this one failed.
    pub fn last_load_failed(&mut self, result: u32) {
        self.open_error(Text::LastLoadResult, result);
    }

    /// The loader refused to start a program.
    pub fn launch_failed(&mut self, result: u32) {
        self.open_error(Text::AppLaunchError, result);
    }

    fn open_entry(&mut self, entry: &Entry) {
        match entry.kind {
            EntryType::Folder => self.scan(&entry.path),
            EntryType::Theme => self.apply_theme(&entry.path),
            EntryType::File | EntryType::Other => {
                if self.storage.kind(&entry.path).is_none() {
                    let text = format(self.language.text(Text::NroNotFound), &[&entry.path]);
                    self.open_message(780, 300, &text);
                    self.scan(".");
                } else {
                    self.actions.push(Action::Launch {
                        path: entry.path.clone(),
                        command_line: entry.arguments.command_line_from(entry.nxlink_host),
                    });
                }
            }
        }
    }

    fn open_index(&mut self, index: usize) {
        if let Some(entry) = self.list.entries.get(index).cloned() {
            self.open_entry(&entry);
        }
    }

    fn apply_theme(&mut self, path: &str) {
        if !theme::choose(&self.storage, path, &self.list.path) {
            let text = self.language.text(Text::ThemeNotApplied);
            self.open_message(780, 300, text);
        }
        let chosen = theme::chosen_path(&self.storage, &self.list.path);
        self.theme = Theme::load(&self.storage, self.theme.preset, &chosen, &self.list.path);
        self.load_theme_parts();
        self.load_associations();
        let directory = self.list.path.clone();
        if self.mode == Mode::Themes {
            self.scan_themes(&directory);
        } else {
            self.scan(&directory);
        }
    }

    fn toggle_star(&mut self) {
        let selected = self.list.current;
        let Some(entry) = self.list.entries.get_mut(selected) else {
            return;
        };
        if !entry.star_path.is_empty() {
            if entry.starred {
                self.storage.remove(&entry.star_path);
            } else if !self.storage.is_file(&entry.star_path) {
                // Without a star file the entry just stays without a star.
                let _ = self.storage.write(&entry.star_path, &[]);
            }
            entry.starred = self.storage.is_file(&entry.star_path);
        }
        let key = (
            entry.path.clone(),
            entry.name.clone(),
            entry.star_path.clone(),
        );
        self.list.sort();
        let found = self.list.entries.iter().position(|entry| {
            (&entry.path, &entry.name, &entry.star_path) == (&key.0, &key.1, &key.2)
        });
        self.list.current = found.unwrap_or(0);
    }

    fn open_netloader(&mut self) {
        if self.mode == Mode::Programs {
            let context = Context {
                theme: self.theme.clone(),
                language: self.language,
                system_language: self.system_language,
                associations: self.associations.clone(),
            };
            self.actions.push(Action::StartNetloader(Box::new(context)));
        }
    }

    fn open_themes(&mut self) {
        if self.mode == Mode::Programs {
            self.mode = Mode::Themes;
            self.scan_themes(THEMES_DIR);
        }
    }

    fn go_back(&mut self) {
        match self.mode {
            Mode::Netloader => self.actions.push(Action::CancelNetloader),
            Mode::Themes => {
                self.mode = Mode::Programs;
                self.scan(ROOT_PATH);
            }
            Mode::Programs => self.scan(".."),
        }
    }

    fn press_a(&mut self) {
        if self.mode != Mode::Netloader && self.message.is_some() {
            self.close_message();
        } else if self.mode != Mode::Netloader {
            self.open_index(self.list.current);
        }
    }

    fn press_x(&mut self) {
        if self.mode == Mode::Programs {
            self.toggle_star();
        }
    }

    /// Takes the input of a frame. Returns whether the user wants to leave.
    pub fn input(&mut self, buttons: Buttons, touch: Touch) -> bool {
        let page = self.theme.layout(Id::MenuListTiles).end[0];
        self.touch(touch);
        if buttons.y {
            self.open_netloader();
        } else if buttons.x {
            self.press_x();
        } else if buttons.a {
            self.press_a();
        } else if buttons.b {
            self.go_back();
        } else if buttons.minus {
            self.open_themes();
        } else if buttons.plus {
            return true;
        } else if !self.list.entries.is_empty() {
            let mut step = i64::from(buttons.right) - i64::from(buttons.left);
            if buttons.down || buttons.zl {
                step -= i64::from(page);
            }
            if buttons.up || buttons.zr {
                step += i64::from(page);
            }
            let last = self.list.entries.len() - 1;
            let target = (self.list.current as i64).saturating_add(step);
            self.list.current = target.clamp(0, last as i64) as usize;
        }
        false
    }

    fn inside(&self, id: Id, (x, y): (i32, i32)) -> bool {
        let layout = self.theme.layout(id);
        let place = &self.places[id as usize];
        let width = match layout.touch_size[0] {
            0 => place.text_size[0] as i32,
            width => width,
        };
        layout.visible
            && x > place.at[0]
            && x < place.at[0].saturating_add(width)
            && y > place.at[1].saturating_sub(layout.touch_size[1])
            && y < place.at[1]
    }

    fn tap_entry(&mut self, x: i32) {
        let layout = *self.theme.layout(Id::MenuList);
        let scroll = i64::from(self.list.x);
        let found = (0..self.list.entries.len()).find(|&index| {
            let left =
                i64::from(layout.start[0]) + index as i64 * i64::from(layout.end[0]) + scroll;
            (left..=left + i64::from(layout.size[0])).contains(&i64::from(x))
                && left - scroll < 1280 - scroll
        });
        if let Some(index) = found {
            self.open_index(index);
        }
    }

    fn touch(&mut self, touch: Touch) {
        let page = self.theme.layout(Id::MenuListTiles).end[0];
        let list_layout = *self.theme.layout(Id::MenuList);
        let in_list = |y: i32| {
            y > list_layout.start[1] && y < list_layout.start[1].saturating_add(list_layout.size[1])
        };
        let at = (touch.x, touch.y);

        if touch.count == 1 && !self.gesture.active {
            self.gesture = Gesture {
                active: true,
                is_tap: true,
                first: at,
                previous: at,
                last_speed: 0,
            };
            self.list.slide_speed = 0;
        } else if touch.count >= 1 && self.gesture.active {
            let gesture = &mut self.gesture;
            gesture.last_speed = touch.x - gesture.previous.0;
            gesture.previous = at;
            if (gesture.first.0 - touch.x).abs() > 20 || (gesture.first.1 - touch.y).abs() > 20 {
                gesture.is_tap = false;
            }
            if self.message.is_none()
                && in_list(gesture.first.1)
                && !gesture.is_tap
                && self.list.entries.len() as i64 > i64::from(page)
            {
                self.list.slide_speed = gesture.last_speed;
            }
        } else if self.gesture.active {
            self.gesture.active = false;
            self.end_gesture(in_list);
        }
    }

    fn end_gesture(&mut self, in_list: impl Fn(i32) -> bool) {
        let (x1, y1) = self.gesture.first;
        let (x2, y2) = self.gesture.previous;
        let is_tap = self.gesture.is_tap;
        if !is_tap {
            self.list.slide_speed = self.gesture.last_speed;
        }
        let netloader = self.mode == Mode::Netloader;
        let list_top = self.theme.layout(Id::MenuList).start[1];
        let distance = || {
            let (dx, dy) = (f64::from(x2 - x1), f64::from(y2 - y1));
            libm::sqrt(dx * dx + dy * dy) as i32
        };

        if let Some(message) = &self.message
            && !netloader
        {
            let left = 640 - message.width / 2;
            let bottom = 360 - message.height / 2 + message.height;
            let top = bottom.saturating_add(self.theme.layout(Id::MsgBoxSeparator).start[1]);
            if x1 > left && x1 < left + message.width && y1 > top && y1 < bottom && is_tap {
                self.close_message();
            }
        } else if is_tap && !netloader {
            let empty = self.list.entries.is_empty();
            if in_list(y1) {
                self.tap_entry(x2);
            } else if self.inside(Id::ButtonB, (x1, y1)) || self.inside(Id::ButtonBText, (x1, y1)) {
                self.go_back();
            } else if !empty
                && (self.inside(Id::ButtonA, (x1, y1)) || self.inside(Id::ButtonAText, (x1, y1)))
            {
                self.open_index(self.list.current);
            } else if self
                .list
                .selected()
                .is_some_and(|e| e.kind != EntryType::Theme)
                && (self.inside(Id::ButtonX, (x1, y1)) || self.inside(Id::ButtonXText, (x1, y1)))
            {
                self.press_x();
            }
        } else if (x1 - x2).abs() < 250 && distance() > 300 {
            match y1.cmp(&y2) {
                // Swiping up goes back, down starts the netloader.
                core::cmp::Ordering::Greater => self.go_back(),
                core::cmp::Ordering::Less => self.open_netloader(),
                core::cmp::Ordering::Equal => {}
            }
        } else if y1 < list_top
            && y2 < list_top
            && (y1 - y2).abs() < 250
            && distance() > 300
            && x1 > x2
        {
            self.open_themes();
        }
    }

    fn waiting_text(&self, state: &NetState) -> Transfer {
        let mut progress = None;
        let body = if self.address.is_loopback() {
            self.language.text(Text::NetLoaderOffline).into()
        } else if !state.connected {
            let [a, b, c, d] = self.address.octets();
            format(
                self.language.text(Text::NetLoaderActive),
                &[&a, &b, &c, &d, &SERVER_PORT],
            )
        } else {
            progress = Some(state.received as f32 / state.length as f32);
            format(
                self.language.text(Text::NetLoaderTransferring),
                &[&(state.received / 1024), &(state.length / 1024)],
            )
        };
        let text = alloc::format!(
            "{}\n\n\n{}",
            self.language.text(Text::NetLoader),
            truncated(&body, 255)
        );
        Transfer {
            text: truncated(&text, 255),
            progress,
        }
    }

    /// Follows the netloader. Call it once for each frame.
    pub fn netloader(&mut self, mut state: NetState) {
        if self.mode == Mode::Programs && state.active {
            self.mode = Mode::Netloader;
            self.close_message();
            self.open_message(780, 300, "");
        } else if self.mode == Mode::Netloader && !state.active && state.launch.is_none() {
            self.mode = Mode::Programs;
            // A broken transfer deletes its file.
            self.scan(".");
            self.close_message();
            self.transfer = None;
        }
        if let Some(error) = state.error.take() {
            self.close_message();
            self.open_message(780, 300, &error);
        }
        if self.mode == Mode::Netloader {
            self.transfer = Some(self.waiting_text(&state));
            if let Some(entry) = state.launch.take() {
                self.mode = Mode::Programs;
                self.close_message();
                self.transfer = None;
                let loading = self.language.text(Text::Loading);
                self.open_message(240, 240, loading);
                self.open_entry(&entry);
            }
        }
    }
}
