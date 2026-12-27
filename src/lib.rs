//! Stenogram as a library, so that tests can run every command on a fake Telegram.

pub mod app;
pub mod approval;
pub mod cli;
pub mod error;
#[cfg(target_os = "macos")]
pub mod macos;
pub mod signals;
pub mod td;
pub mod telegram;
pub mod term;
pub mod text;
pub mod time;
pub mod vault;
