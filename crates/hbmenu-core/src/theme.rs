// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Colors, texts, places and pictures of the screen.

use alloc::string::String;
use alloc::vec::Vec;

use crate::archive::Archive;
use crate::assets::{self, AssetId, Picture};
use crate::color::Color;
use crate::config::{self, Group, Value};
use crate::image;
use crate::storage::{Storage, join};
use crate::text::Font;

/// Where the settings and themes are.
pub const CONFIG_DIR: &str = "sdmc:/config/nx-hbmenu";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Preset {
    #[default]
    Light,
    Dark,
}

/// The parts of the screen that a theme can move.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Id {
    Logo,
    HbmenuVersion,
    LoaderInfo,
    AttentionText,
    LogInfo,
    InfoMsg,
    MenuPath,
    MenuTypeMsg,
    MsgBoxSeparator,
    MsgBoxBottomText,
    BackgroundImage,
    BackWave,
    MiddleWave,
    FrontWave,
    ButtonA,
    ButtonAText,
    ButtonB,
    ButtonBText,
    ButtonY,
    ButtonYText,
    ButtonM,
    ButtonMText,
    ButtonX,
    ButtonXText,
    NetworkIcon,
    BatteryCharge,
    BatteryIcon,
    ChargingIcon,
    Status,
    Temperature,
    MenuList,
    MenuListTiles,
    MenuListIcon,
    MenuListName,
    MenuActiveEntryIcon,
    MenuActiveEntryName,
    MenuActiveEntryAuthor,
    MenuActiveEntryVersion,
    MenuActiveEntryRecompileWarning,
}

pub const ID_COUNT: usize = 39;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Layout {
    pub visible: bool,
    /// The position counts from another part instead of the screen.
    pub relative: bool,
    pub start: [i32; 2],
    pub end: [i32; 2],
    pub size: [i32; 2],
    pub image_size: [i32; 2],
    pub touch_size: [i32; 2],
    pub font: Font,
}

/// The name of each part in a theme, and whether a theme can hide it.
const KEYS: [(Id, &str, bool); ID_COUNT] = [
    (Id::Logo, "logo", false),
    (Id::HbmenuVersion, "hbmenuVersion", false),
    (Id::LoaderInfo, "loaderInfo", false),
    (Id::AttentionText, "attentionText", false),
    (Id::LogInfo, "logInfo", false),
    (Id::InfoMsg, "infoMsg", false),
    (Id::MenuPath, "menuPath", true),
    (Id::MenuTypeMsg, "menuTypeMsg", true),
    (Id::MsgBoxSeparator, "msgBoxSeparator", true),
    (Id::MsgBoxBottomText, "msgBoxBottomText", true),
    (Id::BackgroundImage, "backgroundImage", true),
    (Id::BackWave, "backWave", true),
    (Id::MiddleWave, "middleWave", true),
    (Id::FrontWave, "frontWave", true),
    (Id::ButtonA, "buttonA", true),
    (Id::ButtonAText, "buttonAText", true),
    (Id::ButtonB, "buttonB", true),
    (Id::ButtonBText, "buttonBText", true),
    (Id::ButtonY, "buttonY", true),
    (Id::ButtonYText, "buttonYText", true),
    (Id::ButtonM, "buttonM", true),
    (Id::ButtonMText, "buttonMText", true),
    (Id::ButtonX, "buttonX", true),
    (Id::ButtonXText, "buttonXText", true),
    (Id::NetworkIcon, "networkIcon", true),
    (Id::BatteryCharge, "batteryCharge", true),
    (Id::BatteryIcon, "batteryIcon", true),
    (Id::ChargingIcon, "chargingIcon", true),
    (Id::Status, "status", true),
    (Id::Temperature, "temperature", true),
    (Id::MenuList, "menuList", true),
    (Id::MenuListTiles, "menuListTiles", true),
    (Id::MenuListIcon, "menuListIcon", true),
    (Id::MenuListName, "menuListName", true),
    (Id::MenuActiveEntryIcon, "menuActiveEntryIcon", true),
    (Id::MenuActiveEntryName, "menuActiveEntryName", true),
    (Id::MenuActiveEntryAuthor, "menuActiveEntryAuthor", true),
    (Id::MenuActiveEntryVersion, "menuActiveEntryVersion", true),
    (
        Id::MenuActiveEntryRecompileWarning,
        "menuActiveEntryRecompileWarning",
        true,
    ),
];

