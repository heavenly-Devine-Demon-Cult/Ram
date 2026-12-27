//! Interpreter-side terminal primitives for the 0.45 TUI layer.
//!
//! Native programs use the termios/poll runtime emitted by `codegen::runtime`.
//! The interpreter uses the system `stty` utility to save/restore raw mode so it
//! needs no platform termios layout, and libc `poll`/`read` for timed single-byte
//! input. All functions are POSIX-oriented and currently verified on
//! Android/Termux.

use std::io::{self, IsTerminal, Write};
use std::os::raw::{c_int, c_short, c_ulong, c_void};
use std::process::{Command, Stdio};
use std::sync::{Mutex, OnceLock};

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: c_short,
    revents: c_short,
}

const POLLIN: c_short = 0x0001;
const POLLERR: c_short = 0x0008;
const POLLHUP: c_short = 0x0010;
const POLLNVAL: c_short = 0x0020;

extern "C" {
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
    fn read(fd: c_int, buf: *mut c_void, count: usize) -> isize;
}

struct TermState {
    saved: Option<String>,
}

fn state() -> &'static Mutex<TermState> {
    static STATE: OnceLock<Mutex<TermState>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(TermState { saved: None }))
}

pub(crate) fn is_tty() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

fn run_stty(args: &[&str]) -> Result<std::process::Output, String> {
    Command::new("stty")
        .args(args)
        .stdin(Stdio::inherit())
        .output()
        .map_err(|e| format!("cannot run `stty`: {}", e))
}

pub(crate) fn enter_raw() -> Result<bool, String> {
    if !is_tty() {
        return Ok(false);
    }
    let mut st = state()
        .lock()
        .map_err(|_| "terminal state lock poisoned".to_string())?;
    if st.saved.is_some() {
        return Ok(true);
    }
    let saved = run_stty(&["-g"])?;
    if !saved.status.success() {
        return Err(format!(
            "cannot read terminal settings: {}",
            String::from_utf8_lossy(&saved.stderr).trim()
        ));
    }
    let saved_text = String::from_utf8_lossy(&saved.stdout).trim().to_string();
    if saved_text.is_empty() {
        return Err("cannot read terminal settings: empty stty state".to_string());
    }
    let applied = run_stty(&["raw", "-echo"])?;
    if !applied.status.success() {
        let _ = run_stty(&[saved_text.as_str()]);
        return Err(format!(
            "cannot enter raw terminal mode: {}",
            String::from_utf8_lossy(&applied.stderr).trim()
        ));
    }
    st.saved = Some(saved_text);
    Ok(true)
}

pub(crate) fn leave_raw() -> Result<(), String> {
    let saved = {
        let mut st = state()
            .lock()
            .map_err(|_| "terminal state lock poisoned".to_string())?;
        st.saved.take()
    };
    let Some(saved) = saved else {
        return Ok(());
    };
    let restored = run_stty(&[saved.as_str()])?;
    if !restored.status.success() {
        return Err(format!(
            "cannot restore terminal settings: {}",
            String::from_utf8_lossy(&restored.stderr).trim()
        ));
    }
    Ok(())
}

fn env_positive(name: &str) -> Option<i64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v > 0)
}

pub(crate) fn size() -> (i64, i64) {
    let mut cols = 80_i64;
    let mut rows = 24_i64;
    if is_tty() {
        if let Ok(out) = run_stty(&["size"]) {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut parts = text.split_whitespace();
                if let (Some(r), Some(c)) = (parts.next(), parts.next()) {
                    if let (Ok(r), Ok(c)) = (r.parse::<i64>(), c.parse::<i64>()) {
                        if r > 0 && c > 0 {
                            return (c, r);
                        }
                    }
                }
            }
        }
    }
    if let Some(c) = env_positive("COLUMNS") {
        cols = c;
    }
    if let Some(r) = env_positive("LINES") {
        rows = r;
    }
    (cols, rows)
}

pub(crate) fn read_byte(timeout_ms: i64) -> Result<Option<i64>, String> {
    if timeout_ms < -1 {
        return Err("terminal read timeout must be -1 (wait forever) or non-negative".to_string());
    }
    let timeout = if timeout_ms < 0 {
        -1
    } else if timeout_ms > c_int::MAX as i64 {
        c_int::MAX
    } else {
        timeout_ms as c_int
    };
    loop {
        let mut pfd = PollFd {
            fd: 0,
            events: POLLIN,
            revents: 0,
        };
        let rc = unsafe { poll(&mut pfd as *mut PollFd, 1, timeout) };
        if rc < 0 {
            let err = io::Error::last_os_error();
            if err.kind() == io::ErrorKind::Interrupted {
                continue;
            }
            return Err(format!("cannot poll terminal input: {}", err));
        }
        if rc == 0 {
            return Ok(None);
        }
        if pfd.revents & POLLNVAL != 0 {
            return Err("cannot poll terminal input: invalid stdin descriptor".to_string());
        }
        if pfd.revents & (POLLIN | POLLHUP | POLLERR) == 0 {
            continue;
        }
        let mut byte: u8 = 0;
        let n = unsafe { read(0, &mut byte as *mut u8 as *mut c_void, 1) };
        if n == 1 {
            return Ok(Some(byte as i64));
        }
        if n == 0 {
            return Ok(None);
        }
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::Interrupted {
            continue;
        }
        return Err(format!("cannot read terminal input: {}", err));
    }
}

pub(crate) fn write(text: &str) -> Result<(), String> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|_| out.flush())
        .map_err(|e| format!("cannot write to terminal output: {}", e))
}
