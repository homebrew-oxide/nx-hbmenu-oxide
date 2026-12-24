// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Draws a frame.

use alloc::string::String;

use libm::{fabs, floorf, fmod};

use crate::app::{App, Mode};
use crate::assets::AssetId;
use crate::canvas::{Canvas, HEIGHT, WIDTH, columns, rows};
use crate::color::Color;
use crate::entry::{ABI_REVISION, Entry, EntryType};
use crate::lang::Text;
use crate::storage::Storage;
use crate::theme::{Id, Preset, truncated};

/// The version of nx-hbmenu that this one behaves like.
pub const VERSION: &str = "v3.6.1";

/// What the screen shows of the console.
#[derive(Clone, Debug, Default)]
pub struct Status {
    /// Hours, minutes and seconds of the local time.
    pub time: (u8, u8, u8),
    /// The charge in percent and whether a charger is there, if the battery can be read.
    pub battery: Option<(u32, bool)>,
    /// The icon for the network, once it is known.
    pub network: Option<AssetId>,
    /// Degrees Celsius inside of the console, once known.
    pub temperature: Option<i32>,
    pub applet_mode: bool,
    pub loader_info: Option<String>,
}

const SHADOW_SIZE: i32 = 4;

fn shadow(row: i32) -> Color {
    let alpha = 80.0 * (1.0 - f64::from(row as f32 / SHADOW_SIZE as f32));
    Color::rgba(0, 0, 0, alpha as u8)
}

/// A sine with low precision, over a phase that starts at -pi.
fn approx_sin(x: f32) -> f32 {
    let x = (fmod(f64::from(x), core::f64::consts::TAU) - core::f64::consts::PI) as f32;
    let x = f64::from(x);
    let curve = 0.405_284_735 * x * x;
    let curve = if x < 0.0 { curve } else { -curve };
    (1.273_239_54 * x + curve) as f32
}

/// How far the pulse of the selection is, from 0 to 1.
fn pulse(timer: f64) -> f32 {
    (fabs(fmod(timer, 1.0) - 0.5) / 0.5).max(0.0) as f32
}

fn towards(from: Color, to: Color, weight: f32) -> Color {
    let channel =
        |from: u8, to: u8| (f32::from(from) + (f32::from(to) - f32::from(from)) * weight) as u8;
    Color::rgb(
        channel(from.r, to.r),
        channel(from.g, to.g),
        channel(from.b, to.b),
    )
}

/// The number of pixels of a rectangle of a theme that can matter.
fn span(start: i32, end: i32) -> i32 {
    end.saturating_sub(start)
}

impl<S: Storage> App<S> {
    /// Draws the whole screen and moves the animations on.
    pub fn draw(&mut self, canvas: &mut Canvas, status: &Status) {
        self.draw_background(canvas);
        self.timer += 0.05;
        self.draw_header(canvas, status);
        if self.list.entries.is_empty() || self.mode == Mode::Netloader {
            if self.mode != Mode::Netloader {
                let text = self.language.text(Text::NoAppsFoundMsg);
                self.draw_at(canvas, Id::InfoMsg, self.theme.text, text);
            }
            self.draw_buttons(canvas, true);
        } else {
            self.draw_list(canvas);
        }
        let layout = *self.theme.layout(Id::MenuPath);
        if layout.visible {
            self.fonts.draw_truncated(
                canvas,
                layout.font,
                layout.start[0],
                layout.start[1],
                self.theme.text,
                &self.list.path,
                layout.size[0],
            );
        }
        self.draw_message(canvas);
    }

    fn draw_at(&mut self, canvas: &mut Canvas, id: Id, color: Color, text: &str) {
        let layout = self.theme.layout(id);
        if layout.visible {
            let [x, y] = layout.start;
            self.fonts.draw(canvas, layout.font, x, y, color, text);
        }
    }

