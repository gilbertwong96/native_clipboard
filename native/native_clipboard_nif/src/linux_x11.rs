//! Linux X11 clipboard backend using the X11 protocol through `x11rb`.
//!
//! A read shares one two second deadline. The connection reads through
//! [`DeadlineStream`], which returns an I/O timeout once the deadline passes so
//! x11rb's reply waits cannot block forever; event waits poll non-blockingly
//! against the same deadline. Hostname `DISPLAY` values (`host:0`, TCP) use
//! `TcpStream::connect_timeout` with the remaining deadline, and the deadline
//! is created before connecting so connection setup consumes the same budget.

use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr, TcpStream};
use std::os::fd::AsFd;
use std::thread;
use std::time::{Duration, Instant};

use x11rb::connection::Connection;
use x11rb::errors::{ConnectError, ConnectionError, ReplyError, ReplyOrIdError};
use x11rb::protocol::xproto::{
    Atom, AtomEnum, ConnectionExt, CreateWindowAux, EventMask, GetPropertyReply, Property, Window,
    WindowClass,
};
use x11rb::protocol::Event;
use x11rb::reexports::x11rb_protocol::parse_display::{parse_display, ConnectAddress};
use x11rb::reexports::x11rb_protocol::xauth::{get_auth, Family};
use x11rb::rust_connection::{DefaultStream, PollMode, RustConnection, Stream};
use x11rb::utils::RawFdContainer;
use x11rb::x11_utils::X11Error;
use x11rb::{COPY_FROM_PARENT, CURRENT_TIME, NONE};

use crate::clipboard::{Image, MAX_CLIPBOARD_BYTES};
use crate::error::{ClipboardError, Step, TextOrigin};
use crate::parse::{latin1_to_utf8, preferred_index, IncrBuffer};

/// Shared deadline for connecting and completing the whole transfer.
const DEADLINE: Duration = Duration::from_millis(2000);

/// Delay between non-blocking event polls.
const POLL_INTERVAL: Duration = Duration::from_millis(1);

/// Text targets in preference order.
const TEXT_TARGETS: [&str; 5] = [
    "text/plain;charset=utf-8",
    "text/plain;charset=UTF-8",
    "UTF8_STRING",
    "text/plain",
    "STRING",
];

/// Image targets in preference order.
const IMAGE_TARGETS: [&str; 6] = [
    "image/png",
    "image/jpeg",
    "image/webp",
    "image/gif",
    "image/bmp",
    "image/tiff",
];

/// `GetProperty` length in 32-bit units: one unit over the cap so an oversized
/// property is detected without transferring all of it.
const PROPERTY_LONG_LENGTH: u32 = (MAX_CLIPBOARD_BYTES / 4 + 1) as u32;

pub fn get_text(display: Option<&str>) -> Result<Option<String>, ClipboardError> {
    let Some((target, data)) = read_selection(display, &TEXT_TARGETS, &TEXT_TARGETS)? else {
        return Ok(None);
    };
    if data.is_empty() {
        return Ok(Some(String::new()));
    }

    let text = match target {
        "STRING" => latin1_to_utf8(&data),
        "text/plain" => match String::from_utf8(data) {
            Ok(text) => text,
            // ICCCM owners historically served text/plain as Latin-1.
            Err(error) => latin1_to_utf8(error.as_bytes()),
        },
        _ => String::from_utf8(data)
            .map_err(|_| ClipboardError::InvalidText(TextOrigin::Clipboard))?,
    };
    if text.len() > MAX_CLIPBOARD_BYTES {
        return Err(ClipboardError::TooLarge);
    }
    Ok(Some(text))
}

pub fn get_image(display: Option<&str>) -> Result<Option<Image>, ClipboardError> {
    let Some((mime_type, data)) = read_selection(display, &IMAGE_TARGETS, &IMAGE_TARGETS)? else {
        return Ok(None);
    };
    if data.is_empty() {
        return Ok(None);
    }

    Ok(Some(Image { data, mime_type }))
}

