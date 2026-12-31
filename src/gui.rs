//! Portable headless GUI runtime used by the interpreter and tests.
//!
//! Native builds use the generated C runtime for real platform windows; the
//! interpreter always provides the same window/event API backed by in-memory
//! framebuffers, which keeps `std:gui` renderer and event-loop logic testable
//! without a display server.

use std::collections::{HashMap, VecDeque};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

const MAX_DIM: i64 = 8192;
const MAX_PIXELS: i64 = 16_777_216;

#[derive(Clone, Copy)]
struct Event {
    fields: [i64; 5],
}

struct Window {
    title: String,
    width: i64,
    height: i64,
    pixels: Vec<u32>,
    events: VecDeque<Event>,
    clipboard: String,
}

struct State {
    next_id: i64,
    windows: HashMap<i64, Window>,
}

impl State {
    fn new() -> Self {
        Self {
            next_id: 1,
            windows: HashMap::new(),
        }
    }
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::new()))
}

fn lock_state() -> std::sync::MutexGuard<'static, State> {
    state().lock().unwrap_or_else(|poison| poison.into_inner())
}

fn valid_dimensions(width: i64, height: i64, what: &str) -> Result<(), String> {
    if !(1..=MAX_DIM).contains(&width) || !(1..=MAX_DIM).contains(&height) {
        let _ = what;
        return Err("window width and height must be in 1..=8192".to_string());
    }
    if width.saturating_mul(height) > MAX_PIXELS {
        return Err("window area exceeds the 16777216 pixel limit".to_string());
    }
    Ok(())
}

pub fn platform() -> String {
    "headless".to_string()
}

pub fn window_create(title: &str, width: i64, height: i64) -> Result<i64, String> {
    valid_dimensions(width, height, "gui_window_create")?;
    if title.contains('\0') {
        return Err("window title must not contain NUL bytes".to_string());
    }
    let mut st = lock_state();
    // Keep IDs positive and never reuse an ID from a destroyed window in the
    // same process, matching the runtime's monotonically increasing handles.
    let id = st.next_id;
    st.next_id += 1;
    let len = (width * height) as usize;
    st.windows.insert(
        id,
        Window {
            title: title.to_string(),
            width,
            height,
            pixels: vec![0; len],
            events: VecDeque::new(),
            clipboard: String::new(),
        },
    );
    Ok(id)
}

pub fn window_destroy(id: i64) {
    lock_state().windows.remove(&id);
}

pub fn window_set_title(id: i64, title: &str) -> bool {
    let mut st = lock_state();
    match st.windows.get_mut(&id) {
        Some(w) => {
            w.title = title.to_string();
            true
        }
        None => false,
    }
}

pub fn window_resize(id: i64, width: i64, height: i64) -> Result<(), String> {
    valid_dimensions(width, height, "gui_window_resize")?;
    let mut st = lock_state();
    let Some(w) = st.windows.get_mut(&id) else {
        return Err("unknown window handle".to_string());
    };
    w.width = width;
    w.height = height;
    w.pixels = vec![0; (width * height) as usize];
    w.events.push_back(Event {
        fields: [2, width, height, 0, 0],
    });
    Ok(())
}

pub fn window_size(id: i64) -> (i64, i64) {
    let st = lock_state();
    match st.windows.get(&id) {
        Some(w) => (w.width, w.height),
        None => (0, 0),
    }
}

pub fn window_scale(id: i64) -> f64 {
    let st = lock_state();
    if st.windows.contains_key(&id) {
        1.0
    } else {
        0.0
    }
}

pub fn present(id: i64, pixels: &[i64]) -> Result<(), String> {
    let mut st = lock_state();
    let Some(w) = st.windows.get_mut(&id) else {
        return Err("unknown window handle".to_string());
    };
    let expected = (w.width * w.height) as usize;
    if pixels.len() != expected {
        return Err(format!(
            "expected {} pixels for {}x{}, got {}",
            expected,
            w.width,
            w.height,
            pixels.len()
        ));
    }
    for (i, value) in pixels.iter().enumerate() {
        if !(0..=0xffff_ffff).contains(value) {
            return Err(format!(
                "pixel at index {} must be in 0..=4294967295, got {}",
                i, value
            ));
        }
        w.pixels[i] = *value as u32;
    }
    Ok(())
}

pub fn request_redraw(id: i64) -> bool {
    let mut st = lock_state();
    match st.windows.get_mut(&id) {
        Some(w) => {
            w.events.push_back(Event {
                fields: [3, 0, 0, 0, 0],
            });
            true
        }
        None => false,
    }
}

fn valid_scalar(code: i64) -> bool {
    (0..=0x10_ffff).contains(&code) && !(0xd800..=0xdfff).contains(&code)
}

pub fn inject_event(id: i64, kind: i64, a: i64, b: i64, c: i64, d: i64) -> bool {
    if !(1..=14).contains(&kind) {
        return false;
    }
    if kind == 10 && !valid_scalar(a) {
        return false;
    }
    let mut st = lock_state();
    match st.windows.get_mut(&id) {
        Some(w) => {
            w.events.push_back(Event {
                fields: [kind, a, b, c, d],
            });
            true
        }
        None => false,
    }
}

pub fn poll_event(id: i64, timeout_ms: i64) -> (i64, i64, i64, i64, i64) {
    let start = Instant::now();
    loop {
        {
            let mut st = lock_state();
            let Some(w) = st.windows.get_mut(&id) else {
                return (0, 0, 0, 0, 0);
            };
            if let Some(ev) = w.events.pop_front() {
                return (
                    ev.fields[0],
                    ev.fields[1],
                    ev.fields[2],
                    ev.fields[3],
                    ev.fields[4],
                );
            }
        }
        if timeout_ms == 0 {
            return (0, 0, 0, 0, 0);
        }
        if timeout_ms > 0 {
            let elapsed = start.elapsed();
            let limit = Duration::from_millis(timeout_ms as u64);
            if elapsed >= limit {
                return (0, 0, 0, 0, 0);
            }
            let remain = limit - elapsed;
            std::thread::sleep(remain.min(Duration::from_millis(5)));
        } else {
            std::thread::sleep(Duration::from_millis(5));
        }
    }
}

pub fn clipboard_get(id: i64) -> String {
    let st = lock_state();
    st.windows
        .get(&id)
        .map(|w| w.clipboard.clone())
        .unwrap_or_default()
}

pub fn clipboard_set(id: i64, text: &str) -> bool {
    let mut st = lock_state();
    match st.windows.get_mut(&id) {
        Some(w) => {
            w.clipboard = text.to_string();
            true
        }
        None => false,
    }
}