fn default_layouts() -> [Layout; ID_COUNT] {
    let at = |relative, x, y| Layout {
        visible: true,
        relative,
        start: [x, y],
        ..Layout::default()
    };
    let text = |relative, x, y, font| Layout {
        font,
        ..at(relative, x, y)
    };
    let wave = |height| Layout {
        size: [0, height],
        ..at(true, 0, 0)
    };
    let touch = |x, y, layout| Layout {
        touch_size: [x, y],
        ..layout
    };
    let mut layouts = [Layout::default(); ID_COUNT];
    let mut set = |id: Id, layout| layouts[id as usize] = layout;

    set(Id::Logo, at(false, 40, 20));
    set(Id::HbmenuVersion, at(false, 184, 46 + 18));
    set(
        Id::LoaderInfo,
        Layout {
            end: [184, 0],
            ..at(true, 43, 46 + 18 + 20)
        },
    );
    set(Id::AttentionText, text(true, -32, 46 + 18, Font::Medium30));
    set(Id::LogInfo, at(false, 180 + 256, 46 + 16 + 18));
    set(Id::InfoMsg, at(false, 64, 128 + 18));
    set(
        Id::MenuPath,
        Layout {
            size: [380, 0],
            ..text(false, 40, 720 - 47 + 24, Font::Regular18)
        },
    );
    set(
        Id::MenuTypeMsg,
        text(false, 1180, 30 + 26 + 32 + 20, Font::Regular18),
    );
    set(Id::MsgBoxSeparator, at(true, 0, -80));
    set(Id::MsgBoxBottomText, at(true, 0, -29));
    set(Id::BackWave, wave(295));
    set(Id::MiddleWave, wave(290));
    set(Id::FrontWave, wave(280));

    let bottom = 720 - 47 + 24;
    set(
        Id::ButtonA,
        touch(
            36,
            25,
            text(false, 1280 - 126 - 30 - 32, bottom, Font::Scale7),
        ),
    );
    set(
        Id::ButtonAText,
        touch(
            0,
            25,
            text(false, 1280 - 90 - 30 - 32, bottom, Font::Regular18),
        ),
    );
    set(Id::ButtonB, touch(36, 25, text(true, -36, 0, Font::Scale7)));
    set(
        Id::ButtonBText,
        touch(0, 32, text(true, -90, 0, Font::Regular18)),
    );
    set(Id::ButtonY, text(true, -36, 0, Font::Scale7));
    set(Id::ButtonYText, text(true, -32, 0, Font::Regular18));
    set(Id::ButtonM, text(true, -36, 0, Font::Scale7));
    set(Id::ButtonMText, text(true, -32, 0, Font::Regular18));
    set(Id::ButtonX, touch(36, 25, text(true, -36, 0, Font::Scale7)));
    set(
        Id::ButtonXText,
        touch(0, 25, text(true, -40 + 8, 0, Font::Regular18)),
    );

    set(Id::NetworkIcon, at(true, 0, 47 + 10 + 3));
    set(
        Id::BatteryCharge,
        at(false, 1180 - 10 - 24 - 8, 47 + 10 + 21 + 4),
    );
    set(Id::BatteryIcon, at(false, 1180 - 8 - 24 - 8, 47 + 10 + 6));
    set(Id::ChargingIcon, at(false, 1180 - 20, 47 + 10 + 6));
    set(Id::Status, text(false, 1180, 47 + 10, Font::Medium20));
    set(Id::Temperature, at(false, 1180 + 4, 47 + 10 + 21 + 4));

    set(
        Id::MenuList,
        Layout {
            end: [140 + 30, 0],
            size: [140, 140 + 32],
            ..at(false, 29, 720 - 100 - 145)
        },
    );
    set(
        Id::MenuListTiles,
        Layout {
            end: [7, 0],
            ..at(true, 0, 0)
        },
    );
    set(
        Id::MenuListIcon,
        Layout {
            size: [140, 140],
            image_size: [256, 256],
            ..at(true, 0, 32)
        },
    );
    set(
        Id::MenuListName,
        Layout {
            size: [140 - 32, 0],
            ..at(true, 4, 4 + 18)
        },
    );
    set(
        Id::MenuActiveEntryIcon,
        Layout {
            size: [256, 256],
            image_size: [256, 256],
            ..at(false, 117, 100 + 10)
        },
    );
    set(
        Id::MenuActiveEntryName,
        Layout {
            size: [790 - 120, 0],
            ..text(false, 1280 - 790, 135 + 10 + 39, Font::Medium30)
        },
    );
    set(
        Id::MenuActiveEntryAuthor,
        at(false, 1280 - 790, 135 + 10 + 28 + 30 + 18),
    );
    set(
        Id::MenuActiveEntryVersion,
        at(false, 1280 - 790, 135 + 10 + 28 + 30 + 18 + 6 + 18),
    );
    set(
        Id::MenuActiveEntryRecompileWarning,
        at(false, 1280 - 790, 100 + 10 + 256 - 18),
    );
    layouts
}

