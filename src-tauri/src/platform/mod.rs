//! Platform-specific integrations (Windows Win32 implementation + non-Windows stubs).

pub mod focus_hook;
pub mod icon_extract;
pub mod monitor;
pub mod process;
pub mod single_instance;
pub mod startup;
pub mod window;
