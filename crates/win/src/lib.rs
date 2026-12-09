//! Thin, safe wrappers over the Win32 APIs used by Claude Session Manager.
#![cfg(windows)]

pub mod console;
pub mod dpi;
pub mod events;
pub mod monitors;
pub mod placement;
pub mod process;
pub mod window;
