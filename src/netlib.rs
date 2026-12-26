//! Rust-side networking helpers for the 0.42 socket builtins.
//!
//! The interpreter keeps sockets in a process-local handle table keyed by a
//! positive `Int`. The native backend uses POSIX file descriptors as handles;
//! handle numbers are deliberately not comparable across backends. Both sides
//! use non-blocking sockets plus explicit waits so timeout and error behavior
//! stay close, and both reject invalid UTF-8/NUL bytes where the RAM API
//! promises a `Str`.

use std::collections::HashMap;
use std::io::{ErrorKind, Read, Write};
use std::net::{Shutdown, SocketAddr, TcpListener, TcpStream, ToSocketAddrs, UdpSocket};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Mutex, MutexGuard, OnceLock};
use std::thread;
use std::time::{Duration, Instant};

const MAX_IO_BYTES: i64 = 16 * 1024 * 1024;
const SINGLE_READ_CAP: usize = 64 * 1024;

#[derive(Clone, Copy, PartialEq, Eq)]
enum SockKind {
    Listener,
    Stream,
    Udp,
}

impl SockKind {
    fn phrase(self) -> &'static str {
        match self {
            SockKind::Listener => "TCP listener",
            SockKind::Stream => "connected TCP stream",
            SockKind::Udp => "UDP socket",
        }
    }
}

enum SockObj {
    TcpListener(TcpListener),
    TcpStream(TcpStream),
    Udp(UdpSocket),
}

struct SockEntry {
    kind: SockKind,
    obj: SockObj,
}

static SOCKETS: OnceLock<Mutex<HashMap<i64, SockEntry>>> = OnceLock::new();
static NEXT_HANDLE: AtomicI64 = AtomicI64::new(1);

fn sockets() -> MutexGuard<'static, HashMap<i64, SockEntry>> {
    SOCKETS
        .get_or_init(|| Mutex::new(HashMap::new()))
        .lock()
        .unwrap_or_else(|e| e.into_inner())
}

fn register(entry: SockEntry) -> i64 {
    let handle = NEXT_HANDLE.fetch_add(1, Ordering::Relaxed);
    sockets().insert(handle, entry);
    handle
}

fn unknown_handle(op: &str, handle: i64) -> String {
    format!("{}: unknown or closed socket handle {}", op, handle)
}

fn wrong_kind(op: &str, handle: i64, expected: SockKind) -> String {
    format!(
        "{}: socket handle {} is not a {}",
        op,
        handle,
        expected.phrase()
    )
}

fn with_socket<T>(
    handle: i64,
    expected: Option<SockKind>,
    op: &str,
    f: impl FnOnce(&SockEntry) -> Result<T, String>,
) -> Result<T, String> {
    let map = sockets();
    let entry = map.get(&handle).ok_or_else(|| unknown_handle(op, handle))?;
    if let Some(kind) = expected {
        if entry.kind != kind {
            return Err(wrong_kind(op, handle, kind));
        }
    }
    f(entry)
}

fn make_deadline(timeout_ms: i64, op: &str) -> Result<Option<Instant>, String> {
    if timeout_ms < -1 {
        return Err(format!(
            "{}: timeout_ms must be >= -1, found {}",
            op, timeout_ms
        ));
    }
    if timeout_ms == -1 {
        return Ok(None);
    }
    Ok(Instant::now().checked_add(Duration::from_millis(timeout_ms as u64)))
}

fn remaining_ms(deadline: Option<Instant>) -> u64 {
    match deadline {
        None => u64::MAX,
        Some(d) => d
            .saturating_duration_since(Instant::now())
            .as_millis()
            .min(u64::MAX as u128) as u64,
    }
}

fn expired(deadline: Option<Instant>) -> bool {
    match deadline {
        None => false,
        Some(d) => Instant::now() >= d,
    }
}

fn wait_tick(deadline: Option<Instant>) {
    let ms = match deadline {
        None => 1,
        Some(d) => {
            let rem = d.saturating_duration_since(Instant::now());
            rem.as_millis().clamp(1, 2) as u64
        }
    };
    thread::sleep(Duration::from_millis(ms));
}

fn timeout_error(op: &str) -> String {
    format!("{}: timed out", op)
}

fn validate_port(port: i64, allow_zero: bool, op: &str) -> Result<u16, String> {
    let low = if allow_zero { 0 } else { 1 };
    if port < low || port > 65535 {
        return Err(format!(
            "{}: port must be in {}..=65535, found {}",
            op, low, port
        ));
    }
    Ok(port as u16)
}

