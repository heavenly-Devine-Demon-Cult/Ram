//! Embedded C runtime fragments.
//!
//! The runtime is split into a portable core (`c_runtime/core.inc`) and a
//! selected platform layer (`platform_posix.inc` or `platform_windows.inc`).
//! `target::RuntimePlatform` decides which platform layer is concatenated into
//! the generated C translation unit.

use crate::target::RuntimePlatform;

pub(crate) const CORE: &str = include_str!("c_runtime/core.inc");
pub(crate) const GUI_COMMON: &str = include_str!("c_runtime/gui_common.inc");
pub(crate) const PLATFORM_POSIX: &str = include_str!("c_runtime/platform_posix.inc");
pub(crate) const PLATFORM_WINDOWS: &str = include_str!("c_runtime/platform_windows.inc");

/// Assemble the emitted C runtime for the selected target platform layer.
pub(crate) fn header_for(platform: RuntimePlatform) -> String {
    let mut out = String::with_capacity(CORE.len() + GUI_COMMON.len() + PLATFORM_POSIX.len());
    out.push_str(CORE);
    out.push('\n');
    out.push_str(GUI_COMMON);
    out.push('\n');
    match platform {
        RuntimePlatform::Posix => out.push_str(PLATFORM_POSIX),
        RuntimePlatform::Windows => out.push_str(PLATFORM_WINDOWS),
    }
    out.push('\n');
    out
}
