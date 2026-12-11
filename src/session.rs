//! One ranking run as a resumable state machine, saved between processes.
//!
//! Callers must record the answers `next`/`answer` return before saving the
//! session. A crash between the two then replays a pair the store already
//! knows, and `next` skips it.

use std::path::Path;

use anyhow::Result;
use serde::{Deserialize, Serialize};

use crate::item::ItemId;
use crate::knowledge::Knowledge;
use crate::report::Ranked;
use crate::store::Answer;

#[derive(Clone, Debug, Serialize, Deserialize)]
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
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
    /// Positions inside the ranked window that are final.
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

#[derive(Serialize, Deserialize)]
pub struct Session {
    pub mode: Mode,
    pub items: Vec<ItemId>,
    plan: Plan,
    /// `answer` rejects any other pair, so a stale `compare` cannot land.
    pending: Option<Pair>,
    /// Saved so a resumed session makes the same pivot and coin-flip choices.
    rng: u64,
    asked: usize,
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
enum Standing {
    PivotTops,
    PivotBottoms,
    ItemTops(usize),
    ItemBottoms(usize),
}

#[derive(Serialize, Deserialize)]
struct PlacePlan {
    /// Placed newcomers are spliced in, so later ones compare against them.
    ranked: Vec<usize>,
    cut: usize,
    /// Fixed at start: an answer given mid-insertion must not remove one.
    newcomers: Vec<usize>,
    current: Option<Insertion>,
    standing: Option<Standing>,
}

#[derive(Serialize, Deserialize)]
struct Insertion {
    item: usize,
    /// `None` while still on the cut question, then the binary-search bounds.
    search: Option<(usize, usize)>,
}

impl Session {
    /// `Place` fails when the store knows nothing about these items, since
    /// there is no head to place into; `full` is what to run instead.
    pub fn start(mode: Mode, items: Vec<ItemId>, k: &Knowledge, seed: u64) -> Result<Self> {
        todo!()
    }

    /// Advances past every pair `k` or a standing verdict settles and stops at
    /// the first one that needs a person. Calling it again without answering
    /// returns the same pair.
    pub fn next(&mut self, k: &mut Knowledge, now: &str) -> (Step, Outcome) {
        todo!()
    }

    /// Applies a verdict to the pending pair. Errors if `pair` is not the
    /// pending one.
    pub fn answer(&mut self, pair: &Pair, verdict: Verdict, k: &mut Knowledge, now: &str) -> Result<Outcome> {
        todo!()
    }

    pub fn covers(&self, items: &[ItemId]) -> bool {
        todo!()
    }

    /// A fresh session over a changed item list. Newcomers this one had not
    /// finished placing stay newcomers, even though the store now knows
    /// something about them.
    pub fn rebase(self, items: Vec<ItemId>, k: &Knowledge) -> Result<Self> {
        todo!()
    }

    pub fn load(path: &Path) -> Result<Option<Self>> {
        todo!()
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        todo!()
    }
}