    fn draw_background(&mut self, canvas: &mut Canvas) {
        let bottom = [Id::FrontWave, Id::MiddleWave, Id::BackWave]
            .map(|id| self.theme.layout(id))
            .iter()
            .find(|wave| wave.visible && (0..=HEIGHT - 10).contains(&wave.size[1]))
            .map_or(HEIGHT, |wave| HEIGHT - wave.size[1] + 10);
        for y in 0..bottom {
            for x in 0..WIDTH {
                canvas.set(x, y, self.theme.background);
            }
        }
        let layout = *self.theme.layout(Id::BackgroundImage);
        if layout.visible
            && let Some(picture) = self.theme.picture(AssetId::BackgroundImage)
        {
            let [x, y] = layout.start;
            let height = picture.height.min(bottom);
            canvas.image(x, y, picture.width, height, picture.channels, &picture.data);
        }
        let waves = [
            (Id::BackWave, self.theme.back_wave, 0.0, 3.0),
            (Id::MiddleWave, self.theme.middle_wave, 2.0, 3.5),
            (Id::FrontWave, self.theme.front_wave, 4.0, -2.5),
        ];
        for (id, color, phase, speed) in waves {
            let layout = self.theme.layout(id);
            if layout.visible && (0..=HEIGHT).contains(&layout.size[1]) {
                let front = id == Id::FrontWave;
                let level = HEIGHT - layout.size[1];
                self.draw_wave(canvas, front, color, level, phase, speed);
            }
        }
    }

    fn draw_wave(
        &self,
        canvas: &mut Canvas,
        front: bool,
        color: Color,
        level: i32,
        phase: f32,
        speed: f32,
    ) {
        let timer = self.timer as f32;
        for x in 0..WIDTH {
            let angle = f64::from(x as f32 * speed) / 1280.0 + f64::from(timer) + f64::from(phase);
            let top = (f64::from(approx_sin(angle as f32)) * 10.0 + f64::from(level)) as f32;
            for y in top as i32..HEIGHT {
                if !front && y as f32 > top + 30.0 {
                    break;
                }
                if y < 0 {
                    continue;
                }
                let alpha = y as f32 - top;
                let new = if self.theme.wave_blending {
                    canvas.get(x, y).mix(color, alpha.clamp(0.0, 1.0) * 0.3)
                } else if alpha >= 0.3 {
                    if front {
                        self.gradient[y as usize]
                    } else {
                        color
                    }
                } else {
                    // The edge is smoothed.
                    color.mix(canvas.get(x, y), alpha.abs())
                };
                canvas.set(x, y, new);
            }
        }
    }

    fn icon(&mut self, canvas: &mut Canvas, id: AssetId, x: i32, y: i32) {
        if let Some(picture) = self.theme.picture(id) {
            canvas.icon(
                x,
                y,
                picture.width,
                picture.height,
                &picture.data,
                self.theme.text,
            );
        }
    }

