// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The texts of the menu in the languages of the console.

use alloc::string::String;
use core::fmt::{Display, Write};

mod table;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Text {
    Loading,
    AppletMode,
    DefaultPublisher,
    NroNotFound,
    NoAppsFoundMsg,
    LastLoadResult,
    AppLaunchError,
    AppInfoAuthor,
    AppInfoVersion,
    ActionsLaunch,
    ActionsOpen,
    ActionsBack,
    ActionsApply,
    ActionsStar,
    ActionsUnstar,
    MsgBoxOk,
    NetLoader,
    NetLoaderOffline,
    NetLoaderActive,
    NetLoaderTransferring,
    ThemeMenu,
    ThemeNotApplied,
    DefaultThemeName,
    RecompileWarning,
}

/// A language of the console, by the number that the settings service gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Language(pub u32);

impl Language {
    pub const ENGLISH: Self = Self(1);

    fn column(self) -> usize {
        // Japanese to Portuguese and Russian come first, then traditional Chinese and the
        // regional forms that share a text.
        match self.0 {
            0..=10 => self.0 as usize,
            11 | 16 => 11,
            13 => 2,
            14 => 5,
            15 => 6,
            _ => 1,
        }
    }

    pub fn text(self, text: Text) -> &'static str {
        let row = &table::TABLE[text as usize].1;
        row[self.column()].or(row[1]).unwrap_or_default()
    }
}

/// Puts the values into the `%` places of a text, in order. The texts use `%s`, `%d`, `%lu` and
/// `%zu`.
pub fn format(template: &str, values: &[&dyn Display]) -> String {
    let mut out = String::new();
    let mut values = values.iter();
    let mut rest = template;
    while let Some(at) = rest.find('%') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let spec = ["s", "d", "lu", "zu"]
            .into_iter()
            .find(|spec| rest.starts_with(spec));
        match spec.and_then(|spec| Some((spec, values.next()?))) {
            Some((spec, value)) => {
                let _ = write!(out, "{value}");
                rest = &rest[spec.len()..];
            }
            None => out.push('%'),
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_text_is_at_its_place() {
        for (index, (text, row)) in table::TABLE.iter().enumerate() {
            assert_eq!(*text as usize, index);
            assert!(row[1].is_some(), "{text:?} has no English text");
        }
    }

    #[test]
    fn languages_of_the_console() {
        assert_eq!(Language(3).text(Text::ActionsBack), "Zurück");
        assert_eq!(Language(14).text(Text::Loading), "Cargando…");
        assert_eq!(Language(16).text(Text::Loading), "載入中…");
        assert_eq!(Language(17).text(Text::Loading), "Loading…");
        // German has no text for this.
        assert_eq!(Language(3).text(Text::AppletMode), "● Applet Mode ●");
    }

    #[test]
    fn values_fill_the_places() {
        assert_eq!(
            format("%zu of %zu KiB, %lu %", &[&1, &2, &3]),
            "1 of 2 KiB, 3 %"
        );
    }
}
