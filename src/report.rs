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
    let mut order: Vec<&ItemId> = items.iter().collect();
    order.sort_by_key(|id| std::cmp::Reverse(k.beats(id)));
    let above = |a: &ItemId, b: &ItemId| k.order(a, b) == Some(std::cmp::Ordering::Less);
    let n = order.len();
    (0..n)
        .take(limit.unwrap_or(n))
        .map(|i| {
            let separated = (i == 0 || above(order[i - 1], order[i])) && (i + 1 == n || above(order[i], order[i + 1]));
            Ranked { id: order[i].clone(), rank: separated.then_some(i + 1), beats: k.beats(order[i]) }
        })
        .collect()
}
