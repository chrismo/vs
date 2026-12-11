//! Rank anything by asking which of two comes first.
//!
//! The engine (`knowledge`, `session`, `store`, `report`) knows items only by
//! id and does no I/O to a person. Presenters (`json`, `image`) show items;
//! profiles say what the fields of one kind of item mean. Frontends (the TUI,
//! the `--next`/`compare` step commands) connect the two.

// Draft: the interfaces are real, the bodies are todo!().
#![allow(unused)]

pub mod item;
pub mod knowledge;
pub mod present;
pub mod profile;
pub mod report;
pub mod session;
pub mod store;
pub mod tui;
