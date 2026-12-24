// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The pictures of the menu, which a theme can replace.

use alloc::borrow::Cow;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssetId {
    BatteryIcon,
    ChargingIcon,
    FolderIcon,
    InvalidIcon,
    LogoDark,
    LogoLight,
    ThemeIconDark,
    ThemeIconLight,
    AirplaneIcon,
    WifiNoneIcon,
    Wifi1Icon,
    Wifi2Icon,
    Wifi3Icon,
    EthIcon,
    EthNoneIcon,
    BackgroundImage,
}

pub const COUNT: usize = 16;

/// A picture with 3 or 4 bytes for each pixel.
#[derive(Clone, Debug)]
pub struct Picture {
    pub width: i32,
    pub height: i32,
    pub channels: usize,
    pub data: Cow<'static, [u8]>,
}

impl AssetId {
    pub const ALL: [Self; COUNT] = [
        Self::BatteryIcon,
        Self::ChargingIcon,
        Self::FolderIcon,
        Self::InvalidIcon,
        Self::LogoDark,
        Self::LogoLight,
        Self::ThemeIconDark,
        Self::ThemeIconLight,
        Self::AirplaneIcon,
        Self::WifiNoneIcon,
        Self::Wifi1Icon,
        Self::Wifi2Icon,
        Self::Wifi3Icon,
        Self::EthIcon,
        Self::EthNoneIcon,
        Self::BackgroundImage,
    ];

    /// The name of the picture in the `assets` group of a theme.
    pub fn key(self) -> &'static str {
        match self {
            Self::BatteryIcon => "battery_icon",
            Self::ChargingIcon => "charging_icon",
            Self::FolderIcon => "folder_icon",
            Self::InvalidIcon => "invalid_icon",
            // A theme cannot replace the logos.
            Self::LogoDark => "",
            Self::LogoLight => "",
            Self::ThemeIconDark => "theme_icon_dark",
            Self::ThemeIconLight => "theme_icon_light",
            Self::AirplaneIcon => "airplane_icon",
            Self::WifiNoneIcon => "wifi_none_icon",
            Self::Wifi1Icon => "wifi1_icon",
            Self::Wifi2Icon => "wifi2_icon",
            Self::Wifi3Icon => "wifi3_icon",
            Self::EthIcon => "eth_icon",
            Self::EthNoneIcon => "eth_none_icon",
            Self::BackgroundImage => "background_image",
        }
    }

    pub fn channels(self) -> usize {
        match self {
            Self::FolderIcon
            | Self::InvalidIcon
            | Self::ThemeIconDark
            | Self::ThemeIconLight
            | Self::BackgroundImage => 3,
            _ => 4,
        }
    }

    /// The picture of the menu itself. There is no background image.
    pub fn builtin(self) -> Option<Picture> {
        macro_rules! picture {
            ($name:literal, $width:literal, $height:literal) => {{
                const DATA: &[u8] = include_bytes!(concat!("../../../assets/", $name, ".bin"));
                const _: () = assert!(
                    DATA.len() == $width * $height * 3 || DATA.len() == $width * $height * 4
                );
                ($width, $height, DATA)
            }};
        }
        let (width, height, data) = match self {
            Self::BatteryIcon => picture!("battery_icon", 24, 24),
            Self::ChargingIcon => picture!("charging_icon", 24, 24),
            Self::FolderIcon => picture!("folder_icon", 256, 256),
            Self::InvalidIcon => picture!("invalid_icon", 256, 256),
            Self::LogoDark => picture!("hbmenu_logo_dark", 140, 60),
            Self::LogoLight => picture!("hbmenu_logo_light", 140, 60),
            Self::ThemeIconDark => picture!("theme_icon_dark", 256, 256),
            Self::ThemeIconLight => picture!("theme_icon_light", 256, 256),
            Self::AirplaneIcon => picture!("airplane_icon", 24, 24),
            Self::WifiNoneIcon => picture!("wifi_none_icon", 24, 24),
            Self::Wifi1Icon => picture!("wifi1_icon", 24, 24),
            Self::Wifi2Icon => picture!("wifi2_icon", 24, 24),
            Self::Wifi3Icon => picture!("wifi3_icon", 24, 24),
            Self::EthIcon => picture!("eth_icon", 24, 24),
            Self::EthNoneIcon => picture!("eth_none_icon", 24, 24),
            Self::BackgroundImage => return None,
        };
        Some(Picture {
            width,
            height,
            channels: self.channels(),
            data: Cow::Borrowed(data),
        })
    }
}
