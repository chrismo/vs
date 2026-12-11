//! One ranking run as a resumable state machine, saved between processes.
//!
//! Callers must record the answers `next`/`answer` return before saving the
//! session. A crash between the two then replays a pair the store already
//! knows, and `next` skips it.

use std::collections::HashSet;
use std::path::Path;

use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};

use crate::item::ItemId;
use crate::knowledge::Knowledge;
use crate::report::{self, Ranked};
use crate::store::Answer;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Mode {
    /// Rank from scratch. With `top`, quickselect the head and sort only that.
    Full { top: Option<usize> },
    /// Work newcomers into a ranking the store already holds: one question
    /// against the cut, then a binary search only for those that beat it.
    Place { top: usize },
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Pair {
    pub left: ItemId,
    pub right: ItemId,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub enum Verdict {
    Prefer(Side),
    /// No preference: the engine flips a coin and records the result.
    Either,
    /// That item beats everything it meets for the rest of this pass.
    Tops(Side),
    /// That item loses to everything it meets for the rest of this pass.
    Bottoms(Side),
}

#[derive(Clone, Debug, Serialize)]
pub struct Progress {
    pub asked: usize,
    /// Full: positions inside the ranked window that are final. Place:
    /// newcomers placed so far.
    pub settled: usize,
    pub window: usize,
}

#[derive(Clone, Debug)]
pub enum Step {
    Ask { pair: Pair, progress: Progress },
    Done(Vec<Ranked>),
}

/// `record` includes answers the session settled without asking (standing
/// Tops/Bottoms, a `place` newcomer losing to the whole head); store them all.
#[derive(Clone, Debug, Default)]
pub struct Outcome {
    pub record: Vec<Answer>,
    pub flip: Option<Side>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Tally {
    pub asked: usize,
    /// Comparisons the algorithm made, however they were decided.
    pub compared: usize,
    pub flips: usize,
    pub by_standing: usize,
}

impl Tally {
    pub fn reused(&self) -> usize {
        self.compared.saturating_sub(self.asked + self.by_standing)
    }
}

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub mode: Mode,
    pub items: Vec<ItemId>,
    plan: Plan,
    /// `answer` rejects any other pair, so a stale `compare` cannot land.
    pending: Option<Pair>,
    /// Saved so a resumed session makes the same pivot and coin-flip choices.
    rng: u64,
    tally: Tally,
}

// Item references below are indices into `Session::items`.

#[derive(Serialize, Deserialize)]
enum Plan {
    Sort(SortPlan),
    Place(PlacePlan),
}

#[derive(Serialize, Deserialize)]
struct SortPlan {
    order: Vec<usize>,
    settled: Vec<bool>,
    window: usize,
    todo: Vec<Range>,
    pass: Option<Pass>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
enum Range {
    Select { lo: usize, hi: usize, k: usize },
    Sort { lo: usize, hi: usize },
}

#[derive(Serialize, Deserialize)]
struct Pass {
    range: Range,
    i: usize,
    j: usize,
    standing: Option<Standing>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct Standing {
    item: usize,
    tops: bool,
}

#[derive(Serialize, Deserialize)]
struct PlacePlan {
    top: usize,
    /// Placed newcomers are spliced in, so later ones compare against them.
    ranked: Vec<usize>,
    cut: usize,
    /// Fixed at start: an answer given mid-insertion must not remove one.
    newcomers: Vec<usize>,
    placed: usize,
    current: Option<Insertion>,
    /// Lasts the whole run: the cut stays the same item until a newcomer
    /// beats it.
    standing: Option<Standing>,
}

#[derive(Serialize, Deserialize)]
struct Insertion {
    item: usize,
    /// `None` while still on the cut question, then the binary-search bounds.
    search: Option<(usize, usize)>,
}

enum Advance {
    Ask(usize, usize),
    Done,
}

impl Session {
    /// `Place` fails when the store knows nothing about these items, since
    /// there is no head to place into; `full` is what to run instead.
    pub fn start(mode: Mode, items: Vec<ItemId>, k: &Knowledge, seed: u64) -> Result<Self> {
        Self::start_with(mode, items, k, seed, &HashSet::new())
    }

    fn start_with(mode: Mode, items: Vec<ItemId>, k: &Knowledge, seed: u64, new: &HashSet<ItemId>) -> Result<Self> {
        let mut seen = HashSet::new();
        if let Some(dup) = items.iter().find(|id| !seen.insert(*id)) {
            bail!("id {} appears twice in the input", dup.0);
        }
        let n = items.len();
        let plan = match mode {
            Mode::Full { top } => {
                let window = top.filter(|&t| t < n).unwrap_or(n);
                let mut todo = vec![];
                if n > 0 {
                    todo.push(Range::Sort { lo: 0, hi: window - 1 });
                    if window < n {
                        todo.push(Range::Select { lo: 0, hi: n - 1, k: window - 1 });
                    }
                }
                Plan::Sort(SortPlan { order: (0..n).collect(), settled: vec![false; n], window, todo, pass: None })
            }
            Mode::Place { top } => {
                if top == 0 {
                    bail!("--top needs a positive count");
                }
                let is_new = |i: &usize| new.contains(&items[*i]) || !k.knows(&items[*i]);
                let (newcomers, mut ranked): (Vec<usize>, Vec<usize>) = (0..n).partition(is_new);
                if ranked.is_empty() {
                    bail!("nothing here has been compared yet - run `full` first");
                }
                ranked.sort_by_key(|&i| std::cmp::Reverse(k.beats(&items[i])));
                let cut = top.min(ranked.len());
                Plan::Place(PlacePlan { top, ranked, cut, newcomers, placed: 0, current: None, standing: None })
            }
        };
        Ok(Session { mode, items, plan, pending: None, rng: seed, tally: Tally::default() })
    }

    /// Advances past every pair `k` or a standing verdict settles and stops at
    /// the first one that needs a person. Calling it again without answering
    /// returns the same pair.
    pub fn next(&mut self, k: &mut Knowledge, now: &str) -> (Step, Outcome) {
        let mut out = Outcome::default();
        let step = match self.advance(k, now, &mut out) {
            Advance::Ask(a, b) => {
                let pair = Pair { left: self.items[a].clone(), right: self.items[b].clone() };
                self.pending = Some(pair.clone());
                Step::Ask { pair, progress: self.progress() }
            }
            Advance::Done => {
                self.pending = None;
                Step::Done(self.ranking(k))
            }
        };
        (step, out)
    }

    /// Applies a verdict to the pending pair. Errors if `pair` is not the
    /// pending one.
    pub fn answer(&mut self, pair: &Pair, verdict: Verdict, k: &mut Knowledge, now: &str) -> Result<Outcome> {
        if self.pending.as_ref() != Some(pair) {
            bail!("{} vs {} is not the pending pair", pair.left.0, pair.right.0);
        }
        let mut out = Outcome::default();
        let index = |id: &ItemId| self.items.iter().position(|x| x == id).expect("pending ids are items");
        let side_item = |s: Side| index(if s == Side::Left { &pair.left } else { &pair.right });
        let winner = match verdict {
            Verdict::Prefer(s) => s,
            Verdict::Either => {
                let s = if next_rand(&mut self.rng).is_multiple_of(2) { Side::Left } else { Side::Right };
                self.tally.flips += 1;
                out.flip = Some(s);
                s
            }
            Verdict::Tops(s) | Verdict::Bottoms(s) => {
                let tops = matches!(verdict, Verdict::Tops(_));
                let standing = Some(Standing { item: side_item(s), tops });
                match &mut self.plan {
                    Plan::Sort(p) => {
                        if let Some(pass) = &mut p.pass {
                            pass.standing = standing;
                        }
                    }
                    Plan::Place(p) => p.standing = standing,
                }
                if tops { s } else { other(s) }
            }
        };
        let (w, l) = if winner == Side::Left { (&pair.left, &pair.right) } else { (&pair.right, &pair.left) };
        let a = Answer { winner: w.clone(), loser: l.clone(), at: now.into() };
        k.learn(&a);
        out.record.push(a);
        self.tally.asked += 1;
        self.pending = None;
        Ok(out)
    }

    pub fn covers(&self, items: &[ItemId]) -> bool {
        let mine: HashSet<&ItemId> = self.items.iter().collect();
        let theirs: HashSet<&ItemId> = items.iter().collect();
        mine == theirs && items.len() == self.items.len()
    }

    /// A fresh session over a changed item list. Newcomers this one had not
    /// finished placing stay newcomers, even though the store now knows
    /// something about them.
    pub fn rebase(self, items: Vec<ItemId>, k: &Knowledge) -> Result<Self> {
        let unfinished: HashSet<ItemId> = match &self.plan {
            Plan::Place(p) => {
                let from = p.placed - usize::from(p.current.is_some());
                p.newcomers[from..].iter().map(|&i| self.items[i].clone()).collect()
            }
            Plan::Sort(_) => HashSet::new(),
        };
        let mut s = Self::start_with(self.mode, items, k, self.rng, &unfinished)?;
        s.tally = self.tally;
        Ok(s)
    }

    pub fn newcomers(&self) -> usize {
        match &self.plan {
            Plan::Place(p) => p.newcomers.len(),
            Plan::Sort(_) => 0,
        }
    }

    /// Items the store already ranks, for `place`.
    pub fn head(&self) -> usize {
        match &self.plan {
            Plan::Place(p) => p.ranked.len() - p.placed.min(p.ranked.len()),
            Plan::Sort(_) => 0,
        }
    }

    pub fn tally(&self) -> &Tally {
        &self.tally
    }

    /// The window being ranked and the order so far: positions a pivot has
    /// settled carry their rank, everything else `None`.
    pub fn standing(&self, k: &Knowledge) -> Vec<Ranked> {
        match &self.plan {
            Plan::Sort(p) => p
                .order
                .iter()
                .enumerate()
                .map(|(pos, &i)| Ranked {
                    id: self.items[i].clone(),
                    rank: p.settled[pos].then_some(pos + 1),
                    beats: k.beats(&self.items[i]),
                })
                .collect(),
            Plan::Place(p) => p
                .ranked
                .iter()
                .enumerate()
                .map(|(pos, &i)| Ranked {
                    id: self.items[i].clone(),
                    rank: (pos < p.cut).then_some(pos + 1),
                    beats: k.beats(&self.items[i]),
                })
                .collect(),
        }
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("cannot read session {}", path.display())),
            Ok(text) => serde_json::from_str(&text)
                .map(Some)
                .with_context(|| format!("session {} is unreadable; delete it to start over", path.display())),
        }
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
        std::fs::write(&tmp, serde_json::to_string(self)?)
            .and_then(|()| std::fs::rename(&tmp, path))
            .with_context(|| format!("cannot save session {}", path.display()))
    }

    fn progress(&self) -> Progress {
        let (settled, window) = match &self.plan {
            Plan::Sort(p) => (p.settled[..p.window].iter().filter(|s| **s).count(), p.window),
            Plan::Place(p) => (p.placed - usize::from(p.current.is_some()), p.newcomers.len()),
        };
        Progress { asked: self.tally.asked, settled, window }
    }

    fn ranking(&self, k: &Knowledge) -> Vec<Ranked> {
        match &self.plan {
            Plan::Sort(p) => {
                let mut rows = self.standing(k);
                for (pos, row) in rows.iter_mut().enumerate().take(p.window) {
                    row.rank = Some(pos + 1);
                }
                rows
            }
            Plan::Place(p) => report::from_knowledge(&self.items, k, Some(p.top)),
        }
    }

    fn advance(&mut self, k: &mut Knowledge, now: &str, out: &mut Outcome) -> Advance {
        let Session { items, plan, rng, tally, .. } = self;
        let mut decide = |a: usize, b: usize, standing: Option<Standing>, k: &mut Knowledge, out: &mut Outcome| {
            decide(items, a, b, standing, k, now, out, tally)
        };
        match plan {
            Plan::Sort(p) => loop {
                if let Some(pass) = &mut p.pass {
                    let (lo, hi) = pass.range.bounds();
                    if pass.j < hi {
                        let (a, b) = (p.order[pass.j], p.order[hi]);
                        match decide(a, b, pass.standing, k, out) {
                            None => return Advance::Ask(a, b),
                            Some(a_first) => {
                                if a_first {
                                    p.order.swap(pass.i, pass.j);
                                    pass.i += 1;
                                }
                                pass.j += 1;
                            }
                        }
                        continue;
                    }
                    let at = pass.i;
                    p.order.swap(at, hi);
                    p.settled[at] = true;
                    match pass.range {
                        Range::Sort { .. } => {
                            p.todo.push(Range::Sort { lo: at + 1, hi });
                            if at > lo {
                                p.todo.push(Range::Sort { lo, hi: at - 1 });
                            }
                        }
                        Range::Select { k: want, .. } if at > want => p.todo.push(Range::Select { lo, hi: at - 1, k: want }),
                        Range::Select { k: want, .. } if at < want => p.todo.push(Range::Select { lo: at + 1, hi, k: want }),
                        Range::Select { .. } => {}
                    }
                    p.pass = None;
                    continue;
                }
                let Some(range) = p.todo.pop() else { return Advance::Done };
                let (lo, hi) = range.bounds();
                if lo >= hi {
                    if lo == hi {
                        p.settled[lo] = true;
                    }
                    continue;
                }
                p.settled[lo..=hi].fill(false);
                let pivot = lo + (next_rand(rng) % (hi - lo + 1) as u64) as usize;
                p.order.swap(pivot, hi);
                p.pass = Some(Pass { range, i: lo, j: lo, standing: None });
            },
            Plan::Place(p) => loop {
                let Some(cur) = &mut p.current else {
                    let Some(&item) = p.newcomers.get(p.placed) else { return Advance::Done };
                    p.current = Some(Insertion { item, search: None });
                    p.placed += 1;
                    continue;
                };
                let t = cur.item;
                match cur.search {
                    None => {
                        let cut = p.ranked[p.cut - 1];
                        match decide(t, cut, p.standing, k, out) {
                            None => return Advance::Ask(t, cut),
                            Some(true) => cur.search = Some((0, p.cut - 1)),
                            Some(false) => {
                                for &h in &p.ranked[..p.cut] {
                                    if k.order(&items[h], &items[t]).is_none() {
                                        let a = Answer { winner: items[h].clone(), loser: items[t].clone(), at: now.into() };
                                        k.learn(&a);
                                        out.record.push(a);
                                    }
                                }
                                p.ranked.push(t);
                                p.current = None;
                            }
                        }
                    }
                    Some((lo, hi)) if lo < hi => {
                        let mid = (lo + hi) / 2;
                        match decide(t, p.ranked[mid], p.standing, k, out) {
                            None => return Advance::Ask(t, p.ranked[mid]),
                            Some(true) => cur.search = Some((lo, mid)),
                            Some(false) => cur.search = Some((mid + 1, hi)),
                        }
                    }
                    Some((at, _)) => {
                        p.ranked.insert(at, t);
                        p.current = None;
                    }
                }
            },
        }
    }
}

impl Range {
    fn bounds(&self) -> (usize, usize) {
        match *self {
            Range::Select { lo, hi, .. } | Range::Sort { lo, hi } => (lo, hi),
        }
    }
}

/// Whether `a` ranks ahead of `b`, if the knowledge or a standing verdict
/// says. A standing verdict's answer is recorded; an inference never is.
#[allow(clippy::too_many_arguments)]
fn decide(
    items: &[ItemId],
    a: usize,
    b: usize,
    standing: Option<Standing>,
    k: &mut Knowledge,
    now: &str,
    out: &mut Outcome,
    tally: &mut Tally,
) -> Option<bool> {
    if let Some(o) = k.order(&items[a], &items[b]) {
        tally.compared += 1;
        return Some(o == std::cmp::Ordering::Less);
    }
    let s = standing.filter(|s| s.item == a || s.item == b)?;
    let a_first = (s.item == a) == s.tops;
    let (w, l) = if a_first { (a, b) } else { (b, a) };
    let answer = Answer { winner: items[w].clone(), loser: items[l].clone(), at: now.into() };
    k.learn(&answer);
    out.record.push(answer);
    tally.compared += 1;
    tally.by_standing += 1;
    Some(a_first)
}

fn other(s: Side) -> Side {
    match s {
        Side::Left => Side::Right,
        Side::Right => Side::Left,
    }
}

/// splitmix64.
fn next_rand(state: &mut u64) -> u64 {
    *state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
    let mut z = *state;
    z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    z ^ (z >> 31)
}
