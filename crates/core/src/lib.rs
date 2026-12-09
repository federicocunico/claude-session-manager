//! Domain logic for Claude Session Manager.
//!
//! Everything in this crate is platform-independent and unit-tested; Win32
//! interaction lives in `csm-win`.

pub mod attach;
pub mod claude_files;
pub mod geometry;
pub mod hook;
pub mod launch;
pub mod layout;
pub mod model;
pub mod profiles;
pub mod readiness;
pub mod registry;
pub mod restore;
pub mod resume;
pub mod status;
pub mod store;
pub mod wt_settings;
