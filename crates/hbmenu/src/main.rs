// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The homebrew menu of the Nintendo Switch.

#![cfg_attr(target_os = "horizon", no_std, no_main)]
#![deny(unsafe_code)]

#[cfg(target_os = "horizon")]
extern crate alloc;

#[cfg(target_os = "horizon")]
mod card;
#[cfg(target_os = "horizon")]
mod netloader;
#[cfg(all(target_os = "horizon", feature = "test-script"))]
mod script;
#[cfg(target_os = "horizon")]
mod status;

#[cfg(target_os = "horizon")]
mod menu;

#[cfg(target_os = "horizon")]
// The entry point is exported for the startup code of `nx`.
#[allow(unsafe_code)]
mod entry {
    nx::entry!(crate::menu::main);
}

#[cfg(not(target_os = "horizon"))]
fn main() {
    eprintln!("The menu only runs on Horizon.");
}
