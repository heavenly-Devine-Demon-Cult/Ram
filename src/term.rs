//! Interpreter-side terminal primitives for the 0.45 TUI layer.
//!
//! Native programs use the platform runtime emitted by `codegen::runtime`.
//! On POSIX the interpreter uses the `stty` utility to save/restore raw mode so
//! it needs no platform termios layout, and libc `poll`/`read` for timed
//! single-byte input. On Windows it uses Win32 console mode/read APIs directly
//! through a tiny FFI layer. This keeps the compiler dependency-free.

use std::io::{self, IsTerminal, Write};
use std::sync::{Mutex, OnceLock};

pub(crate) fn is_tty() -> bool {
    io::stdin().is_terminal() && io::stdout().is_terminal()
}

fn env_positive(name: &str) -> Option<i64> {
    std::env::var(name)
        .ok()
        .and_then(|v| v.trim().parse::<i64>().ok())
        .filter(|v| *v > 0)
}

pub(crate) fn write(text: &str) -> Result<(), String> {
    let mut out = io::stdout().lock();
    out.write_all(text.as_bytes())
        .and_then(|_| out.flush())
        .map_err(|e| format!("cannot write to terminal output: {}", e))
}

#[cfg(unix)]
mod platform {
    use super::*;
    use std::os::raw::{c_int, c_short, c_ulong, c_void};
    use std::process::{Command, Stdio};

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
            return Err(
                "terminal read timeout must be -1 (wait forever) or non-negative".to_string(),
            );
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
}

#[cfg(windows)]
mod platform {
    use super::*;
    use std::ffi::c_void;

    type Handle = *mut c_void;

    #[repr(C)]
    struct Coord {
        x: i16,
        y: i16,
    }

    #[repr(C)]
    struct SmallRect {
        left: i16,
        top: i16,
        right: i16,
        bottom: i16,
    }

    #[repr(C)]
    struct ConsoleScreenBufferInfo {
        dw_size: Coord,
        dw_cursor_position: Coord,
        w_attributes: u16,
        sr_window: SmallRect,
        dw_maximum_window_size: Coord,
    }

    const STD_INPUT_HANDLE: u32 = -10_i32 as u32;
    const STD_OUTPUT_HANDLE: u32 = -11_i32 as u32;
    const ENABLE_PROCESSED_INPUT: u32 = 0x0001;
    const ENABLE_LINE_INPUT: u32 = 0x0002;
    const ENABLE_ECHO_INPUT: u32 = 0x0004;
    const ENABLE_PROCESSED_OUTPUT: u32 = 0x0001;
    const ENABLE_VIRTUAL_TERMINAL_PROCESSING: u32 = 0x0004;
    const WAIT_OBJECT_0: u32 = 0x0000_0000;
    const WAIT_TIMEOUT: u32 = 0x0000_0102;
    const WAIT_FAILED: u32 = 0xFFFF_FFFF;
    const INFINITE: u32 = 0xFFFF_FFFF;

    extern "system" {
        fn GetStdHandle(n_std_handle: u32) -> Handle;
        fn GetConsoleMode(h_console_handle: Handle, lp_mode: *mut u32) -> i32;
        fn SetConsoleMode(h_console_handle: Handle, dw_mode: u32) -> i32;
        fn GetConsoleScreenBufferInfo(
            h_console_output: Handle,
            lp_console_screen_buffer_info: *mut ConsoleScreenBufferInfo,
        ) -> i32;
        fn WaitForSingleObject(h_handle: Handle, dw_milliseconds: u32) -> u32;
        fn ReadFile(
            h_file: Handle,
            lp_buffer: *mut u8,
            n_number_of_bytes_to_read: u32,
            lp_number_of_bytes_read: *mut u32,
            lp_overlapped: *mut c_void,
        ) -> i32;
    }

    struct TermState {
        raw: bool,
        saved_in_mode: u32,
        saved_out_mode: u32,
    }

