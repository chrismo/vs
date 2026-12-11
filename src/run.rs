//! The loop every interactive frontend shares: ask, record, save, repeat.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use ratatui::style::{Color, Modifier};
use ratatui::text::Text;

use crate::item::{Item, ItemId};
use crate::knowledge::Knowledge;
use crate::report::Ranked;
use crate::session::{Progress, Session, Side, Step, Tally, Verdict};
use crate::store::Store;

pub enum Reply {
    Verdict(Verdict),
    Quit,
}

pub struct Question<'a> {
    pub left: &'a Item,
    pub right: &'a Item,
    pub progress: &'a Progress,
    /// The standing list, already cut to the preview length.
    pub standing: &'a [Ranked],
}

pub trait Asker {
    fn ask(&mut self, q: &Question<'_>) -> Result<Reply>;
    fn note(&mut self, msg: &str);
}

pub enum Ended {
    Done(Vec<Ranked>, Tally),
    Quit(Tally),
}

pub struct Run<'a> {
    pub session: Session,
    pub k: Knowledge,
    pub store: &'a mut dyn Store,
    /// `None` when nothing should outlive the process.
    pub session_path: Option<PathBuf>,
    pub preview: usize,
}

impl Run<'_> {
    pub fn drive(mut self, items: &HashMap<ItemId, Item>, asker: &mut dyn Asker) -> Result<Ended> {
        loop {
            let (step, out) = self.session.next(&mut self.k, &now());
            self.store.record(&out.record)?;
            let (pair, progress) = match step {
                Step::Done(ranked) => {
                    if let Some(p) = &self.session_path {
                        let _ = std::fs::remove_file(p);
                    }
                    return Ok(Ended::Done(ranked, self.session.tally().clone()));
                }
                Step::Ask { pair, progress } => (pair, progress),
            };
            self.save()?;
            let standing = preview(self.session.standing(&self.k), self.preview);
            let q = Question { left: &items[&pair.left], right: &items[&pair.right], progress: &progress, standing: &standing };
            let verdict = match asker.ask(&q)? {
                Reply::Quit => return Ok(Ended::Quit(self.session.tally().clone())),
                Reply::Verdict(v) => v,
            };
            let out = self.session.answer(&pair, verdict, &mut self.k, &now())?;
            self.store.record(&out.record)?;
            self.save()?;
            if let Some(side) = out.flip {
                asker.note(&format!("coin flip -> {}", if side == Side::Left { "left" } else { "right" }));
            }
            if let Verdict::Tops(s) | Verdict::Bottoms(s) = verdict {
                let which = if s == Side::Left { "left" } else { "right" };
                let way = if matches!(verdict, Verdict::Tops(_)) { "rises above" } else { "drops below" };
                asker.note(&format!("{which} {way} the rest of this group"));
            }
        }
    }

    fn save(&self) -> Result<()> {
        match &self.session_path {
            Some(p) => self.session.save(p),
            None => Ok(()),
        }
    }
}

pub fn now() -> String {
    chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

/// Settled positions keep their place; the unsettled slots are filled in id
/// order, so the list only changes when something is actually placed.
pub fn preview(rows: Vec<Ranked>, n: usize) -> Vec<Ranked> {
    let mut rows: Vec<Ranked> = rows.into_iter().take(n).collect();
    let mut loose: Vec<ItemId> = rows.iter().filter(|r| r.rank.is_none()).map(|r| r.id.clone()).collect();
    loose.sort();
    let mut loose = loose.into_iter();
    for r in rows.iter_mut().filter(|r| r.rank.is_none()) {
        r.id = loose.next().expect("one per unsettled row");
    }
    rows
}

/// ratatui text as terminal escapes, for frontends that print instead of draw.
pub fn ansi(text: &Text<'_>, color: bool) -> String {
    let mut out = String::new();
    for line in &text.lines {
        for span in &line.spans {
            let style = line.style.patch(span.style);
            let mut codes = vec![];
            if color {
                if style.add_modifier.contains(Modifier::BOLD) {
                    codes.push("1");
                }
                if style.add_modifier.contains(Modifier::DIM) {
                    codes.push("2");
                }
                match style.fg {
                    Some(Color::Red) => codes.push("31"),
                    Some(Color::Green) => codes.push("32"),
                    Some(Color::Yellow) => codes.push("33"),
                    Some(Color::Cyan) => codes.push("36"),
                    _ => {}
                }
            }
            if codes.is_empty() {
                out.push_str(&span.content);
            } else {
                out.push_str(&format!("\x1b[{}m{}\x1b[0m", codes.join(";"), span.content));
            }
        }
        out.push('\n');
    }
    out
}

/// Launches `ol`/`or` targets: `VS_OPEN`, else the platform's opener.
pub fn opener() -> String {
    std::env::var("VS_OPEN")
        .ok()
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| if cfg!(target_os = "macos") { "open" } else { "xdg-open" }.into())
}
