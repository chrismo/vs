use serde::Serialize;

use crate::item::ItemId;
use crate::knowledge::Knowledge;

#[derive(Clone, Debug, Serialize)]
pub struct Ranked {
    pub id: ItemId,
    /// `None` when the answers do not establish this position.
    pub rank: Option<usize>,
    pub beats: usize,
}

/// Copeland score over the partial order. A row is unranked when the answers
/// do not separate it from the row above or below it.
pub fn from_knowledge(items: &[ItemId], k: &Knowledge, limit: Option<usize>) -> Vec<Ranked> {
    todo!()
}