    fn state() -> &'static Mutex<TermState> {
        static STATE: OnceLock<Mutex<TermState>> = OnceLock::new();
        STATE.get_or_init(|| {
            Mutex::new(TermState {
                raw: false,
                saved_in_mode: 0,
                saved_out_mode: 0,
            })
        })
    }

    pub(crate) fn enter_raw() -> Result<bool, String> {
        if !is_tty() {
            return Ok(false);
        }
        let mut st = state()
            .lock()
            .map_err(|_| "terminal state lock poisoned".to_string())?;
        if st.raw {
            return Ok(true);
        }
        let hin = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let hout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let mut in_mode = 0_u32;
        let mut out_mode = 0_u32;
        if unsafe { GetConsoleMode(hin, &mut in_mode) } == 0
            || unsafe { GetConsoleMode(hout, &mut out_mode) } == 0
        {
            return Err(format!(
                "cannot read terminal settings: {}",
                io::Error::last_os_error()
            ));
        }
        let new_in = in_mode & !(ENABLE_ECHO_INPUT | ENABLE_LINE_INPUT | ENABLE_PROCESSED_INPUT);
        let new_out = out_mode | ENABLE_PROCESSED_OUTPUT | ENABLE_VIRTUAL_TERMINAL_PROCESSING;
        if unsafe { SetConsoleMode(hin, new_in) } == 0 {
            return Err(format!(
                "cannot enter raw terminal mode: {}",
                io::Error::last_os_error()
            ));
        }
        if unsafe { SetConsoleMode(hout, new_out) } == 0 {
            let _ = unsafe { SetConsoleMode(hin, in_mode) };
            return Err(format!(
                "cannot enter raw terminal mode: {}",
                io::Error::last_os_error()
            ));
        }
        st.raw = true;
        st.saved_in_mode = in_mode;
        st.saved_out_mode = out_mode;
        Ok(true)
    }

    pub(crate) fn leave_raw() -> Result<(), String> {
        let saved = {
            let mut st = state()
                .lock()
                .map_err(|_| "terminal state lock poisoned".to_string())?;
            if !st.raw {
                return Ok(());
            }
            let saved = (st.saved_in_mode, st.saved_out_mode);
            st.raw = false;
            saved
        };
        let hin = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let hout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let ok_in = unsafe { SetConsoleMode(hin, saved.0) } != 0;
        let ok_out = unsafe { SetConsoleMode(hout, saved.1) } != 0;
        if !ok_in || !ok_out {
            return Err(format!(
                "cannot restore terminal settings: {}",
                io::Error::last_os_error()
            ));
        }
        Ok(())
    }

    pub(crate) fn size() -> (i64, i64) {
        let hout = unsafe { GetStdHandle(STD_OUTPUT_HANDLE) };
        let mut info = ConsoleScreenBufferInfo {
            dw_size: Coord { x: 0, y: 0 },
            dw_cursor_position: Coord { x: 0, y: 0 },
            w_attributes: 0,
            sr_window: SmallRect {
                left: 0,
                top: 0,
                right: 0,
                bottom: 0,
            },
            dw_maximum_window_size: Coord { x: 0, y: 0 },
        };
        if unsafe { GetConsoleScreenBufferInfo(hout, &mut info) } != 0 {
            let cols = (info.sr_window.right - info.sr_window.left + 1) as i64;
            let rows = (info.sr_window.bottom - info.sr_window.top + 1) as i64;
            if cols > 0 && rows > 0 {
                return (cols, rows);
            }
        }
        (
            env_positive("COLUMNS").unwrap_or(80),
            env_positive("LINES").unwrap_or(24),
        )
    }

    pub(crate) fn read_byte(timeout_ms: i64) -> Result<Option<i64>, String> {
        if timeout_ms < -1 {
            return Err(
                "terminal read timeout must be -1 (wait forever) or non-negative".to_string(),
            );
        }
        let wait_ms = if timeout_ms < 0 {
            INFINITE
        } else {
            timeout_ms.min(u32::MAX as i64 - 1) as u32
        };
        let hin = unsafe { GetStdHandle(STD_INPUT_HANDLE) };
        let rc = unsafe { WaitForSingleObject(hin, wait_ms) };
        if rc == WAIT_TIMEOUT {
            return Ok(None);
        }
        if rc == WAIT_FAILED || rc != WAIT_OBJECT_0 {
            return Err(format!(
                "cannot wait for terminal input: {}",
                io::Error::last_os_error()
            ));
        }
        let mut byte = 0_u8;
        let mut got = 0_u32;
        let ok = unsafe { ReadFile(hin, &mut byte, 1, &mut got, std::ptr::null_mut()) };
        if ok == 0 {
            return Err(format!(
                "cannot read terminal input: {}",
                io::Error::last_os_error()
            ));
        }
        if got == 1 {
            Ok(Some(byte as i64))
        } else {
            Ok(None)
        }
    }
}

pub(crate) use platform::{enter_raw, leave_raw, read_byte, size};
