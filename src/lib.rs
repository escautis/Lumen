//! Fedra Music - offline music player for Windows.
//!
//! The crate is split so the whole application can also be driven from a bare
//! `egui::Context` (headless test harness) without the windowing backend.

pub mod app;
pub mod audio;
pub mod backdrop;
pub mod icons;
pub mod library;
pub mod spectrum;
pub mod theme;
pub mod ui;
pub mod widgets;

pub use app::*;