    /// The logo, the version, the status and what the loader says.
    fn draw_header(&mut self, canvas: &mut Canvas, status: &Status) {
        let color = self.theme.text;
        let layout = *self.theme.layout(Id::Logo);
        let logo = match self.theme.preset {
            Preset::Dark => AssetId::LogoDark,
            Preset::Light => AssetId::LogoLight,
        };
        if layout.visible
            && let Some(picture) = self.theme.picture(logo)
        {
            let [x, y] = layout.start;
            let (width, height) = (picture.width, picture.height);
            match self.theme.logo {
                None => canvas.image(x, y, width, height, picture.channels, &picture.data),
                Some(tint) => canvas.icon(x, y, width, height, &picture.data, tint),
            }
        }
        self.draw_at(canvas, Id::HbmenuVersion, color, VERSION);

        let (hours, minutes, seconds) = status.time;
        let time = alloc::format!("{hours:02}:{minutes:02}:{seconds:02}");
        let layout = *self.theme.layout(Id::Status);
        let status_x = self.fonts.align_right(layout.font, layout.start[0], &time);
        if layout.visible {
            let y = layout.start[1];
            self.fonts
                .draw(canvas, layout.font, status_x, y, color, &time);
        }

        if let Some((charge, charging)) = status.battery {
            let text = alloc::format!("{}%", charge.min(100));
            let layout = *self.theme.layout(Id::BatteryCharge);
            if layout.visible {
                let x = self.fonts.align_right(layout.font, layout.start[0], &text);
                let y = layout.start[1];
                self.fonts.draw(canvas, layout.font, x, y, color, &text);
            }
            for (id, asset, shown) in [
                (Id::BatteryIcon, AssetId::BatteryIcon, true),
                (Id::ChargingIcon, AssetId::ChargingIcon, charging),
            ] {
                let layout = *self.theme.layout(id);
                if layout.visible && shown {
                    self.icon(canvas, asset, layout.start[0], layout.start[1]);
                }
            }
        }

        let layout = *self.theme.layout(Id::NetworkIcon);
        if let Some(network) = status.network
            && layout.visible
        {
            let [x, y] = layout.start;
            let x = if layout.relative {
                status_x.wrapping_add(x)
            } else {
                x
            };
            self.icon(canvas, network, x, y);
        }
        if let Some(temperature) = status.temperature {
            let text = alloc::format!("{temperature}\u{b0}C");
            self.draw_at(canvas, Id::Temperature, color, &text);
        }

        let layout = *self.theme.layout(Id::AttentionText);
        if status.applet_mode && layout.visible {
            let text = self.language.text(Text::AppletMode);
            let right = self.fonts.align_right(layout.font, status_x, text);
            let [x, y] = layout.start;
            let x = if layout.relative {
                right.wrapping_add(x)
            } else {
                x
            };
            self.fonts
                .draw(canvas, layout.font, x, y, self.theme.attention_text, text);
        }

        let layout = *self.theme.layout(Id::LoaderInfo);
        if let Some(info) = &status.loader_info
            && layout.visible
        {
            // The name of the loader is right of the logo, whatever follows it.
            let x = match info.find(' ') {
                Some(space) => {
                    let name = truncated(&info[..=space], 63);
                    self.fonts.align_right(layout.font, layout.end[0], &name)
                }
                None => layout.start[0],
            };
            let y = layout.start[1];
            self.fonts.draw(canvas, layout.font, x, y, color, info);
        }
    }

    /// Draws a button or its label and returns where, which later ones can count from.
    fn draw_button(
        &mut self,
        canvas: &mut Canvas,
        id: Id,
        base: [i32; 2],
        offset: [i32; 2],
        text: &str,
        right_aligned: bool,
    ) -> [i32; 2] {
        let layout = *self.theme.layout(id);
        let [mut x, y] = if layout.relative {
            [
                base[0].wrapping_add(offset[0]),
                base[1].wrapping_add(offset[1]),
            ]
        } else {
            offset
        };
        if right_aligned {
            x = self.fonts.align_right(layout.font, x, text);
        }
        self.places[id as usize].at = [x, y];
        if layout.visible {
            let (width, height) = self.fonts.measure(layout.font, text);
            self.places[id as usize].text_size = [width, height];
            self.fonts
                .draw(canvas, layout.font, x, y, self.theme.text, text);
        }
        [x, y]
    }

    /// The buttons from the right to the left of B, or of A without B.
    fn draw_buttons(&mut self, canvas: &mut Canvas, empty: bool) -> [i32; 2] {
        let mut base = self.theme.layout(Id::ButtonA).start;
        if self.list.path != "sdmc:/" {
            let layout = *self.theme.layout(Id::ButtonBText);
            let offset = if empty { layout.end } else { layout.start };
            let back = self.language.text(Text::ActionsBack);
            base = self.draw_button(canvas, Id::ButtonBText, base, offset, back, false);
            let offset = self.theme.layout(Id::ButtonB).start;
            let glyph = self.theme.button_b.clone();
            base = self.draw_button(canvas, Id::ButtonB, base, offset, &glyph, false);
        }
        if self.mode == Mode::Programs {
            let netloader = self.language.text(Text::NetLoader);
            let themes = self.language.text(Text::ThemeMenu);
            let y = self.theme.button_y.clone();
            let minus = self.theme.button_minus.clone();
            for (id, text, right) in [
                (Id::ButtonYText, netloader, true),
                (Id::ButtonY, y.as_str(), false),
                (Id::ButtonMText, themes, true),
                (Id::ButtonM, minus.as_str(), false),
            ] {
                let offset = self.theme.layout(id).start;
                base = self.draw_button(canvas, id, base, offset, text, right);
            }
        }
        base
    }

