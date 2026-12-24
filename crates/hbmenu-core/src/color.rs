// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    pub const fn with_alpha(self, a: u8) -> Self {
        Self { a, ..self }
    }

    /// A mix of the two colors by the weight of `to`, for each of red, green and blue.
    pub fn mix(self, to: Self, weight: f32) -> Self {
        let channel =
            |from: u8, to: u8| (f32::from(from) * (1.0 - weight) + f32::from(to) * weight) as u8;
        Self::rgb(
            channel(self.r, to.r),
            channel(self.g, to.g),
            channel(self.b, to.b),
        )
    }
}