#[derive(Clone)]
pub struct Theme {
    pub preset: Preset,
    pub text: Color,
    pub logo: Option<Color>,
    pub attention_text: Color,
    pub front_wave: Color,
    pub middle_wave: Color,
    pub back_wave: Color,
    pub background: Color,
    pub highlight: Color,
    pub highlight_edge: Color,
    pub separator: Color,
    pub border: Color,
    pub border_text: Color,
    pub progress_bar: Color,
    pub wave_blending: bool,
    pub button_a: String,
    pub button_b: String,
    pub button_x: String,
    pub button_y: String,
    /// No screen uses it, but themes set it.
    pub button_plus: String,
    pub button_minus: String,
    pub star_on: String,
    /// No screen uses it, but themes set it.
    pub star_off: String,
    layouts: [Layout; ID_COUNT],
    pictures: [Option<Picture>; assets::COUNT],
}

impl Theme {
    /// The theme of the menu itself.
    pub fn builtin(preset: Preset) -> Self {
        let dark = preset == Preset::Dark;
        let pick = |light, dark_color| if dark { dark_color } else { light };
        let button =
            |light: &str, dark_text: &str| String::from(if dark { dark_text } else { light });
        Self {
            preset,
            text: pick(Color::rgb(0, 0, 0), Color::rgb(255, 255, 255)),
            logo: None,
            attention_text: Color::rgb(255, 0, 0),
            front_wave: pick(Color::rgb(100, 212, 250), Color::rgb(96, 204, 204)),
            middle_wave: pick(Color::rgb(100, 153, 255), Color::rgb(66, 154, 159)),
            back_wave: pick(Color::rgb(154, 171, 255), Color::rgb(73, 103, 169)),
            background: pick(Color::rgb(233, 236, 241), Color::rgb(45, 45, 50)),
            highlight: Color::rgb(91, 237, 224),
            highlight_edge: Color::rgb(91, 176, 224),
            separator: Color::rgb(219, 218, 219),
            border: Color::rgb(255, 255, 255),
            border_text: Color::rgb(64, 64, 64),
            progress_bar: Color::rgb(0, 224, 0),
            wave_blending: false,
            button_a: button("\u{e0e0}", "\u{e0a0}"),
            button_b: button("\u{e0e1}", "\u{e0a1}"),
            button_x: button("\u{e0e2}", "\u{e0a2}"),
            button_y: button("\u{e0e3}", "\u{e0a3}"),
            button_plus: button("\u{e0ef}", "\u{e0b3}"),
            button_minus: button("\u{e0f0}", "\u{e0b4}"),
            star_on: "\u{2605}".into(),
            star_off: "\u{2606}".into(),
            layouts: default_layouts(),
            pictures: Default::default(),
        }
    }

    pub fn layout(&self, id: Id) -> &Layout {
        &self.layouts[id as usize]
    }

    /// The picture of the theme, or the one of the menu.
    pub fn picture(&self, id: AssetId) -> Option<Picture> {
        self.pictures[id as usize].clone().or_else(|| id.builtin())
    }