    /// Moves the list towards the selection, or on after a swipe.
    fn scroll(&mut self) {
        let shown = self.theme.layout(Id::MenuListTiles).end[0];
        let step = self.theme.layout(Id::MenuList).end[0];
        let count = self.list.entries.len() as i32;
        let list = &mut self.list;
        if list.slide_speed == 0 {
            if count > shown {
                let current = i32::try_from(list.current).unwrap_or(i32::MAX);
                let selection = current.saturating_neg().saturating_mul(step) as f32;
                let end = (count - shown).saturating_neg().saturating_mul(step) as f32;
                let wanted = selection.max(end).min(0.0) as i32;
                list.x = list.x.saturating_add(self.scroll_speed);
                self.scroll_speed = self
                    .scroll_speed
                    .saturating_add(wanted.saturating_sub(list.x) / 3)
                    / 2;
            } else {
                list.x = 0;
                self.scroll_speed = 0;
            }
        } else {
            list.x = list.x.saturating_add(list.slide_speed);
            if list.slide_speed.unsigned_abs() > 2 {
                // Much faster outside of the list.
                let outside = list.x > 0 || list.x < count.saturating_neg().saturating_mul(step);
                let factor = if outside { 0.5 } else { 0.9 };
                list.slide_speed = (list.slide_speed as f32 * factor) as i32;
            } else {
                list.slide_speed = 0;
            }
            let entries = -(list.x as f32 / step as f32);
            let nearest = floorf(entries.abs() + 0.5).copysign(entries);
            list.current = nearest.max(0.0).min(count as f32) as usize;
        }
    }

    fn draw_list(&mut self, canvas: &mut Canvas) {
        self.scroll();
        let layout = *self.theme.layout(Id::MenuList);
        let entries = core::mem::take(&mut self.list.entries);
        let current = self.list.current;
        for (index, entry) in entries.iter().enumerate() {
            let offset = (index as i32).saturating_mul(layout.end[0]);
            let start = layout.start[0].saturating_add(offset);
            let x = start.saturating_add(self.list.x);
            if start >= WIDTH.saturating_sub(self.list.x) {
                break;
            }
            let active = index == current;
            if !active
                && x < layout.start[0]
                    .saturating_add(layout.end[0])
                    .saturating_neg()
            {
                continue;
            }
            self.draw_entry(canvas, entry, x, active);
        }
        self.list.entries = entries;
        let selected = self
            .list
            .selected()
            .map(|entry| (entry.kind, entry.starred));

        let layout = *self.theme.layout(Id::MenuTypeMsg);
        if layout.visible && self.mode == Mode::Themes {
            let text = self.language.text(Text::ThemeMenu);
            let x = self.fonts.align_right(layout.font, layout.start[0], text);
            let y = layout.start[1];
            self.fonts
                .draw(canvas, layout.font, x, y, self.theme.text, text);
        }

        if let Some((kind, _)) = selected {
            let action = self.language.text(match kind {
                EntryType::Theme => Text::ActionsApply,
                EntryType::Folder => Text::ActionsOpen,
                EntryType::File | EntryType::Other => Text::ActionsLaunch,
            });
            let offset = self.theme.layout(Id::ButtonAText).start;
            let base = self.draw_button(canvas, Id::ButtonAText, [0, 0], offset, action, false);
            let offset = self.theme.layout(Id::ButtonA).start;
            let glyph = self.theme.button_a.clone();
            self.draw_button(canvas, Id::ButtonA, base, offset, &glyph, false);
        }

        let base = self.draw_buttons(canvas, false);

        if let Some((kind, starred)) = selected
            && kind != EntryType::Theme
        {
            let label = self.language.text(if starred {
                Text::ActionsUnstar
            } else {
                Text::ActionsStar
            });
            let offset = self.theme.layout(Id::ButtonXText).start;
            let base = self.draw_button(canvas, Id::ButtonXText, base, offset, label, true);
            let offset = self.theme.layout(Id::ButtonX).start;
            let glyph = self.theme.button_x.clone();
            self.draw_button(canvas, Id::ButtonX, base, offset, &glyph, false);
        }
    }

