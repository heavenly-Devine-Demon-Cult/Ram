//! Pure helpers for the 0.41 system and data standard library builtins.
//!
//! The interpreter calls these Rust functions directly; the C backend mirrors
//! them in `src/codegen/runtime.rs`. Keeping the validation rules and error
//! wording here makes parity tests easy to audit.

use std::fs;
use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

fn byte_array(bytes: &[i64], op: &str) -> Result<Vec<u8>, String> {
    let mut out = Vec::with_capacity(bytes.len());
    for (i, v) in bytes.iter().enumerate() {
        if !(0..=255).contains(v) {
            return Err(format!(
                "{}: byte at index {} must be in 0..=255, found {}",
                op, i, v
            ));
        }
        out.push(*v as u8);
    }
    Ok(out)
}

pub fn str_to_bytes(text: &str) -> Vec<i64> {
    text.as_bytes().iter().map(|b| *b as i64).collect()
}

pub fn bytes_to_str(bytes: &[i64], op: &str) -> Result<Option<String>, String> {
    let raw = byte_array(bytes, op)?;
    if raw.contains(&0) {
        return Ok(None);
    }
    Ok(String::from_utf8(raw).ok())
}

pub fn bytes_to_hex(bytes: &[i64], op: &str) -> Result<String, String> {
    let raw = byte_array(bytes, op)?;
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(raw.len() * 2);
    for b in raw {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    Ok(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn hex_to_bytes(text: &str) -> Option<Vec<i64>> {
    let raw = text.as_bytes();
    if raw.len() % 2 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity(raw.len() / 2);
    let mut i = 0;
    while i < raw.len() {
        let hi = hex_nibble(raw[i])?;
        let lo = hex_nibble(raw[i + 1])?;
        out.push(((hi << 4) | lo) as i64);
        i += 2;
    }
    Some(out)
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn bytes_to_base64(bytes: &[i64], op: &str) -> Result<String, String> {
    let raw = byte_array(bytes, op)?;
    let mut out = String::with_capacity(((raw.len() + 2) / 3) * 4);
    let mut i = 0;
    while i < raw.len() {
        let b0 = raw[i] as u32;
        let b1 = if i + 1 < raw.len() {
            raw[i + 1] as u32
        } else {
            0
        };
        let b2 = if i + 2 < raw.len() {
            raw[i + 2] as u32
        } else {
            0
        };
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64[((n >> 18) & 63) as usize] as char);
        out.push(B64[((n >> 12) & 63) as usize] as char);
        if i + 1 < raw.len() {
            out.push(B64[((n >> 6) & 63) as usize] as char);
        } else {
            out.push('=');
        }
        if i + 2 < raw.len() {
            out.push(B64[(n & 63) as usize] as char);
        } else {
            out.push('=');
        }
        i += 3;
    }
    Ok(out)
}

fn b64_value(b: u8) -> Option<u32> {
    match b {
        b'A'..=b'Z' => Some((b - b'A') as u32),
        b'a'..=b'z' => Some((b - b'a' + 26) as u32),
        b'0'..=b'9' => Some((b - b'0' + 52) as u32),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

pub fn base64_to_bytes(text: &str) -> Option<Vec<i64>> {
    let raw = text.as_bytes();
    if raw.len() % 4 != 0 {
        return None;
    }
    if raw.is_empty() {
        return Some(Vec::new());
    }
    let mut out = Vec::with_capacity((raw.len() / 4) * 3);
    let mut i = 0;
    while i < raw.len() {
        let pad = if raw[i + 2] == b'=' && raw[i + 3] == b'=' {
            2
        } else if raw[i + 3] == b'=' {
            1
        } else {
            0
        };
        if (pad == 2 && i + 4 != raw.len()) || (pad == 1 && i + 4 != raw.len()) {
            return None;
        }
        let c0 = b64_value(raw[i])?;
        let c1 = b64_value(raw[i + 1])?;
        let c2 = if raw[i + 2] == b'=' {
            0
        } else {
            b64_value(raw[i + 2])?
        };
        let c3 = if raw[i + 3] == b'=' {
            0
        } else {
            b64_value(raw[i + 3])?
        };
        if raw[i + 2] == b'=' && raw[i + 3] != b'=' {
            return None;
        }
        let n = (c0 << 18) | (c1 << 12) | (c2 << 6) | c3;
        out.push(((n >> 16) & 0xff) as i64);
        if pad < 2 {
            out.push(((n >> 8) & 0xff) as i64);
        }
        if pad == 0 {
            out.push((n & 0xff) as i64);
        }
        if pad == 2 && (c1 & 0x0f) != 0 {
            return None;
        }
        if pad == 1 && (c2 & 0x03) != 0 {
            return None;
        }
        i += 4;
    }
    Some(out)
}

pub fn utf8_valid(text: &str) -> bool {
    std::str::from_utf8(text.as_bytes()).is_ok()
}

fn trim_trailing_slashes(path: &str) -> &str {
    let mut end = path.len();
    while end > 0 && path.as_bytes()[end - 1] == b'/' {
        end -= 1;
    }
    &path[..end]
}

pub fn path_basename(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let trimmed = trim_trailing_slashes(path);
    if trimmed.is_empty() {
        return String::new();
    }
    match trimmed.rfind('/') {
        Some(i) => trimmed[i + 1..].to_string(),
        None => trimmed.to_string(),
    }
}

pub fn path_dirname(path: &str) -> String {
    if path.is_empty() {
        return String::new();
    }
    let trimmed = trim_trailing_slashes(path);
    if trimmed.is_empty() {
        return "/".to_string();
    }
    match trimmed.rfind('/') {
        None => String::new(),
        Some(0) => "/".to_string(),
        Some(i) => {
            let prefix = &trimmed[..i];
            let p = trim_trailing_slashes(prefix);
            if p.is_empty() {
                "/".to_string()
            } else {
                p.to_string()
            }
        }
    }
}

pub fn path_extension(path: &str) -> String {
    let base = path_basename(path);
    match base.rfind('.') {
        Some(i) if i > 0 && i + 1 < base.len() => base[i + 1..].to_string(),
        _ => String::new(),
    }
}

pub fn path_join(base: &str, child: &str) -> String {
    if base.is_empty() {
        return child.to_string();
    }
    if child.is_empty() {
        return base.to_string();
    }
    if child.starts_with('/') {
        return child.to_string();
    }
    if base == "/" {
        return format!("/{}", child);
    }
    format!("{}/{}", trim_trailing_slashes(base), child)
}

pub fn path_normalize(path: &str) -> String {
    if path.is_empty() {
        return ".".to_string();
    }
    let absolute = path.starts_with('/');
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            if let Some(last) = parts.last() {
                if *last != ".." {
                    parts.pop();
                    continue;
                }
            }
            if !absolute {
                parts.push(part);
            }
        } else {
            parts.push(part);
        }
    }
    let joined = parts.join("/");
    if absolute {
        if joined.is_empty() {
            "/".to_string()
        } else {
            format!("/{}", joined)
        }
    } else if joined.is_empty() {
        ".".to_string()
    } else {
        joined
    }
}

pub fn list_dir(path: &str) -> Result<Vec<String>, String> {
    let rd = fs::read_dir(path).map_err(|e| format!("cannot list directory `{}`: {}", path, e))?;
    let mut names = Vec::new();
    for entry in rd {
        let entry = entry.map_err(|e| format!("cannot list directory `{}`: {}", path, e))?;
        let name = entry.file_name();
        names.push(name.to_string_lossy().into_owned());
    }
    names.sort_by(|a, b| a.as_bytes().cmp(b.as_bytes()));
    Ok(names)
}

pub fn make_dir(path: &str) -> Result<(), String> {
    fs::create_dir(path).map_err(|e| format!("cannot create directory `{}`: {}", path, e))
}

pub fn make_dir_all(path: &str) -> Result<(), String> {
    fs::create_dir_all(path).map_err(|e| format!("cannot create directory `{}`: {}", path, e))
}

pub fn remove_dir(path: &str) -> Result<(), String> {
    fs::remove_dir(path).map_err(|e| format!("cannot remove directory `{}`: {}", path, e))
}

pub fn remove_dir_all(path: &str) -> Result<(), String> {
    fs::remove_dir_all(path).map_err(|e| format!("cannot remove directory `{}`: {}", path, e))
}

pub fn rename_path(old: &str, new: &str) -> Result<(), String> {
    fs::rename(old, new).map_err(|e| format!("cannot rename `{}` to `{}`: {}", old, new, e))
}

pub fn copy_file(old: &str, new: &str) -> Result<(), String> {
    fs::copy(old, new)
        .map(|_| ())
        .map_err(|e| format!("cannot copy `{}` to `{}`: {}", old, new, e))
}

pub fn file_size(path: &str) -> Result<i64, String> {
    let meta = fs::metadata(path).map_err(|e| format!("cannot stat `{}`: {}", path, e))?;
    Ok(meta.len() as i64)
}

pub fn is_file(path: &str) -> bool {
    Path::new(path).is_file()
}

pub fn is_dir(path: &str) -> bool {
    Path::new(path).is_dir()
}

pub fn path_exists(path: &str) -> bool {
    Path::new(path).exists()
}

pub fn cwd() -> Result<String, String> {
    let p = std::env::current_dir().map_err(|e| format!("cannot get current directory: {}", e))?;
    p.into_os_string()
        .into_string()
        .map_err(|_| "current directory is not valid UTF-8".to_string())
}

pub fn set_cwd(path: &str) -> Result<(), String> {
    std::env::set_current_dir(path)
        .map_err(|e| format!("cannot change directory to `{}`: {}", path, e))
}

fn command_args(args: &[String]) -> Result<(), String> {
    for a in args {
        if a.contains('\0') {
            return Err("command argument contains a NUL byte".to_string());
        }
    }
    Ok(())
}

pub fn run_command(program: &str, args: &[String]) -> Result<i64, String> {
    if program.is_empty() {
        return Err("cannot run empty command name".to_string());
    }
    command_args(args)?;
    let status = Command::new(program)
        .args(args)
        .status()
        .map_err(|e| format!("cannot run command `{}`: {}", program, e))?;
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt;
        if let Some(code) = status.code() {
            Ok(code as i64)
        } else if let Some(sig) = status.signal() {
            Ok(128 + sig as i64)
        } else {
            Ok(1)
        }
    }
    #[cfg(not(unix))]
    {
        Ok(status.code().unwrap_or(1) as i64)
    }
}

pub fn command_output(program: &str, args: &[String]) -> Result<String, String> {
    if program.is_empty() {
        return Err("cannot run empty command name".to_string());
    }
    command_args(args)?;
    let out = Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .output()
        .map_err(|e| format!("cannot run command `{}`: {}", program, e))?;
    String::from_utf8(out.stdout)
        .map_err(|_| format!("command `{}` produced invalid UTF-8 output", program))
}

pub fn set_env(name: &str, value: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('=') || name.contains('\0') || value.contains('\0') {
        return Err("invalid environment variable name or value".to_string());
    }
    #[allow(unused_unsafe)]
    unsafe {
        std::env::set_var(name, value);
    }
    Ok(())
}

pub fn unset_env(name: &str) -> Result<(), String> {
    if name.is_empty() || name.contains('=') || name.contains('\0') {
        return Err("invalid environment variable name".to_string());
    }
    #[allow(unused_unsafe)]
    unsafe {
        std::env::remove_var(name);
    }
    Ok(())
}

pub fn now_secs() -> Result<i64, String> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before the Unix epoch".to_string())?;
    Ok(d.as_secs() as i64)
}

pub fn now_ms() -> Result<i64, String> {
    let d = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "system clock is before the Unix epoch".to_string())?;
    Ok(d.as_millis() as i64)
}