    /// Loads the theme at `path`, which may be empty. Falls back to the theme of the menu.
    /// `include_dir` is where `@include` starts.
    pub fn load(storage: &dyn Storage, preset: Preset, path: &str, include_dir: &str) -> Self {
        let mut theme = Self::builtin(preset);
        if path.is_empty() {
            theme.fix_layouts();
            return theme;
        }
        let lower = path.to_ascii_lowercase();
        let archive = (!lower.ends_with(".cfg"))
            .then(|| Archive::open(storage, path))
            .flatten();
        let text = match &archive {
            Some(archive) => archive.read("theme.cfg"),
            None if lower.ends_with(".cfg") => storage.read(path),
            None => None,
        };
        let include = |name: &str| storage.read_text(&join(include_dir, name));
        let parsed =
            text.and_then(|text| config::parse(&String::from_utf8_lossy(&text), &include).ok());
        if let Some(root) = parsed {
            theme.apply(&root);
            if let Some(archive) = &archive {
                theme.load_pictures(&root, archive);
            }
        }
        theme.fix_layouts();
        theme
    }

    fn apply(&mut self, root: &Group) {
        let name = match self.preset {
            Preset::Light => "lightTheme",
            Preset::Dark => "darkTheme",
        };
        if let Some(group) = root.get(name).and_then(Value::as_group) {
            let color = |key: &str, target: &mut Color| {
                if let Some(value) = group.get(key) {
                    *target = color_from(value);
                }
            };
            color("textColor", &mut self.text);
            color("attentionTextColor", &mut self.attention_text);
            color("frontWaveColor", &mut self.front_wave);
            color("middleWaveColor", &mut self.middle_wave);
            color("backWaveColor", &mut self.back_wave);
            color("backgroundColor", &mut self.background);
            color("highlightColor", &mut self.highlight);
            color("highlightGradientEdgeColor", &mut self.highlight_edge);
            color("separatorColor", &mut self.separator);
            color("borderColor", &mut self.border);
            color("borderTextColor", &mut self.border_text);
            color("progressBarColor", &mut self.progress_bar);
            self.logo = group.get("logoColor").map(color_from);
            if let Some(value) = group.get("enableWaveBlending").and_then(Value::as_int) {
                self.wave_blending = value != 0;
            }
            let text = |key: &str, target: &mut String| {
                if let Some(value) = group.str(key) {
                    *target = truncated(value, 31);
                }
            };
            text("buttonAText", &mut self.button_a);
            text("buttonBText", &mut self.button_b);
            text("buttonXText", &mut self.button_x);
            text("buttonYText", &mut self.button_y);
            text("buttonPText", &mut self.button_plus);
            text("buttonMText", &mut self.button_minus);
            text("labelStarOnText", &mut self.star_on);
            text("labelStarOffText", &mut self.star_off);
        }
        let Some(layout) = root.get("layout").and_then(Value::as_group) else {
            return;
        };
        for (id, key, can_hide) in KEYS {
            if let Some(group) = layout.get(key).and_then(Value::as_group) {
                apply_layout(group, &mut self.layouts[id as usize], can_hide);
            }
        }
    }

    fn load_pictures(&mut self, root: &Group, archive: &Archive<'_>) {
        let Some(group) = root.get("assets").and_then(Value::as_group) else {
            return;
        };
        let icon_size = self.layout(Id::MenuActiveEntryIcon).image_size;
        for id in AssetId::ALL {
            let Some(asset) = group.get(id.key()).and_then(Value::as_group) else {
                continue;
            };
            let (Some(path), Some(size)) =
                (asset.str("path"), asset.get("imageSize").and_then(int_pair))
            else {
                continue;
            };
            if !(1..=1280).contains(&size[0]) || !(1..=720).contains(&size[1]) {
                continue;
            }
            let fixed_size = matches!(
                id,
                AssetId::FolderIcon
                    | AssetId::InvalidIcon
                    | AssetId::ThemeIconDark
                    | AssetId::ThemeIconLight
            );
            if fixed_size && size != icon_size {
                continue;
            }
            let (width, height) = (size[0] as u32, size[1] as u32);
            let channels = id.channels();
            let extension = path.rfind('.').map(|at| path[at..].to_ascii_lowercase());
            let data: Option<Vec<u8>> =
                archive
                    .read(path)
                    .and_then(|data| match extension.as_deref() {
                        Some(".bin") => {
                            let wanted = width as usize * height as usize * channels;
                            (data.len() == wanted).then_some(data)
                        }
                        Some(".jpg" | ".jpeg") => image::jpeg(&data, width, height, channels),
                        Some(".png") => image::png(&data, width, height, channels),
                        _ => None,
                    });
            if let Some(data) = data {
                self.pictures[id as usize] = Some(Picture {
                    width: size[0],
                    height: size[1],
                    channels,
                    data: data.into(),
                });
            }
        }
    }

