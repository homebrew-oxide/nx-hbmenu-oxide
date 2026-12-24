// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The homebrew menu without the console: its logic and drawing.
//!
//! The console gives [`App`] its files, fonts and input. The app draws frames into a [`Canvas`]
//! and says in [`Action`]s what the console has to do.

#![no_std]
#![forbid(unsafe_code)]

extern crate alloc;

mod app;
pub mod archive;
pub mod assets;
pub mod canvas;
pub mod color;
pub mod config;
mod draw;
pub mod entry;
pub mod image;
pub mod lang;
pub mod launch;
pub mod list;
pub mod netloader;
pub mod storage;
pub mod text;
pub mod theme;

pub use app::{Action, App, Buttons, Context, NetState, Settings, Touch};
pub use canvas::Canvas;
pub use draw::{Status, VERSION};