pub fn sleep_ms(ms: i64) -> Result<(), String> {
    if ms < 0 {
        return Err(format!("sleep duration must be non-negative, found {}", ms));
    }
    std::thread::sleep(std::time::Duration::from_millis(ms as u64));
    Ok(())
}

fn civil_from_days(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (y + if m <= 2 { 1 } else { 0 }, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = y - if m <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = (y - era * 400) as u64;
    let m = m as u64;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d as u64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe as i64 - 719468
}

pub fn format_utc(secs: i64) -> Result<String, String> {
    let mut days = secs.div_euclid(86400);
    let rem = secs.rem_euclid(86400);
    let _ = &mut days;
    let (year, month, day) = civil_from_days(days);
    if !(0..=9999).contains(&year) {
        return Err(format!("UTC year {} is outside 0000..=9999", year));
    }
    let hour = rem / 3600;
    let minute = (rem % 3600) / 60;
    let second = rem % 60;
    Ok(format!(
        "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
        year, month, day, hour, minute, second
    ))
}

fn parse_digits(bytes: &[u8], start: usize, len: usize) -> Option<i64> {
    let mut v = 0i64;
    for &b in bytes.get(start..start + len)? {
        if !b.is_ascii_digit() {
            return None;
        }
        v = v * 10 + (b - b'0') as i64;
    }
    Some(v)
}

pub fn parse_utc(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 20
        || b[4] != b'-'
        || b[7] != b'-'
        || b[10] != b'T'
        || b[13] != b':'
        || b[16] != b':'
        || b[19] != b'Z'
    {
        return None;
    }
    let year = parse_digits(b, 0, 4)?;
    let month = parse_digits(b, 5, 2)? as u32;
    let day = parse_digits(b, 8, 2)? as u32;
    let hour = parse_digits(b, 11, 2)?;
    let minute = parse_digits(b, 14, 2)?;
    let second = parse_digits(b, 17, 2)?;
    if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let mdays = match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => {
            if leap {
                29
            } else {
                28
            }
        }
        _ => return None,
    };
    if day < 1 || day > mdays {
        return None;
    }
    let days = days_from_civil(year, month, day);
    Some(days * 86400 + hour * 3600 + minute * 60 + second)
}

