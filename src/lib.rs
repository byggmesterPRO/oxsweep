//! oxsweep: parallel disk explorer, build artifact sweeper, and dev cache cleaner.
//!
//! [`core`] holds the scanner, tree, detectors and cleaner and has no terminal
//! dependencies, so it can drive headless scripts. [`tui`] is the ratatui front end.

pub mod core;
pub mod tui;
