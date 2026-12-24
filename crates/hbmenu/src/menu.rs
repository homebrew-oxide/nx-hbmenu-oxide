// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! Starts the menu and runs its frames.

use alloc::string::String;
use core::fmt::Write as _;

use hbmenu_core::lang::Language;
use hbmenu_core::text::Fonts;
use hbmenu_core::theme::Preset;
use hbmenu_core::{Action, App, Buttons, Canvas, Settings, Touch};
use nx::app::Services;
use nx::console::WindowConsole;
use nx::net::{Config, Network};
use nx::pad::{self, Pad, Repeater};
use nx::services::applet::ScreenShotPermission;
use nx::services::hid::{NpadButton, NpadHandheldActivationMode, NpadStyleTag, TouchScreenState};
use nx::services::nv::{self, Driver};
use nx::services::pl::{self, SharedFonts};
use nx::services::set::{ColorSetId, Settings as SystemLanguage, SystemSettings};
use nx::{Horizon, ResultCode, debug_println};
use nx_display::{Framebuffer, LinearFramebuffer, NativeWindow, PixelFormat};

use crate::card::Card;
use crate::netloader::Netloader;
use crate::status::Monitor;

const WIDTH: usize = 1280;
const HEIGHT: usize = 720;

pub fn main() {
    let services = match Services::open() {
        Ok(services) => services,
        Err(error) => {
            debug_println!("hbmenu: the services do not open: {error:?}");
            return;
        }
    };
    if let Some(applet) = &services.applet {
        let controller = applet.self_controller();
        let _ = controller.lock_exit();
        let _ = controller.set_screen_shot_permission(ScreenShotPermission::ENABLE);
    }
    if let Err(message) = run(&services) {
        show_error(&services, &message);
    }
    if let Some(applet) = &services.applet {
        let _ = applet.self_controller().unlock_exit();
    }
}

fn failed(what: &str, error: ResultCode) -> String {
    let (module, description) = (error.raw() & 0x1ff, (error.raw() >> 9) & 0x1fff);
    alloc::format!("Error: {what}() failed: 2{module:03}-{description:04}")
}

fn settings(services: &Services) -> Result<Settings, String> {
    let system = |error| failed("setsysInitialize", error);
    let colors = SystemSettings::open(&services.sm)
        .and_then(|settings| settings.color_set_id())
        .map_err(system)?;
    let language = (|| {
        let settings = SystemLanguage::open(&services.sm)?;
        let code = settings.language_code()?;
        let language = settings.language_codes()?.language(code)?;
        nx::Result::Ok(Language(language.0))
    })()
    .map_err(|error| failed("setInitialize", error))?;
    Ok(Settings {
        language,
        system_language: language.0,
        preset: if colors == ColorSetId::DARK {
            Preset::Dark
        } else {
            Preset::Light
        },
        address: core::net::Ipv4Addr::LOCALHOST,
    })
}

/// The fonts of the console, which also have the pictures of the buttons.
fn fonts(services: &Services) -> Result<Fonts, String> {
    (|| {
        let language = SystemLanguage::open(&services.sm)?.language_code()?;
        let shared = SharedFonts::open(&services.sm, pl::ServiceType::USER)?;
        let mut fonts = Fonts::default();
        for font in shared.shared_fonts(language)? {
            if !fonts.add(shared.read(&font)?) {
                debug_println!("hbmenu: a shared font cannot be read");
            }
        }
        nx::Result::Ok(fonts)
    })()
    .map_err(|error| failed("textInit", error))
}

struct Screen {
    framebuffer: LinearFramebuffer<Horizon>,
}

impl Screen {
    fn open(services: &Services) -> nx::Result<Self> {
        let applet = services.applet.as_ref();
        let window = NativeWindow::<Horizon>::open_default(&services.sm, applet)?;
        let memory = nv::DEFAULT_TRANSFER_MEMORY_SIZE;
        let driver = Driver::open(&services.sm, nv::ServiceType::AUTO, applet, memory)?;
        let format = PixelFormat::RGBA_8888;
        let (width, height) = (WIDTH as u32, HEIGHT as u32);
        let framebuffer = Framebuffer::create(&driver, window, width, height, format, 2)?;
        Ok(Self {
            framebuffer: framebuffer.into_linear(),
        })
    }

    fn show(&mut self, canvas: &Canvas) -> nx::Result<()> {
        let stride = self.framebuffer.stride();
        let rows = self.framebuffer.pixels_mut::<u8>().chunks_exact_mut(stride);
        let (lines, _) = canvas.pixels().as_chunks::<WIDTH>();
        for (row, line) in rows.zip(lines) {
            row[..WIDTH * 4].copy_from_slice(bytemuck::cast_slice(line));
        }
        self.framebuffer.present()
    }
}

struct Controls {
    pad: Pad,
    repeater: Repeater,
}

impl Controls {
    fn open(services: &Services) -> nx::Result<Self> {
        if let Some(hid) = &services.hid {
            pad::configure_input(hid, 8, NpadStyleTag::NPAD_STANDARD)?;
            hid.set_npad_handheld_activation_mode(NpadHandheldActivationMode::SINGLE)?;
            hid.initialize_touch_screen()?;
        }
        Ok(Self {
            pad: Pad::any(),
            repeater: Repeater::new(20, 10),
        })
    }

