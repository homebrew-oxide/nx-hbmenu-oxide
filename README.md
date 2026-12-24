# nx-hbmenu-oxide

[![Sponsor](https://img.shields.io/badge/Sponsor-DevYukine-EA4AAA?logo=githubsponsors&logoColor=white)](https://github.com/sponsors/DevYukine)

nx-hbmenu-oxide is the homebrew menu of the Nintendo Switch, a Rust rewrite of [nx-hbmenu](https://github.com/switchbrew/nx-hbmenu). It replaces `hbmenu.nro` and uses the same files on the SD card.

[Features](#supported-features) · [Install](#install) · [Quick start](#quick-start) · [Differences](#differences-from-nx-hbmenu)

## Supported features

| Area | What is there |
|---|---|
| File list | Programs with the icon and names from the `.nro`, folders, arguments for the started program |
| Favorites | Starred entries first, stored as the same `.star` files |
| File associations | `config/nx-hbmenu/fileassoc/*.cfg` |
| Themes | `.cfg`, folder, `.zip` and `.romfs` themes, theme menu, light and dark default |
| Settings | `config/nx-hbmenu/settings.cfg` |
| NetLoader | Receives programs from `nxlink` |
| Status | Time, battery, network, temperature |
| Input | Buttons and touch |
| Languages | The texts of nx-hbmenu in the language of the console |

## Install

You need:

- [rustup](https://rustup.rs/). It reads `rust-toolchain.toml` and installs the nightly toolchain that the project names.
- `nacptool` and `elf2nro` from the devkitPro package `switch-tools`. The devkitA64 compiler is not needed.

The dependencies are paths, so clone these repositories next to each other:

```sh
# The menu
git clone https://github.com/homebrew-oxide/nx-hbmenu-oxide
# The libraries that it uses
git clone https://github.com/homebrew-oxide/libnx-oxide
git clone https://github.com/homebrew-oxide/nanovg-deko3d-oxide
# Only for the tests
git clone https://github.com/homebrew-oxide/switch-tools-oxide
```

## Quick start

Run these in `nx-hbmenu-oxide`:

```sh
# Build the program
cargo build-switch --release

# Describe it
nacptool --create nx-hbmenu homebrew-oxide 3.6.1 hbmenu.nacp

# Pack it
elf2nro target/aarch64-nintendo-switch-freestanding/release/hbmenu hbmenu.nro --icon=icon.jpg --nacp=hbmenu.nacp
```

Copy `hbmenu.nro` to the root of the SD card, in place of the file of nx-hbmenu. Keep a copy of the old file.

The menu has run in the [Eden](https://eden-emu.dev/) emulator and not on a real console. Eden has no homebrew loader, so starting a program is untested, and the release build stops there with the same error that nx-hbmenu shows without a loader.

## Differences from nx-hbmenu

- The texts follow the language of the console. nx-hbmenu shows English.
- The pictures are part of the program. It has no RomFS.
- Text is drawn by another rasterizer, so letters differ by a few pixels.
- NetLoader errors name the error code (`EADDRINUSE`) instead of describing it.

## Development

```sh
cargo test
```

The tests run on your computer and need no console. The feature `hbmenu/test-script` builds a program that runs without a loader, takes its input from `sdmc:/hbmenu-script.txt` and saves frames to the SD card. See [`script.rs`](crates/hbmenu/src/script.rs) for the commands.

## Built with

- **Rust** nightly with `build-std`, **libnx-oxide** for the system.
- **stb-truetype** and **stb-image** of nanovg-deko3d-oxide for fonts and pictures, **miniz_oxide**, **libm** and **bytemuck**.

## Contributing

Issues are welcome, and so are changes with a test. Run `cargo test` first. Commit subjects follow [Conventional Commits](https://www.conventionalcommits.org/).

## License

[ISC](LICENSE), the license of nx-hbmenu. [NOTICE](NOTICE) names the upstream version.

## Acknowledgments

The design, pictures and behavior come from [nx-hbmenu](https://github.com/switchbrew/nx-hbmenu) by its authors.
