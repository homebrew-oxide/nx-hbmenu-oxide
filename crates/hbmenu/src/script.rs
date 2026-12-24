// SPDX-License-Identifier: ISC

//! Input from a file instead of the controllers, one step a line: the name of a button, `touch X Y`
//! for a finger in this frame, `wait N` for frames without input, `shot NAME` to save the last
//! frame as `sdmc:/NAME.rgba`, and `quit`.

use alloc::collections::VecDeque;
use alloc::string::String;

use hbmenu_core::{Buttons, Canvas, Touch};
use nx::{debug_println, fs};

pub struct Script {
    steps: VecDeque<String>,
}

pub enum Step {
    Input(Buttons, Touch),
    Quit,
}

impl Script {
    /// `None` without a script.
    pub fn load() -> Option<Self> {
        let text = fs::read("sdmc:/hbmenu-script.txt").ok()?;
        let text = String::from_utf8_lossy(&text);
        Some(Self {
            steps: text.lines().map(String::from).collect(),
        })
    }

    pub fn next(&mut self, canvas: &Canvas) -> Step {
        let mut buttons = Buttons::default();
        let mut touch = Touch::default();
        while let Some(step) = self.steps.pop_front() {
            debug_println!("step: {step}");
            let mut words = step.split_whitespace();
            let name = words.next().unwrap_or_default();
            let number = |word: Option<&str>| word.and_then(|w| w.parse().ok()).unwrap_or(0);
            match name {
                "shot" => {
                    let path = alloc::format!("sdmc:/{}.rgba", words.next().unwrap_or("frame"));
                    let pixels = bytemuck::cast_slice(canvas.pixels());
                    if let Err(error) = fs::write(&path, pixels) {
                        debug_println!("shot: {error}");
                    }
                    continue;
                }
                "quit" => return Step::Quit,
                "wait" => {
                    let frames: u32 = number(words.next()) as u32;
                    if frames > 1 {
                        self.steps.push_front(alloc::format!("wait {}", frames - 1));
                    }
                }
                "touch" => {
                    touch = Touch {
                        count: 1,
                        x: number(words.next()),
                        y: number(words.next()),
                    };
                }
                "a" => buttons.a = true,
                "b" => buttons.b = true,
                "x" => buttons.x = true,
                "y" => buttons.y = true,
                "plus" => buttons.plus = true,
                "minus" => buttons.minus = true,
                "left" => buttons.left = true,
                "right" => buttons.right = true,
                "up" => buttons.up = true,
                "down" => buttons.down = true,
                _ => continue,
            }
            break;
        }
        Step::Input(buttons, touch)
    }
}