    fn read(&mut self, services: &Services) -> (Buttons, Touch) {
        let Some(hid) = &services.hid else {
            return Default::default();
        };
        self.pad.update(hid);
        let repeating = NpadButton::ANY_LEFT
            | NpadButton::ANY_UP
            | NpadButton::ANY_RIGHT
            | NpadButton::ANY_DOWN
            | NpadButton::ZL
            | NpadButton::ZR;
        self.repeater.update(self.pad.buttons() & repeating);
        let down = self.pad.buttons_down() | self.repeater.buttons();
        let pressed = |button| down.intersects(button);
        let buttons = Buttons {
            a: pressed(NpadButton::A),
            b: pressed(NpadButton::B),
            x: pressed(NpadButton::X),
            y: pressed(NpadButton::Y),
            plus: pressed(NpadButton::PLUS),
            minus: pressed(NpadButton::MINUS),
            left: pressed(NpadButton::ANY_LEFT),
            right: pressed(NpadButton::ANY_RIGHT),
            up: pressed(NpadButton::ANY_UP),
            down: pressed(NpadButton::ANY_DOWN),
            zl: pressed(NpadButton::ZL),
            zr: pressed(NpadButton::ZR),
        };

        let mut states = [TouchScreenState::default()];
        let mut touch = Touch::default();
        if hid.touch_screen_states(&mut states) != 0 {
            let state = &states[0];
            touch.count = usize::try_from(state.count).unwrap_or(0);
            if touch.count != 0 {
                touch.x = state.touches[0].x.cast_signed();
                touch.y = state.touches[0].y.cast_signed();
            }
        }
        (buttons, touch)
    }
}

fn run(services: &Services) -> Result<(), String> {
    let settings = settings(services)?;
    let fonts = fonts(services)?;
    let mut monitor = Monitor::new(services);
    let mut app = App::new(Card, fonts, settings);

    #[cfg(feature = "test-script")]
    let mut script = crate::script::Script::load();
    #[cfg(feature = "test-script")]
    let needs_loader = script.is_none();
    #[cfg(not(feature = "test-script"))]
    let needs_loader = true;
    if needs_loader && !nx::env::has_next_load() {
        return Err("Error: launchInit() failed.".into());
    }

    let last = nx::env::last_load_result();
    if last.is_failure() {
        app.last_load_failed(last.raw());
    }

    let mut screen = Screen::open(services).map_err(|error| failed("graphicsInit", error))?;
    let mut controls = Controls::open(services).map_err(|error| failed("hidInitialize", error))?;
    let mut netloader = Netloader::new();
    let mut network = None;
    let mut canvas = Canvas::new();

    while services
        .applet
        .as_ref()
        .is_none_or(|applet| applet.main_loop(|_| ()).unwrap_or(false))
    {
        #[cfg_attr(not(feature = "test-script"), allow(unused_mut))]
        let (mut buttons, mut touch) = controls.read(services);
        #[cfg(feature = "test-script")]
        if let Some(script) = &mut script {
            match script.next(&canvas) {
                crate::script::Step::Input(scripted, finger) => {
                    (buttons, touch) = (scripted, finger);
                }
                crate::script::Step::Quit => break,
            }
        }

        let status = monitor.update();
        let status_of_frame = status.clone();
        app.set_address(monitor.address);
        if app.input(buttons, touch) {
            break;
        }
        app.netloader(netloader.state());

        let mut leave = false;
        for action in app.take_actions() {
            match action {
                Action::StartNetloader(context) => {
                    if network.is_none() {
                        network = Network::open(&services.sm, &Config::default()).ok();
                    }
                    let started = network
                        .clone()
                        .map(|network| netloader.start(network, context));
                    if !matches!(started, Some(Ok(()))) {
                        app.open_message(780, 300, "Error: the network does not start.");
                    }
                }
                Action::CancelNetloader => netloader.cancel(),
                Action::Launch { path, command_line } => {
                    debug_println!("hbmenu: launch {path} with {command_line}");
                    match nx::env::set_next_load(&path, Some(&command_line)) {
                        Ok(()) => leave = true,
                        Err(error) => app.launch_failed(error.raw()),
                    }
                }
            }
        }
        if leave {
            break;
        }

        app.draw(&mut canvas, &status_of_frame);
        screen
            .show(&canvas)
            .map_err(|error| failed("framebufferEnd", error))?;
    }
    netloader.stop();
    Ok(())
}

/// Shows why the menu cannot run, until the user presses the plus button.
fn show_error(services: &Services, message: &str) {
    debug_println!("hbmenu: {message}");
    let applet = services.applet.as_ref();
    let Ok(mut console) = WindowConsole::open_default(&services.sm, applet) else {
        return;
    };
    let _ = writeln!(console, "{message}\nPress the + button to exit.");
    let Ok(mut controls) = Controls::open(services) else {
        return;
    };
    while applet.is_none_or(|applet| applet.main_loop(|_| ()).unwrap_or(false)) {
        if controls.read(services).0.plus {
            break;
        }
        console.update();
    }
}
