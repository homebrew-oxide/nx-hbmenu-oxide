// SPDX-License-Identifier: ISC

mod common;

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, TcpListener, TcpStream};

use common::{Card, program};
use hbmenu_core::color::Color;
use hbmenu_core::entry::EntryType;
use hbmenu_core::lang::Language;
use hbmenu_core::netloader::{self, Connection, Failure, Progress, Stop};
use hbmenu_core::storage::Storage;
use hbmenu_core::text::Fonts;
use hbmenu_core::theme::Preset;
use hbmenu_core::{Action, App, Buttons, Canvas, Context, NetState, Settings, Status, Touch};

fn app(card: &Card) -> App<&Card> {
    let mut fonts = Fonts::default();
    assert!(fonts.add(stb_truetype::test_font()));
    let settings = Settings {
        language: Language::ENGLISH,
        system_language: Language::ENGLISH.0,
        preset: Preset::Light,
        address: Ipv4Addr::new(192, 168, 1, 2),
    };
    App::new(card, fonts, settings)
}

fn filled() -> Card {
    let card = Card::new();
    card.put("sdmc:/switch/beta.nro", &program("Beta", "Someone", "2.0"));
    card.put("sdmc:/switch/Alpha.nro", &program("Alpha", "Other", "1.5"));
    card.put("sdmc:/switch/games/one.nro", &program("One", "A", "1"));
    card.put("sdmc:/switch/games/two.nro", &program("Two", "B", "1"));
    card.put("sdmc:/switch/tool/tool.nro", &program("Tool", "C", "3"));
    card.put("sdmc:/switch/.hidden.nro", b"");
    card
}

fn names(app: &App<&Card>) -> Vec<String> {
    app.entries().iter().map(|e| e.name.clone()).collect()
}

fn press(app: &mut App<&Card>, set: impl Fn(&mut Buttons)) -> bool {
    let mut buttons = Buttons::default();
    set(&mut buttons);
    app.input(buttons, Touch::default())
}

fn frame(app: &mut App<&Card>) -> Canvas {
    let mut canvas = Canvas::new();
    let status = Status {
        time: (12, 34, 56),
        battery: Some((87, true)),
        ..Status::default()
    };
    app.draw(&mut canvas, &status);
    canvas
}

#[test]
fn programs_folders_and_stars() {
    let card = filled();
    let mut app = app(&card);
    // A folder with one program stands for it, one with more stays a folder.
    assert_eq!(names(&app), ["games", "Alpha", "Beta", "Tool"]);
    assert_eq!(app.entries()[0].kind, EntryType::Folder);
    let alpha = &app.entries()[1];
    assert_eq!(
        (alpha.author.as_str(), alpha.version.as_str()),
        ("Other", "1.5")
    );
    assert!(alpha.icon.is_some() && alpha.abi_revision == 1);

    press(&mut app, |b| b.right = true);
    press(&mut app, |b| b.right = true);
    press(&mut app, |b| b.x = true);
    assert_eq!(names(&app), ["Beta", "games", "Alpha", "Tool"]);
    assert_eq!(app.selected(), 0);
    assert!((&card).is_file("sdmc:/switch/.beta.nro.star"));
    press(&mut app, |b| b.x = true);
    assert!(!(&card).is_file("sdmc:/switch/.beta.nro.star"));
    assert_eq!(app.selected(), 2);

    press(&mut app, |b| b.left = true);
    press(&mut app, |b| b.left = true);
    press(&mut app, |b| b.a = true);
    assert_eq!(app.path(), "sdmc:/switch/games");
    assert_eq!(names(&app), ["One", "Two"]);
    press(&mut app, |b| b.a = true);
    let actions = app.take_actions();
    let [Action::Launch { path, command_line }] = actions.as_slice() else {
        panic!("one program to start");
    };
    assert_eq!(path, "sdmc:/switch/games/one.nro");
    assert_eq!(command_line, &format!("\"{path}\""));
    press(&mut app, |b| b.b = true);
    assert_eq!(app.path(), "sdmc:/switch");
    assert!(press(&mut app, |b| b.plus = true));
}

#[test]
fn missing_programs_and_messages() {
    let card = filled();
    let mut app = app(&card);
    press(&mut app, |b| b.right = true);
    std::fs::remove_file(card.file("sdmc:/switch/Alpha.nro")).unwrap();
    press(&mut app, |b| b.a = true);
    assert!(app.message().unwrap().contains("sdmc:/switch/Alpha.nro"));
    assert_eq!(names(&app), ["games", "Beta", "Tool"]);
    press(&mut app, |b| b.a = true);
    assert_eq!(app.message(), None);
    app.launch_failed((5 << 9) | 345);
    assert!(app.message().unwrap().ends_with("2345-0005"));
}

#[test]
fn association_starts_its_program() {
    let card = Card::new();
    card.put("sdmc:/switch/player.nro", &program("Player", "P", "1"));
    card.put("sdmc:/switch/song.mp3", b"x");
    card.put("sdmc:/switch/other.txt", b"x");
    card.put(
        "sdmc:/config/nx-hbmenu/fileassoc/music.cfg",
        br#"fileassoc: {
            app_path = "/switch/player.nro";
            app_args = ( "-i", "--file=%f" );
            targets: ( { file_extension = ".mp3"; } );
        };"#,
    );
    let mut app = app(&card);
    assert_eq!(names(&app), ["Player", "song.mp3"]);
    press(&mut app, |b| b.right = true);
    press(&mut app, |b| b.a = true);
    let actions = app.take_actions();
    let [Action::Launch { path, command_line }] = actions.as_slice() else {
        panic!("one program to start");
    };
    assert_eq!(path, "sdmc:/switch/player.nro");
    assert_eq!(
        command_line,
        r#""sdmc:/switch/player.nro" "-i" "--file=sdmc:/switch/song.mp3""#
    );
}

