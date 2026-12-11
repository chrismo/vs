use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result};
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

#[derive(Serialize, Deserialize)]
struct Entry {
    w: String,
    #[serde(default)]
    at: String,
}

type Map = BTreeMap<String, serde_json::Value>;

impl JsonStore {
    pub fn named(store: &str) -> Self {
        let base = std::env::var_os("XDG_STATE_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(".local/state"));
        JsonStore { path: base.join(format!("{store}.json")) }
    }

    /// Entries this version does not understand are kept as they are.
    fn read(&self) -> Result<Map> {
        match std::fs::read_to_string(&self.path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Map::new()),
            Err(e) => Err(e).with_context(|| format!("cannot read answer store {}", self.path.display())),
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("answer store {} is not a JSON object; fix or move it", self.path.display())),
        }
    }

    fn write(&self, map: &Map) -> Result<()> {
        let dir = self.path.parent().context("answer store path has no directory")?;
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
        let tmp = self.path.with_extension(format!("json.{}", std::process::id()));
        let result = std::fs::write(&tmp, serde_json::to_string(map)?).and_then(|()| std::fs::rename(&tmp, &self.path));
        if result.is_err() {
            let _ = std::fs::remove_file(&tmp);
        }
        result.with_context(|| format!("cannot write answer store {}", self.path.display()))
    }
}

fn home() -> PathBuf {
    std::env::var_os("HOME").map(PathBuf::from).unwrap_or_default()
}

fn key(a: &str, b: &str) -> String {
    if a < b { format!("{a}|{b}") } else { format!("{b}|{a}") }
}

fn mentions(key: &str, ids: &[ItemId]) -> bool {
    key.split('|').any(|part| ids.iter().any(|id| id.0 == part))
}

impl Store for JsonStore {
    fn answers(&self) -> Result<Vec<Answer>> {
        Ok(self
            .read()?
            .into_iter()
            .filter_map(|(k, v)| {
                let (a, b) = k.split_once('|')?;
                let e: Entry = serde_json::from_value(v).ok()?;
                let loser = if e.w == a { b } else if e.w == b { a } else { return None };
                Some(Answer { winner: ItemId(e.w), loser: ItemId(loser.into()), at: e.at })
            })
            .collect())
    }

    fn record(&mut self, answers: &[Answer]) -> Result<()> {
        if answers.is_empty() {
            return Ok(());
        }
        let mut map = self.read()?;
        for a in answers {
            let entry = Entry { w: a.winner.0.clone(), at: a.at.clone() };
            map.insert(key(&a.winner.0, &a.loser.0), serde_json::to_value(entry)?);
        }
        self.write(&map)
    }

    /// Copies the store to `<path>.bak` first, so one `mv` undoes it.
    fn forget(&mut self, ids: &[ItemId]) -> Result<usize> {
        let mut map = self.read()?;
        let before = map.len();
        map.retain(|k, _| !mentions(k, ids));
        let dropped = before - map.len();
        if dropped > 0 {
            let bak = self.path.with_extension("json.bak");
            std::fs::copy(&self.path, &bak)
                .with_context(|| format!("cannot back up {} to {}; nothing dropped", self.path.display(), bak.display()))?;
            self.write(&map)?;
        }
        Ok(dropped)
    }
}

#[derive(Default)]
pub struct MemStore {
    answers: Vec<Answer>,
}

impl Store for MemStore {
    fn answers(&self) -> Result<Vec<Answer>> {
        Ok(self.answers.clone())
    }

    fn record(&mut self, answers: &[Answer]) -> Result<()> {
        self.answers.extend(answers.iter().cloned());
        Ok(())
    }

    fn forget(&mut self, ids: &[ItemId]) -> Result<usize> {
        let before = self.answers.len();
        self.answers.retain(|a| !ids.contains(&a.winner) && !ids.contains(&a.loser));
        Ok(before - self.answers.len())
    }
}

/// How many answers `forget(ids)` would drop, without dropping them.
pub fn mentioning(answers: &[Answer], ids: &[ItemId]) -> usize {
    answers.iter().filter(|a| ids.contains(&a.winner) || ids.contains(&a.loser)).count()
}
