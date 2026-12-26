//! Pure, OS-independent core logic for **LUNA Focus Fader**.
//!
//! Architecture follows strict layer separation:
//! - `names`: Process/executable name normalization and display naming.
//! - `json`: Dependency-free strict JSON parser/writer for atomic config persistence.
//! - `config`: Schema-versioned configuration, atomic save, file-stamp conflict check,
//!   corruption backup/repair, and lightweight recovery-marker persistence.
//! - `device_filter`: Active output chain filtering (default console + communications
//!   + virtual mixer chains such as SteelSeries Sonar) and system-sound exclusion.
//! - `ownership`: Session ownership tracking, manual user-intervention detection,
//!   and restore-block safety.
//! - `fade`: Smooth deceleration-curve volume fade interpolation (150–250ms target).
//! - `engine`: Focus transition state machine, intermediate foreground history,
//!   timed pause (`pause_until`), and crash-recovery queue.

pub mod config;
pub mod device_filter;
pub mod engine;
pub mod fade;
pub mod grouping;
pub mod json;
pub mod names;
pub mod ownership;
