use std::cmp::Ordering;

use crate::item::ItemId;
use crate::store::Answer;

pub struct Knowledge {}

pub struct LoadStats {
    pub stored: usize,
    pub implied: usize,
    /// Older answers dropped because they contradicted newer ones.
    pub dropped: usize,
}

impl Knowledge {
    /// Keeps only answers where both items are in `items`, adds them newest
    /// first, drops any that would close a cycle, then closes transitively.
    pub fn build(items: &[ItemId], answers: &[Answer]) -> Self {
        todo!()
    }

    /// `Less` means `a` ranks ahead of `b`. `None` means nothing is known.
    pub fn order(&self, a: &ItemId, b: &ItemId) -> Option<Ordering> {
        todo!()
    }

    /// The new answer always survives; older edges that contradict it drop.
    pub fn learn(&mut self, answer: &Answer) {
        todo!()
    }

    pub fn beats(&self, id: &ItemId) -> usize {
        todo!()
    }

    pub fn stats(&self) -> &LoadStats {
        todo!()
    }
}