pub fn set_text(_text: &str, _display: Option<&str>) -> Result<(), ClipboardError> {
    Err(ClipboardError::Unsupported)
}

pub fn get_file_paths(_display: Option<&str>) -> Result<Option<Vec<String>>, ClipboardError> {
    Err(ClipboardError::Unsupported)
}

/// Reads the owned selection through `TARGETS` and returns the chosen target
/// and its bytes. When the owner refuses `TARGETS`, `fallbacks` are requested
/// directly in preference order.
fn read_selection(
    display: Option<&str>,
    preferences: &[&'static str],
    fallbacks: &[&'static str],
) -> Result<Option<(&'static str, Vec<u8>)>, ClipboardError> {
    let session = Session::connect(display)?;
    if session.selection_owner()? == NONE {
        return Ok(None);
    }

    let (target_name, property) = match session.request(session.targets)? {
        Some(property) => {
            let Some((target_atom, name)) = session.select_target(property, preferences)? else {
                return Ok(None);
            };
            let Some(property) = session.request(target_atom)? else {
                return Ok(None);
            };
            (name, property)
        }
        None => {
            let mut selected = None;
            for &name in fallbacks {
                let Some(atom) = session.target_atom(name) else {
                    continue;
                };
                if let Some(property) = session.request(atom)? {
                    selected = Some((name, property));
                    break;
                }
            }
            let Some(selected) = selected else {
                return Ok(None);
            };
            selected
        }
    };

    let data = session.read_bytes(property)?;
    Ok(Some((target_name, data)))
}

/// One X11 connection, hidden window, and the atoms used by a read.
struct Session {
    connection: RustConnection<DeadlineStream>,
    window: Window,
    clipboard: Atom,
    targets: Atom,
    incr: Atom,
    property: Atom,
    known_targets: Vec<(Atom, &'static str)>,
    deadline: Instant,
}

impl Session {
    fn connect(display: Option<&str>) -> Result<Self, ClipboardError> {
        let deadline = Instant::now() + DEADLINE;
        let (connection, root, depth) = connect_connection(display, deadline)?;

        let window = connection.generate_id().map_err(id_error)?;
        connection
            .create_window(
                depth,
                window,
                root,
                0,
                0,
                1,
                1,
                0,
                WindowClass::INPUT_OUTPUT,
                COPY_FROM_PARENT,
                &CreateWindowAux::new().event_mask(EventMask::PROPERTY_CHANGE),
            )
            .map_err(|error| connection_error(error, Step::X11Connect))?;

        let clipboard = intern(&connection, "CLIPBOARD")?;
        let targets = intern(&connection, "TARGETS")?;
        let incr = intern(&connection, "INCR")?;
        let property = intern(&connection, "_NATIVE_CLIPBOARD")?;

        let mut known_targets = Vec::with_capacity(TEXT_TARGETS.len() + IMAGE_TARGETS.len());
        for &name in TEXT_TARGETS.iter().chain(IMAGE_TARGETS.iter()) {
            known_targets.push((intern(&connection, name)?, name));
        }

        Ok(Self {
            connection,
            window,
            clipboard,
            targets,
            incr,
            property,
            known_targets,
            deadline,
        })
    }

    fn selection_owner(&self) -> Result<Window, ClipboardError> {
        self.connection
            .get_selection_owner(self.clipboard)
            .map_err(|error| connection_error(error, Step::SelectionRequest))?
            .reply()
            .map_err(|error| reply_error(error, Step::SelectionRequest))
            .map(|reply| reply.owner)
    }

    /// Asks for a conversion into the session property. `Ok(None)` means the
    /// owner refused it.
    fn request(&self, target: Atom) -> Result<Option<Atom>, ClipboardError> {
        self.connection
            .convert_selection(
                self.window,
                self.clipboard,
                target,
                self.property,
                CURRENT_TIME,
            )
            .map_err(|error| connection_error(error, Step::SelectionRequest))?;
        self.connection
            .flush()
            .map_err(|error| connection_error(error, Step::SelectionRequest))?;
        self.wait_selection_notify()
    }

    fn wait_selection_notify(&self) -> Result<Option<Atom>, ClipboardError> {
        loop {
            self.check_deadline()?;
            match self.connection.poll_for_event() {
                Ok(Some(Event::SelectionNotify(event)))
                    if event.requestor == self.window && event.selection == self.clipboard =>
                {
                    return Ok((event.property != NONE).then_some(event.property));
                }
                Ok(Some(Event::Error(error))) => {
                    return Err(x11_error(error, Step::SelectionRequest));
                }
                Ok(Some(_)) => {}
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(error) => return Err(connection_error(error, Step::SelectionRequest)),
            }
        }
    }

    fn wait_property_change(&self) -> Result<(), ClipboardError> {
        loop {
            self.check_deadline()?;
            match self.connection.poll_for_event() {
                Ok(Some(Event::PropertyNotify(event)))
                    if event.window == self.window
                        && event.atom == self.property
                        && event.state == Property::NEW_VALUE =>
                {
                    return Ok(());
                }
                Ok(Some(Event::Error(error))) => {
                    return Err(x11_error(error, Step::SelectionRead));
                }
                Ok(Some(_)) => {}
                Ok(None) => thread::sleep(POLL_INTERVAL),
                Err(error) => return Err(connection_error(error, Step::SelectionRead)),
            }
        }
    }

    fn check_deadline(&self) -> Result<(), ClipboardError> {
        if Instant::now() >= self.deadline {
            return Err(ClipboardError::Timeout);
        }
        Ok(())
    }

    /// Reads the `TARGETS` atom list and resolves the most preferred offer.
    fn select_target(
        &self,
        property: Atom,
        preferences: &[&'static str],
    ) -> Result<Option<(Atom, &'static str)>, ClipboardError> {
        let Some(offered_atoms) = self.read_targets(property)? else {
            return Ok(None);
        };
        let offered: Vec<String> = offered_atoms
            .iter()
            .filter_map(|&atom| self.target_name(atom))
            .map(str::to_string)
            .collect();

        let Some(index) = preferred_index(&offered, preferences) else {
            return Ok(None);
        };
        let name = preferences[index];
        Ok(self.target_atom(name).map(|atom| (atom, name)))
    }

    fn read_targets(&self, property: Atom) -> Result<Option<Vec<Atom>>, ClipboardError> {
        let reply = self.get_property(property)?;
        if reply.bytes_after != 0 || reply.value.len() > MAX_CLIPBOARD_BYTES {
            return Err(ClipboardError::TooLarge);
        }
        if reply.format != 32 || reply.type_ != Atom::from(AtomEnum::ATOM) {
            return Ok(None);
        }

        let atoms = reply
            .value32()
            .map(|values| values.collect())
            .unwrap_or_default();
        Ok(Some(atoms))
    }

    /// Reads the converted property, assembling `INCR` chunks until the owner
    /// sends an empty one.
    fn read_bytes(&self, property: Atom) -> Result<Vec<u8>, ClipboardError> {
        let reply = self.get_property(property)?;
        if reply.bytes_after != 0 {
            return Err(ClipboardError::TooLarge);
        }
        if reply.type_ != self.incr {
            if reply.value.len() > MAX_CLIPBOARD_BYTES {
                return Err(ClipboardError::TooLarge);
            }
            return Ok(reply.value);
        }

        // `get_property(delete=true)` removed the INCR marker, which is how the
        // owner learns to write the first chunk.
        let mut buffer = IncrBuffer::new();
        loop {
            self.wait_property_change()?;
            let chunk = self.get_property(property)?;
            if chunk.bytes_after != 0 {
                return Err(ClipboardError::TooLarge);
            }
            if chunk.value.is_empty() {
                return Ok(buffer.into_bytes());
            }
            buffer.push(&chunk.value)?;
        }
    }

    fn get_property(&self, property: Atom) -> Result<GetPropertyReply, ClipboardError> {
        self.connection
            .get_property(
                true,
                self.window,
                property,
                AtomEnum::ANY,
                0,
                PROPERTY_LONG_LENGTH,
            )
            .map_err(|error| connection_error(error, Step::SelectionRead))?
            .reply()
            .map_err(|error| reply_error(error, Step::SelectionRead))
    }

    fn target_atom(&self, name: &str) -> Option<Atom> {
        self.known_targets
            .iter()
            .find(|(_, known)| *known == name)
            .map(|(atom, _)| *atom)
    }

    fn target_name(&self, atom: Atom) -> Option<&'static str> {
        self.known_targets
            .iter()
            .find(|(known, _)| *known == atom)
            .map(|(_, name)| *name)
    }
}

/// Stream wrapper that fails X11 I/O once the shared deadline expires.
struct DeadlineStream {
    inner: DefaultStream,
    deadline: Instant,
}

impl Stream for DeadlineStream {
    fn poll(&self, mode: PollMode) -> io::Result<()> {
        use rustix::event::{poll, PollFd, PollFlags, Timespec};
        use rustix::io::Errno;

        let mut flags = PollFlags::empty();
        if mode.readable() {
            flags |= PollFlags::IN;
        }
        if mode.writable() {
            flags |= PollFlags::OUT;
        }
        let mut fds = [PollFd::from_borrowed_fd(self.inner.as_fd(), flags)];

        loop {
            let now = Instant::now();
            let Some(remaining) = self.deadline.checked_duration_since(now) else {
                return Err(io::Error::new(
                    io::ErrorKind::TimedOut,
                    "X11 deadline expired",
                ));
            };
            let timeout = Timespec {
                tv_sec: remaining.as_secs() as _,
                tv_nsec: remaining.subsec_nanos() as _,
            };

            match poll(&mut fds, Some(&timeout)) {
                Ok(0) => {}
                Ok(_) => return Ok(()),
                Err(Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    fn read(&self, buf: &mut [u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        Stream::read(&self.inner, buf, fds)
    }

    fn write(&self, buf: &[u8], fds: &mut Vec<RawFdContainer>) -> io::Result<usize> {
        Stream::write(&self.inner, buf, fds)
    }
}

/// Resolves only IP literals and `localhost`, avoiding unbounded DNS lookup.
fn display_host_addresses(host: &str, port: u16) -> io::Result<Vec<SocketAddr>> {
    if let Ok(address) = host.parse::<IpAddr>() {
        return Ok(vec![SocketAddr::new(address, port)]);
    }
    if host.eq_ignore_ascii_case("localhost") {
        return Ok(vec![
            SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), port),
            SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port),
        ]);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidInput,
        "hostname DISPLAY requires an IP literal or localhost",
    ))
}

/// Connects with display authentication and the shared deadline.
fn connect_connection(
    display: Option<&str>,
    deadline: Instant,
) -> Result<(RustConnection<DeadlineStream>, Window, u8), ClipboardError> {
    let display = display.ok_or_else(|| os_error(Step::X11Connect, 0))?;
    let display = parse_display(Some(display)).map_err(|_| os_error(Step::X11Connect, 0))?;
    let screen = usize::from(display.screen);
    let mut last_error: Option<ClipboardError> = None;

    for address in display.connect_instruction() {
        let (stream, (family, peer)) = match connect_address(&address, deadline) {
            Ok(connected) => connected,
            Err(error) => {
                let error = if error.kind() == io::ErrorKind::TimedOut {
                    ClipboardError::Timeout
                } else {
                    os_error(Step::X11Connect, raw_os_error(&error))
                };
                remember_connect_error(&mut last_error, error);
                continue;
            }
        };
        let (auth_name, auth_data) = get_auth(family, &peer, display.display)
            .ok()
            .flatten()
            .unwrap_or_default();
        let stream = DeadlineStream {
            inner: stream,
            deadline,
        };

        match RustConnection::connect_to_stream_with_auth_info(stream, screen, auth_name, auth_data)
        {
            Ok(connection) => {
                let (root, depth) = {
                    let Some(screen) = connection.setup().roots.get(screen) else {
                        return Err(os_error(Step::X11Connect, 0));
                    };
                    (screen.root, screen.root_depth)
                };
                return Ok((connection, root, depth));
            }
            Err(error) => {
                remember_connect_error(&mut last_error, connect_error(error));
            }
        }
    }

    Err(last_error.unwrap_or_else(|| os_error(Step::X11Connect, 0)))
}

fn remember_connect_error(last_error: &mut Option<ClipboardError>, error: ClipboardError) {
    if matches!(last_error, Some(ClipboardError::Timeout))
        && !matches!(error, ClipboardError::Timeout)
    {
        return;
    }
    *last_error = Some(error);
}

/// Connects one display address with the remaining deadline budget.
fn connect_address(
    address: &ConnectAddress<'_>,
    deadline: Instant,
) -> Result<(DefaultStream, (Family, Vec<u8>)), io::Error> {
    match address {
        ConnectAddress::Hostname(host, port) => {
            let mut last_error = None;
            for socket_addr in display_host_addresses(host, *port)? {
                let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                    return Err(io::Error::new(
                        io::ErrorKind::TimedOut,
                        "X11 deadline expired",
                    ));
                };
                match TcpStream::connect_timeout(&socket_addr, remaining) {
                    Ok(stream) => return DefaultStream::from_tcp_stream(stream),
                    Err(error) => last_error = Some(error),
                }
            }
            Err(last_error.unwrap_or_else(|| {
                io::Error::new(
                    io::ErrorKind::AddrNotAvailable,
                    "no address for display host",
                )
            }))
        }
        ConnectAddress::Socket(_) => DefaultStream::connect(address),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "unsupported X11 connection address",
        )),
    }
}

fn intern(connection: &RustConnection<DeadlineStream>, name: &str) -> Result<Atom, ClipboardError> {
    connection
        .intern_atom(false, name.as_bytes())
        .map_err(|error| connection_error(error, Step::X11Connect))?
        .reply()
        .map_err(|error| reply_error(error, Step::X11Connect))
        .map(|reply| reply.atom)
}

fn connect_error(error: ConnectError) -> ClipboardError {
    match error {
        ConnectError::IoError(error) if error.kind() == io::ErrorKind::TimedOut => {
            ClipboardError::Timeout
        }
        ConnectError::IoError(error) => os_error(Step::X11Connect, raw_os_error(&error)),
        _ => os_error(Step::X11Connect, 0),
    }
}

fn reply_error(error: ReplyError, step: Step) -> ClipboardError {
    match error {
        ReplyError::ConnectionError(error) => connection_error(error, step),
        ReplyError::X11Error(error) => x11_error(error, step),
    }
}

fn connection_error(error: ConnectionError, step: Step) -> ClipboardError {
    match error {
        ConnectionError::IoError(error) if error.kind() == io::ErrorKind::TimedOut => {
            ClipboardError::Timeout
        }
        ConnectionError::IoError(error) => os_error(step, raw_os_error(&error)),
        _ => os_error(step, 0),
    }
}

fn id_error(error: ReplyOrIdError) -> ClipboardError {
    match error {
        ReplyOrIdError::ConnectionError(error) => connection_error(error, Step::X11Connect),
        ReplyOrIdError::X11Error(error) => x11_error(error, Step::X11Connect),
        ReplyOrIdError::IdsExhausted => os_error(Step::X11Connect, 0),
    }
}

fn x11_error(error: X11Error, step: Step) -> ClipboardError {
    os_error(step, i64::from(error.error_code))
}

fn raw_os_error(error: &io::Error) -> i64 {
    error.raw_os_error().map_or(0, i64::from)
}

fn os_error(step: Step, code: i64) -> ClipboardError {
    ClipboardError::OsError { step, code }
}
