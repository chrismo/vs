use std::cmp::Ordering;
use std::collections::HashMap;

use crate::item::ItemId;
use crate::store::Answer;

pub struct Knowledge {
    ids: Vec<ItemId>,
    pos: HashMap<ItemId, usize>,
    /// One per pair, in arrival order; the later one wins a same-`at` tie.
    answers: Vec<Answer>,
    /// `reach[i]`: everything `i` beats, directly or transitively.
    reach: Vec<Bits>,
    stats: LoadStats,
}

#[derive(Clone, Debug, Default)]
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
        let pos = items.iter().enumerate().map(|(i, id)| (id.clone(), i)).collect();
        let mut k = Knowledge { ids: items.to_vec(), pos, answers: vec![], reach: vec![], stats: LoadStats::default() };
        for a in answers {
            k.remember(a);
        }
        k.close(None);
        k
    }

    /// `Less` means `a` ranks ahead of `b`. `None` means nothing is known.
    pub fn order(&self, a: &ItemId, b: &ItemId) -> Option<Ordering> {
        let (&i, &j) = (self.pos.get(a)?, self.pos.get(b)?);
        if self.reach[i].has(j) {
            Some(Ordering::Less)
        } else if self.reach[j].has(i) {
            Some(Ordering::Greater)
        } else {
            None
        }
    }

    /// The new answer always survives; older edges that contradict it drop.
    pub fn learn(&mut self, answer: &Answer) {
        if self.remember(answer) {
            self.close(Some(self.answers.len() - 1));
        }
    }

    pub fn beats(&self, id: &ItemId) -> usize {
        self.pos.get(id).map_or(0, |&i| self.reach[i].count())
    }

    pub fn knows(&self, id: &ItemId) -> bool {
        let Some(&i) = self.pos.get(id) else { return false };
        self.reach[i].count() > 0 || self.reach.iter().any(|r| r.has(i))
    }

    pub fn stats(&self) -> &LoadStats {
        &self.stats
    }

    fn remember(&mut self, a: &Answer) -> bool {
        if a.winner == a.loser || !self.pos.contains_key(&a.winner) || !self.pos.contains_key(&a.loser) {
            return false;
        }
        self.answers.retain(|b| !same_pair(a, b));
        self.answers.push(a.clone());
        true
    }

    /// `first` is accepted before anything else, whatever its timestamp.
    fn close(&mut self, first: Option<usize>) {
        let n = self.ids.len();
        let mut order: Vec<usize> = (0..self.answers.len()).collect();
        let key = |i: usize| (Some(i) == first, &self.answers[i].at, i);
        order.sort_by(|&x, &y| key(y).cmp(&key(x)));

        let mut direct = vec![Bits::new(n); n];
        let (mut stored, mut dropped) = (0, 0);
        for i in order {
            let (w, l) = (self.pos[&self.answers[i].winner], self.pos[&self.answers[i].loser]);
            if reachable(&direct, l).has(w) {
                dropped += 1;
            } else {
                direct[w].set(l);
                stored += 1;
            }
        }

        self.reach = (0..n).map(|x| reachable(&direct, x)).collect();
        for (x, r) in self.reach.iter_mut().enumerate() {
            r.unset(x);
        }
        let known: usize = self.reach.iter().map(Bits::count).sum();
        self.stats = LoadStats { stored, implied: known - stored, dropped };
    }
}

fn same_pair(a: &Answer, b: &Answer) -> bool {
    (a.winner == b.winner && a.loser == b.loser) || (a.winner == b.loser && a.loser == b.winner)
}

/// `from` itself included.
fn reachable(direct: &[Bits], from: usize) -> Bits {
    let mut seen = Bits::new(direct.len());
    let mut stack = vec![from];
    while let Some(u) = stack.pop() {
        if !seen.has(u) {
            seen.set(u);
            stack.extend(direct[u].iter());
        }
    }
    seen
}

#[derive(Clone)]
struct Bits(Vec<u64>);

impl Bits {
    fn new(n: usize) -> Self {
        Bits(vec![0; n.div_ceil(64)])
    }
    fn set(&mut self, i: usize) {
        self.0[i / 64] |= 1 << (i % 64);
    }
    fn unset(&mut self, i: usize) {
        self.0[i / 64] &= !(1 << (i % 64));
    }
    fn has(&self, i: usize) -> bool {
        self.0[i / 64] & (1 << (i % 64)) != 0
    }
    fn count(&self) -> usize {
        self.0.iter().map(|w| w.count_ones() as usize).sum()
    }
    fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.0
            .iter()
            .enumerate()
            .flat_map(|(w, &bits)| (0..64).filter(move |b| bits & (1 << b) != 0).map(move |b| w * 64 + b))
    }
}