fn resolve(host: &str, port: u16, op: &str) -> Result<Vec<SocketAddr>, String> {
    if host.is_empty() {
        return Err(format!("{}: host must not be empty", op));
    }
    let addrs: Vec<SocketAddr> = (host, port)
        .to_socket_addrs()
        .map_err(|_| format!("{}: cannot resolve host `{}`", op, host))?
        .collect();
    if addrs.is_empty() {
        return Err(format!("{}: cannot resolve host `{}`", op, host));
    }
    Ok(addrs)
}

fn bytes_to_ram_str(bytes: &[u8], op: &str) -> Result<String, String> {
    if bytes.contains(&0) {
        return Err(format!("{}: received invalid UTF-8 or NUL byte", op));
    }
    String::from_utf8(bytes.to_vec())
        .map_err(|_| format!("{}: received invalid UTF-8 or NUL byte", op))
}

fn read_some(
    mut stream: &TcpStream,
    buf: &mut [u8],
    deadline: Option<Instant>,
    op: &str,
) -> Result<usize, String> {
    loop {
        match stream.read(buf) {
            Ok(n) => return Ok(n),
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if expired(deadline) {
                    return Err(timeout_error(op));
                }
                wait_tick(deadline);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("{}: read failed: {}", op, e)),
        }
    }
}

fn write_all_stream(
    mut stream: &TcpStream,
    data: &[u8],
    deadline: Option<Instant>,
    op: &str,
) -> Result<i64, String> {
    let mut written = 0usize;
    while written < data.len() {
        match stream.write(&data[written..]) {
            Ok(0) => return Err(format!("{}: write failed: connection closed", op)),
            Ok(n) => written += n,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if expired(deadline) {
                    return Err(timeout_error(op));
                }
                wait_tick(deadline);
            }
            Err(e) if e.kind() == ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("{}: write failed: {}", op, e)),
        }
    }
    Ok(written as i64)
}

pub fn tcp_connect(host: &str, port: i64, timeout_ms: i64) -> Result<i64, String> {
    let op = "tcp_connect";
    let port = validate_port(port, false, op)?;
    let deadline = make_deadline(timeout_ms, op)?;
    let addrs = resolve(host, port, op)?;
    let mut last_error = String::new();
    for addr in addrs {
        if expired(deadline) {
            return Err(timeout_error(op));
        }
        let result = match deadline {
            Some(_) => {
                let ms = remaining_ms(deadline).max(1);
                TcpStream::connect_timeout(&addr, Duration::from_millis(ms))
            }
            None => TcpStream::connect(addr),
        };
        match result {
            Ok(stream) => {
                if let Err(e) = stream.set_nonblocking(true) {
                    return Err(format!("{}: cannot configure socket: {}", op, e));
                }
                return Ok(register(SockEntry {
                    kind: SockKind::Stream,
                    obj: SockObj::TcpStream(stream),
                }));
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    if expired(deadline) {
        Err(timeout_error(op))
    } else if last_error.is_empty() {
        Err(format!("{}: connection failed", op))
    } else {
        Err(format!("{}: connect failed: {}", op, last_error))
    }
}

pub fn tcp_listen(host: &str, port: i64) -> Result<i64, String> {
    let op = "tcp_listen";
    let port = validate_port(port, true, op)?;
    let addrs = resolve(host, port, op)?;
    let mut last_error = String::new();
    for addr in addrs {
        match TcpListener::bind(addr) {
            Ok(listener) => {
                if let Err(e) = listener.set_nonblocking(true) {
                    return Err(format!("{}: cannot configure socket: {}", op, e));
                }
                return Ok(register(SockEntry {
                    kind: SockKind::Listener,
                    obj: SockObj::TcpListener(listener),
                }));
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    Err(format!("{}: bind failed: {}", op, last_error))
}

pub fn tcp_accept(listener: i64, timeout_ms: i64) -> Result<i64, String> {
    let op = "tcp_accept";
    let deadline = make_deadline(timeout_ms, op)?;
    let stream = with_socket(listener, Some(SockKind::Listener), op, |entry| {
        let listener = match &entry.obj {
            SockObj::TcpListener(l) => l,
            _ => unreachable!(),
        };
        loop {
            match listener.accept() {
                Ok((stream, _peer)) => return Ok(stream),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if expired(deadline) {
                        return Err(timeout_error(op));
                    }
                    wait_tick(deadline);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("{}: accept failed: {}", op, e)),
            }
        }
    })?;
    if let Err(e) = stream.set_nonblocking(true) {
        return Err(format!("{}: cannot configure socket: {}", op, e));
    }
    Ok(register(SockEntry {
        kind: SockKind::Stream,
        obj: SockObj::TcpStream(stream),
    }))
}

fn validate_max_bytes(max_bytes: i64, op: &str) -> Result<usize, String> {
    if max_bytes < 1 || max_bytes > MAX_IO_BYTES {
        return Err(format!(
            "{}: max_bytes must be in 1..={}, found {}",
            op, MAX_IO_BYTES, max_bytes
        ));
    }
    Ok(max_bytes as usize)
}

pub fn tcp_read(handle: i64, max_bytes: i64, timeout_ms: i64) -> Result<String, String> {
    let op = "tcp_read";
    let max_bytes = validate_max_bytes(max_bytes, op)?;
    let deadline = make_deadline(timeout_ms, op)?;
    let mut buf = vec![0u8; max_bytes.min(SINGLE_READ_CAP)];
    let got = with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        read_some(stream, &mut buf, deadline, op)
    })?;
    bytes_to_ram_str(&buf[..got], op)
}

pub fn tcp_read_bytes(handle: i64, max_bytes: i64, timeout_ms: i64) -> Result<Vec<i64>, String> {
    let op = "tcp_read_bytes";
    let max_bytes = validate_max_bytes(max_bytes, op)?;
    let deadline = make_deadline(timeout_ms, op)?;
    let mut buf = vec![0u8; max_bytes.min(SINGLE_READ_CAP)];
    let got = with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        read_some(stream, &mut buf, deadline, op)
    })?;
    Ok(buf[..got].iter().map(|b| *b as i64).collect())
}

pub fn tcp_read_until(
    handle: i64,
    delimiter: &str,
    max_bytes: i64,
    timeout_ms: i64,
) -> Result<String, String> {
    let op = "tcp_read_until";
    if delimiter.is_empty() {
        return Err(format!("{}: delimiter must not be empty", op));
    }
    let max_bytes = validate_max_bytes(max_bytes, op)?;
    let deadline = make_deadline(timeout_ms, op)?;
    let delim = delimiter.as_bytes();
    let mut out: Vec<u8> = Vec::new();
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        loop {
            let mut byte = [0u8; 1];
            let n = read_some(stream, &mut byte, deadline, op)?;
            if n == 0 {
                return Err(format!("{}: connection closed before delimiter", op));
            }
            out.push(byte[0]);
            if out.len() > max_bytes {
                return Err(format!("{}: exceeded max_bytes limit of {}", op, max_bytes));
            }
            if out.len() >= delim.len() && out.ends_with(delim) {
                break;
            }
        }
        Ok(())
    })?;
    bytes_to_ram_str(&out, op)
}

