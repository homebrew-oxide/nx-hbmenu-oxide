// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The picture of the screen in memory.

use alloc::vec;
use alloc::vec::Vec;
use core::ops::Range;

use crate::color::Color;

pub const WIDTH: i32 = 1280;
pub const HEIGHT: i32 = 720;

/// Red, green, blue and alpha of each pixel, row after row. All coordinates may be outside of the
/// screen, where nothing is drawn.
pub struct Canvas {
    pixels: Vec<[u8; 4]>,
}

/// The columns from `start` to before `start + length` that are on the screen.
pub fn columns(start: i32, length: i32) -> Range<i32> {
    start.clamp(0, WIDTH)..start.saturating_add(length).clamp(0, WIDTH)
}

/// The rows from `start` to before `start + length` that are on the screen.
pub fn rows(start: i32, length: i32) -> Range<i32> {
    start.clamp(0, HEIGHT)..start.saturating_add(length).clamp(0, HEIGHT)
}

impl Default for Canvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Canvas {
    pub fn new() -> Self {
        Self {
            pixels: vec![[0; 4]; (WIDTH * HEIGHT) as usize],
        }
    }

    pub fn pixels(&self) -> &[[u8; 4]] {
        &self.pixels
    }

    pub fn fill(&mut self, value: u8) {
        self.pixels.fill([value; 4]);
    }

    fn at(&mut self, x: i32, y: i32) -> Option<&mut [u8; 4]> {
        if !(0..WIDTH).contains(&x) || !(0..HEIGHT).contains(&y) {
            return None;
        }
        self.pixels.get_mut((y * WIDTH + x) as usize)
    }

    pub fn get(&self, x: i32, y: i32) -> Color {
        if !(0..WIDTH).contains(&x) || !(0..HEIGHT).contains(&y) {
            return Color::default();
        }
        let [r, g, b, _] = self.pixels[(y * WIDTH + x) as usize];
        Color::rgb(r, g, b)
    }

    /// Draws over what is there, by the alpha of the color.
    pub fn blend(&mut self, x: i32, y: i32, color: Color) {
        let Some(pixel) = self.at(x, y) else { return };
        let alpha = u32::from(color.a);
        let mix = |old: u8, new: u8| {
            ((u32::from(new) * alpha + u32::from(old) * (255 - alpha)) / 255) as u8
        };
        *pixel = [
            mix(pixel[0], color.r),
            mix(pixel[1], color.g),
            mix(pixel[2], color.b),
            255,
        ];
    }

    /// Replaces the pixel. The alpha of the color has no effect.
    pub fn set(&mut self, x: i32, y: i32, color: Color) {
        if let Some(pixel) = self.at(x, y) {
            *pixel = [color.r, color.g, color.b, 255];
        }
    }

    /// Replaces four pixels in a row, or none if they do not all fit on the screen.
    pub fn set4(&mut self, x: i32, y: i32, color: Color) {
        if (0..=WIDTH - 4).contains(&x) {
            for x in x..x + 4 {
                self.set(x, y, color);
            }
        }
    }

    /// Draws an image with 3 or 4 bytes for each pixel.
    pub fn image(&mut self, x: i32, y: i32, width: i32, height: i32, channels: usize, data: &[u8]) {
        if width <= 0 {
            return;
        }
        for row in rows(y, height) {
            for column in columns(x, width) {
                let at = (i64::from(row - y) * i64::from(width) + i64::from(column - x)) as usize;
                let Some(pixel) = data.get(at * channels..(at + 1) * channels) else {
                    return;
                };
                let alpha = pixel.get(3).copied().unwrap_or(255);
                self.blend(
                    column,
                    row,
                    Color::rgba(pixel[0], pixel[1], pixel[2], alpha),
                );
            }
        }
    }

    /// Draws the shape in the alpha channel of an image with 4 bytes for each pixel.
    pub fn icon(&mut self, x: i32, y: i32, width: i32, height: i32, data: &[u8], color: Color) {
        if width <= 0 {
            return;
        }
        for row in rows(y, height) {
            for column in columns(x, width) {
                let at = (i64::from(row - y) * i64::from(width) + i64::from(column - x)) as usize;
                let Some(&alpha) = data.get(at * 4 + 3) else {
                    return;
                };
                self.blend(column, row, color.with_alpha(alpha));
            }
        }
    }
}