    /// One tile of the list, and for the selected one the large icon and the texts about it.
    fn draw_entry(&mut self, canvas: &mut Canvas, entry: &Entry, x: i32, active: bool) {
        let layout = *self.theme.layout(Id::MenuList);
        let y = layout.start[1];
        let end_y = y.saturating_add(layout.size[1]);
        let end_x = x.saturating_add(layout.size[0]);

        let (color, side, edge) = if active {
            let color = towards(
                self.theme.highlight,
                self.theme.highlight_edge,
                pulse(self.timer),
            );
            (color, 6, 5)
        } else {
            (self.theme.border, 4, 3)
        };
        let left = x.saturating_sub(side);
        let right = end_x.saturating_add(side);

        // The lines above and below, four pixels at a time, with a shadow under the tile.
        let skipped = if left < -3 { (-3 - left) / 4 } else { 0 };
        let mut at = left.saturating_add(skipped * 4);
        while at < right.min(WIDTH) {
            for line in 1..=edge {
                canvas.set4(at, y.saturating_sub(line), color);
            }
            for line in 0..=edge {
                canvas.set4(at, end_y.saturating_add(line), color);
            }
            let first = if active { 6 } else { 4 };
            for row in 0..SHADOW_SIZE {
                if at >= left + row && at < right - row {
                    for column in at..at + 4 {
                        canvas.blend(column, end_y.saturating_add(first + row), shadow(row));
                    }
                }
            }
            at += 4;
        }
        let top = y.saturating_sub(edge);
        for row in rows(top, span(top, end_y.saturating_add(edge))) {
            for line in 0..=side {
                if line <= 4 || active {
                    canvas.set(x.saturating_sub(line), row, color);
                }
            }
            for line in 0..side {
                canvas.set(end_x.saturating_add(line), row, color);
            }
        }
        let mut column = x.saturating_add(if x < -3 { (-3 - x) / 4 * 4 } else { 0 });
        while column < end_x.min(WIDTH) {
            for row in rows(y, span(y, end_y)) {
                canvas.set4(column, row, self.theme.border);
            }
            column += 4;
        }

        let icon = entry.icon.clone().unwrap_or_else(|| {
            match entry.kind {
                EntryType::Folder => &self.folder_icon,
                EntryType::Theme => &self.theme_icon,
                EntryType::File | EntryType::Other => &self.invalid_icon,
            }
            .clone()
        });
        let small = *self.theme.layout(Id::MenuListIcon);
        canvas.image(
            x.saturating_add(small.start[0]),
            y.saturating_add(small.start[1]),
            small.size[0],
            small.size[1],
            3,
            &icon.small,
        );

        let large = *self.theme.layout(Id::MenuActiveEntryIcon);
        if active && large.visible {
            let [left, top] = large.start;
            let [width, height] = large.size;
            canvas.image(left, top, width, height, 3, &icon.large);
            let bottom = top.saturating_add(height);
            for row in 0..SHADOW_SIZE {
                // Narrower by one pixel on the left and on the right for each row further down.
                let length = (width - row * 2 + 1).min(width - row);
                for column in columns(left.saturating_add(row), length) {
                    canvas.blend(column, bottom.saturating_add(row), shadow(row));
                }
            }
        }

        let star = if entry.starred && entry.kind != EntryType::Theme {
            self.theme.star_on.as_str()
        } else {
            ""
        };
        let name = truncated(&alloc::format!("{star}{}", entry.name), 1022);
        let label = *self.theme.layout(Id::MenuListName);
        self.fonts.draw_truncated(
            canvas,
            label.font,
            x.saturating_add(label.start[0]),
            y.saturating_add(label.start[1]),
            self.theme.border_text,
            &name,
            label.size[0],
        );

        if !active {
            return;
        }
        let color = self.theme.text;
        let layout = *self.theme.layout(Id::MenuActiveEntryName);
        if layout.visible {
            let [left, top] = layout.start;
            self.fonts
                .draw_truncated(canvas, layout.font, left, top, color, &name, layout.size[0]);
        }
        if entry.kind == EntryType::Folder {
            return;
        }
        for (id, text, value) in [
            (
                Id::MenuActiveEntryAuthor,
                Text::AppInfoAuthor,
                &entry.author,
            ),
            (
                Id::MenuActiveEntryVersion,
                Text::AppInfoVersion,
                &entry.version,
            ),
        ] {
            let line = alloc::format!("{}: {value}", self.language.text(text));
            self.draw_at(canvas, id, color, &line);
        }
        if entry.kind != EntryType::Theme && entry.abi_revision < ABI_REVISION {
            let text = self.language.text(Text::RecompileWarning);
            self.draw_at(
                canvas,
                Id::MenuActiveEntryRecompileWarning,
                self.theme.attention_text,
                text,
            );
        }
    }

