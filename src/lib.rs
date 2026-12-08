//! LightMD Viewer — Visor Markdown ultraligero y nativo en Rust (egui/eframe).

pub mod block;
pub mod diagnostics;
pub mod fonts;
pub mod highlight;
pub mod inline;
pub mod parser;
pub mod registration;
pub mod theme;
pub mod viewer;

pub const VERSION: &str = env!("CARGO_PKG_VERSION");