    /// Replaces values that the drawing cannot use.
    fn fix_layouts(&mut self) {
        let tiles = &mut self.layouts[Id::MenuListTiles as usize];
        tiles.end[0] = tiles.end[0].max(1);
        for id in [Id::MenuListIcon, Id::MenuActiveEntryIcon] {
            let layout = &mut self.layouts[id as usize];
            let fits = (0..2).all(|i| layout.size[i] > 0 && layout.size[i] <= layout.image_size[i]);
            if !fits {
                layout.size = layout.image_size;
            }
        }
    }
}

/// The first bytes of a text, without half a character at the end.
pub fn truncated(text: &str, length: usize) -> String {
    text[..text.floor_char_boundary(length)].into()
}

fn element_int(value: &Value, index: usize) -> i32 {
    value.element(index).and_then(Value::as_int).unwrap_or(0)
}

fn color_from(value: &Value) -> Color {
    let channel = |index| element_int(value, index) as u8;
    Color::rgba(channel(0), channel(1), channel(2), channel(3))
}

fn int_pair(value: &Value) -> Option<[i32; 2]> {
    (value.len() >= 2).then(|| [element_int(value, 0), element_int(value, 1)])
}

fn apply_layout(group: &Group, layout: &mut Layout, can_hide: bool) {
    let mut new = *layout;
    let flag = |key| group.get(key).and_then(Value::as_bool);
    new.visible = flag("visible").unwrap_or(new.visible);
    new.relative = flag("posType").unwrap_or(new.relative);
    let pair = |key, target: &mut [i32; 2]| {
        if let Some(pair) = group.get(key).and_then(int_pair) {
            *target = pair;
        }
    };
    pair("posStart", &mut new.start);
    pair("posEnd", &mut new.end);
    pair("size", &mut new.size);
    let negative = |pair: [i32; 2]| pair[0] < 0 || pair[1] < 0;
    if (!new.relative && (negative(new.start) || negative(new.end))) || negative(new.size) {
        return;
    }
    if !can_hide {
        new.visible = layout.visible;
    }
    *layout = new;
}

fn settings_path() -> String {
    alloc::format!("{CONFIG_DIR}/settings.cfg")
}

/// The path of the theme that the settings name, or an empty one.
pub fn chosen_path(storage: &dyn Storage, include_dir: &str) -> String {
    let include = |name: &str| storage.read_text(&join(include_dir, name));
    storage
        .read_text(&settings_path())
        .and_then(|text| config::parse(&text, &include).ok())
        .and_then(|root| {
            let settings = root.get("settings")?.as_group()?;
            let name = settings.str("themePath")?;
            Some(alloc::format!("{CONFIG_DIR}/themes/{name}"))
        })
        .unwrap_or_default()
}

/// Writes the theme into the settings, by the name of its file. Returns false if that failed.
pub fn choose(storage: &dyn Storage, path: &str, include_dir: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or_default();
    let include = |name: &str| storage.read_text(&join(include_dir, name));
    let existing = storage
        .read_text(&settings_path())
        .and_then(|text| config::parse(&text, &include).ok());
    let name = Value::String(name.into());
    let root = match existing {
        Some(mut root) => {
            // As upstream, a file without the setting stays as it is.
            if let Some(Value::Group(settings)) = root.get_mut("settings")
                && let Some(value @ Value::String(_)) = settings.get_mut("themePath")
            {
                *value = name;
            }
            root
        }
        None => Group(alloc::vec![(
            "settings".into(),
            Value::Group(Group(alloc::vec![("themePath".into(), name)])),
        )]),
    };
    storage
        .write(&settings_path(), config::write(&root).as_bytes())
        .is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_part_is_at_its_place() {
        for (index, (id, _, _)) in KEYS.into_iter().enumerate() {
            assert_eq!(id as usize, index);
        }
        for (index, id) in AssetId::ALL.into_iter().enumerate() {
            assert_eq!(id as usize, index);
        }
    }
}
