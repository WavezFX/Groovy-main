//! Win32 + Direct2D + DirectWrite spike (option a: extend the native island).
//!
//! One layered, top-most, per-pixel-alpha window (`UpdateLayeredWindow`, the
//! same path as `src-tauri/src/native_island/win.rs`), drawn by Direct2D's
//! software DC render target into a 32-bit DIB, text by DirectWrite (system
//! font fallback, colour emoji, Arabic RTL, Devanagari shaping). Floating
//! capsules: a top bar, 30 chat bubbles + a code block in a scrolling log,
//! an input pill with a caret, IME placement (IMM32), paste, and an accent
//! Send. AccessKit exposes the window, log, input and Send to UI Automation.
//! Zero frames at rest: a 16 ms timer runs only while the log scrolls.
//! Escape writes stats (SPIKE_STATS) and exits.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(not(windows))]
fn main() {
    eprintln!("win32-d2d is a Windows spike");
}

#[cfg(windows)]
include!("../../common/content.rs");

#[cfg(windows)]
mod spike;

#[cfg(windows)]
fn main() {
    spike::run();
}
