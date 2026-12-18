//! The Tauri commands. Ones that touch the engine, disk or network are marked `async` so they
//! run off the UI thread.

pub mod board;
pub mod browser;
pub mod factories;
pub mod github;
pub mod project;
pub mod readiness;
pub mod runs;
pub mod setup;