pub fn tcp_read_exact(handle: i64, count: i64, timeout_ms: i64) -> Result<Vec<i64>, String> {
    let op = "tcp_read_exact";
    if count < 0 || count > MAX_IO_BYTES {
        return Err(format!(
            "{}: count must be in 0..={}, found {}",
            op, MAX_IO_BYTES, count
        ));
    }
    let deadline = make_deadline(timeout_ms, op)?;
    let count = count as usize;
    let mut out = vec![0u8; count];
    let mut got = 0usize;
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        while got < count {
            let n = read_some(stream, &mut out[got..], deadline, op)?;
            if n == 0 {
                return Err(format!(
                    "{}: connection closed after {} of {} bytes",
                    op, got, count
                ));
            }
            got += n;
        }
        Ok(())
    })?;
    Ok(out.into_iter().map(|b| b as i64).collect())
}

pub fn tcp_write(handle: i64, text: &str, timeout_ms: i64) -> Result<i64, String> {
    let op = "tcp_write";
    let data = text.as_bytes();
    let deadline = make_deadline(timeout_ms, op)?;
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        write_all_stream(stream, data, deadline, op)
    })
}

pub fn tcp_write_bytes(handle: i64, bytes: &[i64], timeout_ms: i64) -> Result<i64, String> {
    let op = "tcp_write_bytes";
    let mut raw = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if !(0..=255).contains(b) {
            return Err(format!(
                "{}: byte at index {} must be in 0..=255, found {}",
                op, i, b
            ));
        }
        raw.push(*b as u8);
    }
    let deadline = make_deadline(timeout_ms, op)?;
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        write_all_stream(stream, &raw, deadline, op)
    })
}

pub fn tcp_shutdown(handle: i64, how: &str) -> Result<bool, String> {
    let op = "tcp_shutdown";
    let mode = match how {
        "read" => Shutdown::Read,
        "write" => Shutdown::Write,
        "both" => Shutdown::Both,
        _ => {
            return Err(format!(
                "{}: how must be \"read\", \"write\" or \"both\", found `{}`",
                op, how
            ))
        }
    };
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        stream
            .shutdown(mode)
            .map_err(|e| format!("{}: shutdown failed: {}", op, e))?;
        Ok(true)
    })
}