pub fn string_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    for i in 0..=bytes.len() {
        if i == bytes.len() || bytes[i] == b'\n' {
            if i == bytes.len() && start == bytes.len() {
                break;
            }
            let mut end = i;
            if end > start && bytes[end - 1] == b'\r' {
                end -= 1;
            }
            out.push(text[start..end].to_string());
            start = i + 1;
        }
    }
    out
}

/// Unicode code points of `text`, each as a one-character string.
pub fn string_chars(text: &str) -> Vec<String> {
    text.chars().map(|c| c.to_string()).collect()
}

/// Extract `length` Unicode code points starting at `start`. Bounds and negative
/// values are errors, matching the native runtime's messages.
pub fn substr_codepoints(text: &str, start: i64, length: i64) -> Result<String, String> {
    if start < 0 {
        return Err(format!("substr start must be non-negative, got {}", start));
    }
    if length < 0 {
        return Err(format!(
            "substr length must be non-negative, got {}",
            length
        ));
    }
    let total = text.chars().count() as i64;
    if start > total || length > total - start {
        return Err(format!(
            "substr range out of bounds: start {}, length {}, string length {}",
            start, length, total
        ));
    }
    Ok(text
        .chars()
        .skip(start as usize)
        .take(length as usize)
        .collect())
}