#[test]
fn theme_menu_writes_the_choice() {
    let card = filled();
    card.put(
        "sdmc:/config/nx-hbmenu/themes/red.cfg",
        br#"themeInfo: { name = "Red"; author = "R"; };
           darkTheme: { textColor = [255, 0, 0, 255]; };
           lightTheme: { textColor = [255, 0, 0, 255]; };"#,
    );
    let mut app = app(&card);
    let before = app.theme().text;
    press(&mut app, |b| b.minus = true);
    assert_eq!(names(&app), ["Default Theme", "Red"]);
    press(&mut app, |b| b.right = true);
    press(&mut app, |b| b.a = true);
    assert_ne!(app.theme().text, before);
    assert_eq!(app.theme().text, Color::rgb(255, 0, 0));
    assert_eq!(app.selected(), 1);
    assert_eq!(app.message(), None);
    let settings = (&card)
        .read_text("sdmc:/config/nx-hbmenu/settings.cfg")
        .unwrap();
    assert!(settings.contains("red.cfg"), "{settings}");
    press(&mut app, |b| b.b = true);
    assert_eq!(names(&app)[0], "games");
}

#[test]
fn touch_starts_and_swipes() {
    let card = filled();
    let mut app = app(&card);
    frame(&mut app);
    let start = app.theme().layout(hbmenu_core::theme::Id::MenuList).start;
    let tile = app.theme().layout(hbmenu_core::theme::Id::MenuList).end[0];
    let touch = |app: &mut App<&Card>, count, x, y| {
        app.input(Buttons::default(), Touch { count, x, y });
    };
    // A tap on the first tile opens the folder.
    touch(&mut app, 1, start[0] + 10, start[1] + 10);
    touch(&mut app, 0, 0, 0);
    assert_eq!(app.path(), "sdmc:/switch/games");
    // A swipe upwards goes back.
    touch(&mut app, 1, 600, 600);
    touch(&mut app, 1, 600, 200);
    touch(&mut app, 0, 0, 0);
    assert_eq!(app.path(), "sdmc:/switch");
    // A tap on the second.
    frame(&mut app);
    touch(&mut app, 1, start[0] + tile + 10, start[1] + 10);
    touch(&mut app, 0, 0, 0);
    assert!(matches!(
        app.take_actions().as_slice(),
        [Action::Launch { .. }]
    ));
}

struct Socket(TcpStream);

impl Connection for Socket {
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Stop> {
        self.0
            .read(buffer)
            .map_err(|_| Stop::Failed(Failure::new("receive", 0, "lost")))
    }

    fn send(&mut self, data: &[u8]) -> Result<(), Stop> {
        self.0.write_all(data).map_err(|_| Stop::Cancelled)
    }
}

#[derive(Default)]
struct Counted {
    length: u64,
    received: u64,
}

impl Progress for Counted {
    fn length(&mut self, bytes: u64) {
        self.length = bytes;
    }

    fn received(&mut self, bytes: u64) {
        self.received = bytes;
    }
}

fn send(context: &Context, card: &Card, name: &str, data: Vec<u8>) -> Result<String, Stop> {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = listener.local_addr().unwrap();
    let name = name.to_string();
    let computer = std::thread::spawn(move || {
        let mut stream = TcpStream::connect(address).unwrap();
        let arguments = b"one\0two words\0";
        switch_tools::nxlink::upload(
            &mut stream,
            name.as_bytes(),
            &mut data.as_slice(),
            data.len() as u64,
            arguments,
            &mut io::sink(),
        )
        .map_err(|error| error.to_string())
    });
    let mut connection = Socket(listener.accept().unwrap().0);
    let storage = card;
    let loader = context.loader(&storage);
    let mut progress = Counted::default();
    let result = netloader::receive(&mut connection, &loader, &mut progress);
    drop(connection);
    let uploaded = computer.join().unwrap();
    result.map(|entry| {
        uploaded.unwrap();
        assert_eq!(progress.length, progress.received);
        entry.arguments.command_line()
    })
}

#[test]
fn netloader_receives_from_nxlink() {
    let card = filled();
    let mut app = app(&card);
    press(&mut app, |b| b.y = true);
    let actions = app.take_actions();
    let [Action::StartNetloader(context)] = actions.as_slice() else {
        panic!("the netloader starts");
    };
    app.netloader(NetState {
        active: true,
        ..NetState::default()
    });
    assert!(app.message().unwrap().contains("192.168.1.2"));
    frame(&mut app);
    press(&mut app, |b| b.b = true);
    assert!(matches!(
        app.take_actions().as_slice(),
        [Action::CancelNetloader]
    ));
    app.netloader(NetState::default());
    assert_eq!(app.message(), None);

    // Larger than one chunk, and it does not compress well.
    let data: Vec<u8> = (0..100_000u32)
        .flat_map(|i| i.wrapping_mul(2_654_435_761).to_le_bytes())
        .collect();
    let line = send(context, &card, "new.nro", data.clone()).unwrap();
    assert_eq!(
        std::fs::read(card.file("sdmc:/switch/new.nro")).unwrap(),
        data
    );
    assert_eq!(line, r#""sdmc:/switch/new.nro" "one" "two words""#);

    let refused = send(context, &card, "new.bin", data);
    assert!(matches!(refused, Err(Stop::Failed(_))));
    assert!(!(&card).is_file("sdmc:/switch/new.bin"));
}
