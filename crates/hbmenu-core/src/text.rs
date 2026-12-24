// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Text with the fonts of the console, placed as nx-hbmenu places it with FreeType.

use alloc::collections::BTreeMap;
use alloc::vec::Vec;

use libm::roundf;
use stb_truetype::{Font as Outlines, FontFile, PixelBox};

use crate::canvas::{Canvas, HEIGHT, WIDTH};
use crate::color::Color;

/// The sizes of text, named after the fonts that the menu once had.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Font {
    #[default]
    Regular14,
    Regular18,
    Medium20,
    Scale7,
    Medium30,
}

impl Font {
    /// Pixels in the em square: a size in points at 300 dots per inch, in 26.6 fixed point.
    fn pixels(self) -> f32 {
        let points = match self {
            Self::Regular14 => 4,
            Self::Regular18 => 5,
            Self::Medium20 => 6,
            Self::Scale7 => 7,
            Self::Medium30 => 8,
        };
        ((points * 64 * 300 + 36) / 72) as f32 / 64.0
    }
}

struct Face {
    file: FontFile<'static>,
    /// The font wants whole pixels in its em square, a flag of its header.
    whole_pixels: bool,
}

impl Face {
    fn pixels(&self, font: Font) -> f32 {
        if self.whole_pixels {
            roundf(font.pixels())
        } else {
            font.pixels()
        }
    }

    fn line_height(&self, font: Font) -> u32 {
        let outlines = self.file.font();
        let units = i32::from(outlines.ascent()) - i32::from(outlines.descent())
            + i32::from(outlines.line_gap());
        let scale = self.file.scale_for_em(self.pixels(font));
        roundf(units as f32 * scale).max(0.0) as u32
    }
}

struct Glyph {
    face: usize,
    area: PixelBox,
    advance: u32,
    coverage: Vec<u8>,
}

/// The faces of the console, the preferred one first.
#[derive(Default)]
pub struct Fonts {
    faces: Vec<Face>,
    glyphs: BTreeMap<(Font, char), Option<Glyph>>,
}

fn wants_whole_pixels(data: &[u8]) -> bool {
    let u16_at = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
    let tables = u16_at(4).unwrap_or(0);
    (0..usize::from(tables))
        .map(|index| 12 + index * 16)
        .find(|&record| data.get(record..record + 4) == Some(b"head"))
        .and_then(|record| {
            let offset = data.get(record + 8..record + 12)?.try_into().ok()?;
            u16_at(u32::from_be_bytes(offset) as usize + 16)
        })
        .is_some_and(|flags| flags & 8 != 0)
}

impl Fonts {
    /// Takes the content of a font file. Returns whether it could be read.
    pub fn add(&mut self, data: Vec<u8>) -> bool {
        let whole_pixels = wants_whole_pixels(&data);
        let Ok(file) = FontFile::parse(data, 0) else {
            return false;
        };
        self.faces.push(Face { file, whole_pixels });
        self.glyphs.clear();
        true
    }

    fn load(faces: &[Face], font: Font, character: char) -> Option<Glyph> {
        let (face, outlines, index) = faces.iter().enumerate().find_map(|(face, data)| {
            let outlines: Outlines<'_> = data.file.font();
            let index = outlines.glyph_index(character);
            (index != 0).then_some((face, outlines, index))
        })?;
        let scale = faces[face].file.scale_for_em(faces[face].pixels(font));
        let area = outlines.pixel_box(index, scale);
        let size = i64::from(area.width) * i64::from(area.height);
        // A broken font must not ask for all the memory.
        let coverage = if (1..=1 << 16).contains(&size) {
            outlines.coverage(index, scale, area)
        } else {
            Vec::new()
        };
        Some(Glyph {
            face,
            area,
            advance: roundf(f32::from(outlines.advance(index)) * scale).max(0.0) as u32,
            coverage,
        })
    }