pub fn socket_close(handle: i64, op: &str) -> Result<bool, String> {
    let removed = sockets().remove(&handle);
    if removed.is_none() {
        return Err(unknown_handle(op, handle));
    }
    Ok(true)
}

pub fn tcp_local_port(handle: i64, op: &str) -> Result<i64, String> {
    with_socket(handle, None, op, |entry| {
        let addr = match &entry.obj {
            SockObj::TcpListener(l) => l.local_addr(),
            SockObj::TcpStream(s) => s.local_addr(),
            SockObj::Udp(u) => u.local_addr(),
        }
        .map_err(|e| format!("{}: local address failed: {}", op, e))?;
        Ok(addr.port() as i64)
    })
}

pub fn tcp_local_addr(handle: i64, op: &str) -> Result<String, String> {
    with_socket(handle, None, op, |entry| {
        let addr = match &entry.obj {
            SockObj::TcpListener(l) => l.local_addr(),
            SockObj::TcpStream(s) => s.local_addr(),
            SockObj::Udp(u) => u.local_addr(),
        }
        .map_err(|e| format!("{}: local address failed: {}", op, e))?;
        Ok(addr.to_string())
    })
}

pub fn tcp_peer_addr(handle: i64, op: &str) -> Result<String, String> {
    with_socket(handle, Some(SockKind::Stream), op, |entry| {
        let stream = match &entry.obj {
            SockObj::TcpStream(s) => s,
            _ => unreachable!(),
        };
        let addr = stream
            .peer_addr()
            .map_err(|e| format!("{}: peer address failed: {}", op, e))?;
        Ok(addr.to_string())
    })
}

pub fn udp_bind(host: &str, port: i64) -> Result<i64, String> {
    let op = "udp_bind";
    let port = validate_port(port, true, op)?;
    let addrs = resolve(host, port, op)?;
    let mut last_error = String::new();
    for addr in addrs {
        match UdpSocket::bind(addr) {
            Ok(sock) => {
                if let Err(e) = sock.set_nonblocking(true) {
                    return Err(format!("{}: cannot configure socket: {}", op, e));
                }
                return Ok(register(SockEntry {
                    kind: SockKind::Udp,
                    obj: SockObj::Udp(sock),
                }));
            }
            Err(e) => last_error = e.to_string(),
        }
    }
    Err(format!("{}: bind failed: {}", op, last_error))
}

pub fn udp_send_to(
    handle: i64,
    host: &str,
    port: i64,
    text: &str,
    timeout_ms: i64,
) -> Result<i64, String> {
    let op = "udp_send_to";
    let port = validate_port(port, false, op)?;
    let deadline = make_deadline(timeout_ms, op)?;
    let addrs = resolve(host, port, op)?;
    let data = text.as_bytes();
    with_socket(handle, Some(SockKind::Udp), op, |entry| {
        let sock = match &entry.obj {
            SockObj::Udp(u) => u,
            _ => unreachable!(),
        };
        let mut last_error = String::new();
        for addr in &addrs {
            loop {
                match sock.send_to(data, addr) {
                    Ok(n) => return Ok(n as i64),
                    Err(e) if e.kind() == ErrorKind::WouldBlock => {
                        if expired(deadline) {
                            return Err(timeout_error(op));
                        }
                        wait_tick(deadline);
                    }
                    Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                    Err(e) => {
                        last_error = e.to_string();
                        break;
                    }
                }
            }
        }
        Err(format!("{}: send failed: {}", op, last_error))
    })
}

pub fn udp_recv_from(
    handle: i64,
    max_bytes: i64,
    timeout_ms: i64,
) -> Result<(String, String, i64), String> {
    let op = "udp_recv_from";
    if max_bytes < 1 || max_bytes > 65536 {
        return Err(format!(
            "{}: max_bytes must be in 1..=65536, found {}",
            op, max_bytes
        ));
    }
    let deadline = make_deadline(timeout_ms, op)?;
    let mut buf = vec![0u8; max_bytes as usize];
    let (got, addr) = with_socket(handle, Some(SockKind::Udp), op, |entry| {
        let sock = match &entry.obj {
            SockObj::Udp(u) => u,
            _ => unreachable!(),
        };
        loop {
            match sock.recv_from(&mut buf) {
                Ok(result) => return Ok(result),
                Err(e) if e.kind() == ErrorKind::WouldBlock => {
                    if expired(deadline) {
                        return Err(timeout_error(op));
                    }
                    wait_tick(deadline);
                }
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(format!("{}: receive failed: {}", op, e)),
            }
        }
    })?;
    let text = bytes_to_ram_str(&buf[..got], op)?;
    Ok((text, addr.ip().to_string(), addr.port() as i64))
}
