//! Interactive ratatui front end.

pub mod app;
pub mod picker;
pub mod ui;

use std::path::PathBuf;

use anyhow::Result;

use crate::core::scanner::ScanOptions;
use app::{App, Settings};

/// Opens the terminal UI immediately and scans in the background.
pub fn run(root: PathBuf, opts: ScanOptions, settings: Settings) -> Result<()> {
    let mut terminal = ratatui::init();
    let result = App::new(root, opts, settings).run(&mut terminal);
    ratatui::restore();
    result
}