    /// The glyph for a character, or for `?` if no face has it.
    fn glyph(&mut self, font: Font, character: char) -> Option<&Glyph> {
        let faces = &self.faces;
        let mut shown = character;
        if self
            .glyphs
            .entry((font, shown))
            .or_insert_with(|| Self::load(faces, font, shown))
            .is_none()
        {
            shown = '?';
            self.glyphs
                .entry((font, shown))
                .or_insert_with(|| Self::load(faces, font, shown));
        }
        self.glyphs.get(&(font, shown))?.as_ref()
    }

    /// The width of the longest line, and the height of all lines but the last one.
    pub fn measure(&mut self, font: Font, text: &str) -> (u32, u32) {
        let (mut x, mut width, mut height) = (0u32, 0u32, 0u32);
        let mut face = 0;
        for character in text.chars() {
            if character == '\n' {
                x = 0;
                if let Some(face) = self.faces.get(face) {
                    height = height.saturating_add(face.line_height(font));
                }
                continue;
            }
            let Some(glyph) = self.glyph(font, character) else {
                continue;
            };
            face = glyph.face;
            x = x.saturating_add(glyph.advance);
            width = width.max(x);
        }
        (width, height)
    }

    /// Where text has to start to end at `x`.
    pub fn align_right(&mut self, font: Font, x: i32, text: &str) -> i32 {
        x.wrapping_sub(self.measure(font, text).0 as i32)
    }

    /// Where text has to start to be centered at `x`.
    pub fn align_center(&mut self, font: Font, x: i32, text: &str) -> i32 {
        x.wrapping_sub((self.measure(font, text).0 >> 1) as i32)
    }

    /// Draws text whose first baseline starts at `x`, `y`.
    pub fn draw(
        &mut self,
        canvas: &mut Canvas,
        font: Font,
        x: i32,
        y: i32,
        color: Color,
        text: &str,
    ) {
        self.draw_truncated(canvas, font, x, y, color, text, 0);
    }

    /// Like [`draw`](Self::draw), but goes on with `...` once the text is `max_width` wide, or
    /// ends. No limit if `max_width` is 0.
    #[allow(clippy::too_many_arguments)]
    pub fn draw_truncated(
        &mut self,
        canvas: &mut Canvas,
        font: Font,
        x: i32,
        y: i32,
        color: Color,
        text: &str,
        max_width: i32,
    ) {
        let (start, mut x, mut y) = (x, x, y);
        let mut limit = max_width;
        let mut characters = text.chars();
        let mut face = 0;
        while !characters.as_str().is_empty() {
            if limit != 0 && x.wrapping_sub(start) as u32 >= limit as u32 {
                characters = "...".chars();
                limit = 0;
            }
            let Some(character) = characters.next() else {
                break;
            };
            if character == '\n' {
                if limit != 0 {
                    characters = "...".chars();
                    limit = 0;
                    continue;
                }
                x = start;
                if let Some(face) = self.faces.get(face) {
                    y = y.saturating_add(face.line_height(font) as i32);
                }
                continue;
            }
            // Nothing further right or down can be seen.
            if y >= HEIGHT + 256 {
                break;
            }
            let Some(glyph) = self.glyph(font, character) else {
                continue;
            };
            face = glyph.face;
            let left = x.wrapping_add(glyph.area.left);
            let top = y.wrapping_add(glyph.area.top);
            if x < WIDTH + 256 && !glyph.coverage.is_empty() {
                let rows = glyph.coverage.chunks_exact(glyph.area.width as usize);
                for (row, line) in (0..).zip(rows) {
                    for (column, &alpha) in (0..).zip(line) {
                        if alpha != 0 {
                            canvas.blend(
                                left.wrapping_add(column),
                                top.wrapping_add(row),
                                color.with_alpha(alpha),
                            );
                        }
                    }
                }
            }
            x = x.wrapping_add(glyph.advance as i32);
        }
    }
}
