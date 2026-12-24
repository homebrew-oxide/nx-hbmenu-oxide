// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Decodes and scales the pictures of icons and themes.

use alloc::vec::Vec;

use libm::powf;

fn to_linear(value: u8) -> f32 {
    let value = f32::from(value) / 255.0;
    if value <= 0.040_45 {
        value / 12.92
    } else {
        powf((value + 0.055) / 1.055, 2.4)
    }
}

fn to_srgb(value: f32) -> u8 {
    let value = if value <= 0.003_130_8 {
        value * 12.92
    } else {
        1.055 * powf(value, 1.0 / 2.4) - 0.055
    };
    (value * 255.0 + 0.5) as u8
}

/// The size in the header of a JPEG or PNG file.
fn dimensions(data: &[u8]) -> Option<(u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let word = |at: usize| Some(u32::from_be_bytes(data.get(at..at + 4)?.try_into().ok()?));
        return Some((word(16)?, word(20)?));
    }
    let mut at = 2;
    loop {
        if *data.get(at)? != 0xff {
            return None;
        }
        let marker = *data.get(at + 1)?;
        if marker == 0xff {
            at += 1;
            continue;
        }
        if marker == 0x01 || (0xd0..=0xd9).contains(&marker) {
            at += 2;
            continue;
        }
        let word = |at: usize| Some(u16::from_be_bytes(data.get(at..at + 2)?.try_into().ok()?));
        if matches!(marker, 0xc0..=0xcf) && !matches!(marker, 0xc4 | 0xc8 | 0xcc) {
            return Some((word(at + 7)?.into(), word(at + 5)?.into()));
        }
        at += 2 + usize::from(word(at + 2)?);
    }
}

fn load(data: &[u8], width: u32, height: u32, channels: usize) -> Option<Vec<u8>> {
    // Checked before decoding, which would allocate whatever the file asks for.
    if dimensions(data)? != (width, height) {
        return None;
    }
    let image = stb_image::load(data).ok()?;
    if (image.width, image.height) != (width, height) {
        return None;
    }
    let mut pixels = image.pixels;
    if channels == 3 {
        let (rgba, _) = pixels.as_chunks::<4>();
        pixels = rgba
            .iter()
            .flat_map(|&[r, g, b, a]| {
                // Transparent parts turn black, mixed in linear light as libpng does.
                [r, g, b].map(|c| match a {
                    255 => c,
                    0 => 0,
                    a => to_srgb(to_linear(c) * f32::from(a) / 255.0),
                })
            })
            .collect();
    }
    Some(pixels)
}

/// A JPEG file of exactly this size, with 3 or 4 bytes for each pixel.
pub fn jpeg(data: &[u8], width: u32, height: u32, channels: usize) -> Option<Vec<u8>> {
    data.starts_with(b"\xff\xd8")
        .then(|| load(data, width, height, channels))?
}

/// A PNG file of exactly this size, with 3 or 4 bytes for each pixel.
pub fn png(data: &[u8], width: u32, height: u32, channels: usize) -> Option<Vec<u8>> {
    data.starts_with(b"\x89PNG")
        .then(|| load(data, width, height, channels))?
}

/// Scales an image down with a filter over four pixels, with the weights of nx-hbmenu.
pub fn downscale(
    image: &[u8],
    (width, height): (usize, usize),
    (new_width, new_height): (usize, usize),
    channels: usize,
) -> Vec<u8> {
    if (width, height) == (new_width, new_height) {
        return image.to_vec();
    }
    let mut out = alloc::vec![0; new_width * new_height * channels];
    let x_scale = width as f32 / new_width as f32;
    let y_scale = height as f32 / new_height as f32;
    for y in 0..new_height {
        for x in 0..new_width {
            let (source_x, source_y) = (x as f32 * x_scale, y as f32 * y_scale);
            let (pixel_x, pixel_y) = (source_x as usize, source_y as usize);
            let (fx, fy) = (source_x - pixel_x as f32, source_y - pixel_y as f32);
            let (fx1, fy1) = (1.0 - fx, 1.0 - fy);
            let weights = [fx1 * fy1, fx * fy1, fx1 * fy, fx * fy].map(|w| (w * 256.0) as u32);
            let corners = [
                (pixel_x, pixel_y),
                (pixel_x + 1, pixel_y),
                (pixel_x, pixel_y + 1),
                (pixel_x + 1, pixel_y + 1),
            ];
            for channel in 0..channels {
                let sum: u32 = corners
                    .iter()
                    .zip(weights)
                    .map(|(&(x, y), weight)| {
                        let at = (y * width + x) * channels + channel;
                        u32::from(image.get(at).copied().unwrap_or(0)) * weight
                    })
                    .sum();
                out[(y * new_width + x) * channels + channel] = (sum >> 8) as u8;
            }
        }
    }
    out
}
