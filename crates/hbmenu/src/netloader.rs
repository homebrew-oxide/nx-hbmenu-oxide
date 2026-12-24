// SPDX-License-Identifier: ISC
// Copyright 2017-2018 nx-hbmenu Authors

//! The thread that waits for `nxlink`.

use alloc::boxed::Box;
use alloc::sync::Arc;
use core::net::{Ipv4Addr, SocketAddr};
use core::time::Duration;

use hbmenu_core::netloader::{
    self, CLIENT_PORT, Connection, Failure, PING, PONG, Progress, SERVER_PORT, Stop,
};
use hbmenu_core::{Context, NetState};
use nx::net::{
    AddressFamily, Error, MessageFlags, Network, OptionName, PollEntry, PollEvents, Protocol,
    SocketType,
};
use nx::services::bsd::Errno;
use nx::sync::Mutex;
use nx::{Horizon, thread};

use crate::card::Card;

type Socket = nx::net::Socket<Horizon>;

/// How long it takes at most until the thread sees that the user gave up.
const WAIT: Duration = Duration::from_millis(100);
const STACK_SIZE: usize = 0x40000;

#[derive(Default)]
struct Shared {
    state: NetState,
    cancel: bool,
}

pub struct Netloader {
    shared: Arc<Mutex<Shared>>,
    thread: Option<thread::Thread>,
}

fn failed(what: &str, error: Error) -> Stop {
    let errno = error.errno();
    Stop::Failed(Failure::new(what, errno.0, &alloc::format!("{errno:?}")))
}

fn would_block(error: Error) -> bool {
    error.errno() == Errno::EAGAIN
}

struct Stream<'a> {
    network: &'a Network<Horizon>,
    socket: Socket,
    shared: &'a Mutex<Shared>,
}

impl Stream<'_> {
    /// Waits a moment until the socket is ready, unless the user gave up.
    fn wait(&self, events: PollEvents) -> Result<(), Stop> {
        if self.shared.lock().cancel {
            return Err(Stop::Cancelled);
        }
        let mut entries = [PollEntry::new(&self.socket, events)];
        self.network
            .poll(&mut entries, Some(WAIT))
            .map_err(|error| failed("poll", error))?;
        Ok(())
    }
}

impl Connection for Stream<'_> {
    fn receive(&mut self, buffer: &mut [u8]) -> Result<usize, Stop> {
        loop {
            if self.shared.lock().cancel {
                return Err(Stop::Cancelled);
            }
            match self.socket.recv(buffer, MessageFlags::empty()) {
                Ok(count) => return Ok(count),
                Err(error) if would_block(error) => self.wait(PollEvents::IN)?,
                Err(error) => return Err(failed("recv", error)),
            }
        }
    }

    fn send(&mut self, mut data: &[u8]) -> Result<(), Stop> {
        while !data.is_empty() {
            match self.socket.send(data, MessageFlags::empty()) {
                Ok(count) => data = &data[count..],
                Err(error) if would_block(error) => self.wait(PollEvents::OUT)?,
                Err(error) => return Err(failed("send", error)),
            }
        }
        Ok(())
    }
}

struct Shown<'a>(&'a Mutex<Shared>);

impl Progress for Shown<'_> {
    fn length(&mut self, bytes: u64) {
        self.0.lock().state.length = bytes;
    }

    fn received(&mut self, bytes: u64) {
        self.0.lock().state.received = bytes;
    }
}

fn socket(network: &Network<Horizon>, kind: SocketType) -> Result<Socket, Stop> {
    network
        .socket(AddressFamily::INET, kind, Protocol::default())
        .map_err(|error| failed("socket", error))
}

/// Binds to the port of the netloader and does not block afterwards.
fn open(socket: &Socket) -> Result<(), Stop> {
    socket
        .set_option(OptionName::SO_REUSEADDR, &1i32)
        .map_err(|error| failed("setsockopt", error))?;
    socket
        .bind((Ipv4Addr::UNSPECIFIED, SERVER_PORT))
        .map_err(|error| failed("bind", error))?;
    socket
        .set_nonblocking(true)
        .map_err(|error| failed("listen fcntl", error))
}

/// Tells a computer that looks for consoles where this one is.
fn answer_ping(socket: &Socket) {
    let mut buffer = [0; 256];
    if let Ok((length, from)) = socket.recv_from(&mut buffer, MessageFlags::empty())
        && buffer[..length].starts_with(PING)
        && let Some(SocketAddr::V4(from)) = from.socket_addr()
    {
        // A lost answer is like a lost question: the computer asks again.
        let _ = socket.send_to(PONG, MessageFlags::empty(), (*from.ip(), CLIENT_PORT));
    }
}

fn serve(
    network: &Network<Horizon>,
    context: &Context,
    shared: &Mutex<Shared>,
) -> Result<(), Stop> {
    let udp = socket(network, SocketType::DGRAM)?;
    open(&udp)?;
    let listener = socket(network, SocketType::STREAM)?;
    open(&listener)?;
    listener
        .listen(10)
        .map_err(|error| failed("listen", error))?;

    let (peer, from) = loop {
        if shared.lock().cancel {
            return Err(Stop::Cancelled);
        }
        answer_ping(&udp);
        match listener.accept() {
            Ok(accepted) => break accepted,
            Err(error) if would_block(error) => thread::sleep(WAIT),
            Err(error) => return Err(failed("accept", error)),
        }
    };
    drop(listener);
    peer.set_nonblocking(true)
        .map_err(|error| failed("set_socket_nonblocking", error))?;
    shared.lock().state.connected = true;

    let mut stream = Stream {
        network,
        socket: peer,
        shared,
    };
    let card = Card;
    let mut entry = netloader::receive(&mut stream, &context.loader(&card), &mut Shown(shared))?;
    if let Some(SocketAddr::V4(from)) = from.socket_addr() {
        entry.nxlink_host = Some(*from.ip());
    }
    shared.lock().state.launch = Some(Box::new(entry));
    Ok(())
}

impl Netloader {
    pub fn new() -> Self {
        Self {
            shared: Arc::default(),
            thread: None,
        }
    }

    /// Stops an earlier transfer and waits for a new one.
    pub fn start(&mut self, network: Network<Horizon>, context: Box<Context>) -> nx::Result<()> {
        self.stop();
        *self.shared.lock() = Shared {
            state: NetState {
                active: true,
                ..NetState::default()
            },
            cancel: false,
        };
        let shared = self.shared.clone();
        let started = thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || {
                let result = serve(&network, &context, &shared);
                let state = &mut shared.lock().state;
                if let Err(Stop::Failed(failure)) = result {
                    state.error = Some(failure.0);
                }
                state.active = false;
            });
        match started {
            Ok(thread) => {
                self.thread = Some(thread);
                Ok(())
            }
            Err(error) => {
                self.shared.lock().state.active = false;
                Err(error)
            }
        }
    }

    pub fn cancel(&self) {
        self.shared.lock().cancel = true;
    }

    /// The loader reuses the memory of the program, so no thread may be left.
    pub fn stop(&mut self) {
        self.cancel();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }

    /// The state for the next frame. An error and a received program come only once.
    pub fn state(&self) -> NetState {
        let state = &mut self.shared.lock().state;
        NetState {
            active: state.active,
            connected: state.connected,
            length: state.length,
            received: state.received,
            error: state.error.take(),
            launch: state.launch.take(),
        }
    }
}