    fn draw_message(&mut self, canvas: &mut Canvas) {
        let Some(message) = self.message.take() else {
            return;
        };
        let highlight = towards(
            self.theme.highlight,
            Color::rgb(255, 255, 255),
            pulse(self.timer),
        );
        let (width, height) = (message.width, message.height);
        let start_x = WIDTH / 2 - width / 2;
        let start_y = HEIGHT / 2 - height / 2;
        let separator = message.separator_row;

        // Darken the background.
        for y in 0..HEIGHT {
            for x in 0..WIDTH {
                canvas.blend(x, y, Color::rgba(0, 0, 0, 100));
            }
        }
        for y in 0..height {
            for x in 0..width {
                let mut color = if y == separator {
                    message.separator
                } else {
                    message.background
                };
                match &self.transfer {
                    None => {
                        let border = 6;
                        let side = (x < border || x >= width - border) && y > separator;
                        let under = y > separator && y <= separator.saturating_add(border);
                        if side || under || y >= height - border {
                            color = highlight;
                        }
                    }
                    Some(transfer) => {
                        if let Some(progress) = transfer.progress
                            && y > separator
                            && x < (progress * width as f32) as i32
                        {
                            color = self.theme.progress_bar;
                        }
                    }
                }
                canvas.blend(start_x + x, start_y + y, color);
            }
        }

        let regular = crate::text::Font::Regular18;
        let medium = crate::text::Font::Medium20;
        let color = self.theme.text;
        let text = self
            .transfer
            .as_ref()
            .map_or(message.text.as_str(), |transfer| transfer.text.as_str());
        let (text_width, text_height) = self.fonts.measure(regular, text);
        let x = self.fonts.align_center(regular, start_x + width / 2, text);
        if (text_width as i64) < i64::from(width) && i64::from(text_height) < i64::from(separator) {
            let y = start_y + (separator - text_height as i32) / 2;
            self.fonts.draw(canvas, regular, x, y, color, text);
        }

        let bottom = self.theme.layout(Id::MsgBoxBottomText).start[1];
        let y = (start_y + height).saturating_add(bottom);
        match &self.transfer {
            None => {
                let ok = self.language.text(Text::MsgBoxOk);
                let x = self.fonts.align_center(medium, start_x + width / 2, ok);
                self.fonts.draw(canvas, medium, x, y, color, ok);
            }
            Some(transfer) => {
                if let Some(progress) = transfer.progress {
                    let text = alloc::format!("{:.2}%", progress * 100.0);
                    let x = self.fonts.align_center(regular, start_x + width / 2, &text);
                    self.fonts.draw(canvas, regular, x, y, color, &text);
                }
            }
        }

        for row in 0..SHADOW_SIZE {
            for x in start_x + row..(start_x + width - row + 1).min(start_x + width) {
                canvas.blend(x, start_y + height + row, shadow(row));
            }
        }
        self.message = Some(message);
    }
}