pub fn pad_string(text: &str, width: i64, fill: &str, at_start: bool) -> Result<String, String> {
    if width < 0 {
        return Err(format!("pad width must be non-negative, found {}", width));
    }
    let fill_chars: Vec<char> = fill.chars().collect();
    if fill_chars.len() != 1 {
        return Err("pad fill must be exactly one Unicode character".to_string());
    }
    let cur = text.chars().count() as i64;
    if cur >= width {
        return Ok(text.to_string());
    }
    let mut padding = String::new();
    for _ in 0..(width - cur) {
        padding.push(fill_chars[0]);
    }
    if at_start {
        Ok(format!("{}{}", padding, text))
    } else {
        Ok(format!("{}{}", text, padding))
    }
}

pub fn is_ascii(text: &str) -> bool {
    text.is_ascii()
}

// ---- SHA-256 / HMAC-SHA-256 / random / constant-time comparison ----

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

pub fn sha256_bytes(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_be_bytes());
    for chunk in msg.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let (mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh) =
            (h[0], h[1], h[2], h[3], h[4], h[5], h[6], h[7]);
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }
    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hex_lower(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

pub fn sha256_hex(text: &str) -> String {
    hex_lower(&sha256_bytes(text.as_bytes()))
}

pub fn hmac_sha256_hex(key: &str, message: &str) -> String {
    let mut k = [0u8; 64];
    let key_bytes = key.as_bytes();
    if key_bytes.len() > 64 {
        let digest = sha256_bytes(key_bytes);
        k[..32].copy_from_slice(&digest);
    } else {
        k[..key_bytes.len()].copy_from_slice(key_bytes);
    }
    let mut ipad = [0x36u8; 64];
    let mut opad = [0x5cu8; 64];
    for i in 0..64 {
        ipad[i] ^= k[i];
        opad[i] ^= k[i];
    }
    let mut inner = Vec::with_capacity(64 + message.len());
    inner.extend_from_slice(&ipad);
    inner.extend_from_slice(message.as_bytes());
    let inner_hash = sha256_bytes(&inner);
    let mut outer = Vec::with_capacity(64 + 32);
    outer.extend_from_slice(&opad);
    outer.extend_from_slice(&inner_hash);
    hex_lower(&sha256_bytes(&outer))
}

pub fn random_bytes(count: i64) -> Result<Vec<i64>, String> {
    if count < 0 {
        return Err(format!(
            "random byte count must be non-negative, found {}",
            count
        ));
    }
    if count > 16 * 1024 * 1024 {
        return Err("random byte count is too large (limit 16777216)".to_string());
    }
    let mut f =
        fs::File::open("/dev/urandom").map_err(|e| format!("cannot open `/dev/urandom`: {}", e))?;
    let mut buf = vec![0u8; count as usize];
    f.read_exact(&mut buf)
        .map_err(|e| format!("cannot read `/dev/urandom`: {}", e))?;
    Ok(buf.into_iter().map(|b| b as i64).collect())
}

pub fn constant_time_eq(a: &str, b: &str) -> bool {
    let x = a.as_bytes();
    let y = b.as_bytes();
    let mut diff = (x.len() ^ y.len()) as u8;
    let n = x.len().min(y.len());
    for i in 0..n {
        diff |= x[i] ^ y[i];
    }
    diff == 0 && x.len() == y.len()
}

#[allow(dead_code)]
fn copy_stream(mut from: fs::File, mut to: fs::File) -> std::io::Result<()> {
    let mut buf = [0u8; 8192];
    loop {
        let n = from.read(&mut buf)?;
        if n == 0 {
            break;
        }
        to.write_all(&buf[..n])?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_hmac_vectors() {
        assert_eq!(
            sha256_hex("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            hmac_sha256_hex("key", "The quick brown fox jumps over the lazy dog"),
            "f7bc83f430538424b13298e6aa6fb143ef4d59a14946175997479dbc2d1a3cd8"
        );
    }

    #[test]
    fn time_roundtrip_and_validation() {
        assert_eq!(format_utc(0).unwrap(), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(951782400).unwrap(), "2000-02-29T00:00:00Z");
        assert_eq!(parse_utc("1970-01-01T00:00:00Z"), Some(0));
        assert_eq!(parse_utc("2000-02-29T00:00:00Z"), Some(951782400));
        assert_eq!(parse_utc("1900-02-29T00:00:00Z"), None);
        assert_eq!(parse_utc("1970-01-01 00:00:00Z"), None);
    }

    #[test]
    fn encoding_roundtrips() {
        let b = str_to_bytes("hi");
        assert_eq!(bytes_to_hex(&b, "test").unwrap(), "6869");
        assert_eq!(hex_to_bytes("6869"), Some(b.clone()));
        assert_eq!(bytes_to_base64(&b, "test").unwrap(), "aGk=");
        assert_eq!(base64_to_bytes("aGk="), Some(b));
        assert_eq!(bytes_to_str(&[0xff], "test").unwrap(), None);
    }

    #[test]
    fn path_helpers() {
        assert_eq!(path_join("a", "b"), "a/b");
        assert_eq!(path_join("a/", "b"), "a/b");
        assert_eq!(path_join("a", "/b"), "/b");
        assert_eq!(path_normalize("a/./b/../c"), "a/c");
        assert_eq!(path_normalize("/a/../../b"), "/b");
        assert_eq!(path_normalize("a/../../b"), "../b");
        assert_eq!(path_basename("/a/b/c.txt"), "c.txt");
        assert_eq!(path_dirname("/a/b/c.txt"), "/a/b");
        assert_eq!(path_extension("/a/b/c.tar.gz"), "gz");
        assert_eq!(path_extension("/a/.hidden"), "");
    }
}
