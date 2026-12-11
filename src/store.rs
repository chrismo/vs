use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::item::ItemId;

/// Only given answers are stored, never inferences, so a newer answer can
/// always undo an inference.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Answer {
    pub winner: ItemId,
    pub loser: ItemId,
    /// RFC 3339 UTC. The newest answer wins a contradiction.
    pub at: String,
}

pub trait Store {
    fn answers(&self) -> Result<Vec<Answer>>;
    /// Err whenever the write did not land.
    fn record(&mut self, answers: &[Answer]) -> Result<()>;
    /// Returns how many answers were dropped.
    fn forget(&mut self, ids: &[ItemId]) -> Result<usize>;
}

/// `{"A|B": {"w": "A", "at": "..."}}`, pair key sorted. Must stay compatible
/// with stores written by agent-rig's bash ticket-sort.
pub struct JsonStore {
    pub path: PathBuf,
}

impl JsonStore {
    /// `$XDG_STATE_HOME/<store>.json`.
    pub fn named(store: &str) -> Self {
        todo!()
    }
}

impl Store for JsonStore {
    fn answers(&self) -> Result<Vec<Answer>> {
        todo!()
    }

    fn record(&mut self, answers: &[Answer]) -> Result<()> {
        todo!()
    }

    fn forget(&mut self, ids: &[ItemId]) -> Result<usize> {
        todo!()
    }
}
