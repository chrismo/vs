//! A picture, with the json presenter's card underneath for title and fields.

use std::path::PathBuf;

use anyhow::{Context, Result};
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::{Line, Text};

use super::json::Json;
use super::{Canvas, Presenter, Source};
use crate::item::Item;
use crate::profile::{text, ItemShape};

pub struct Image {
    text: Json,
    field: String,
}

impl Image {
    /// Errors when the profile sets no `image` field.
    pub fn new(shape: ItemShape) -> Result<Self> {
        let field = shape.image.clone().context("the image presenter needs `items.image` in the profile")?;
        Ok(Image { text: Json::new(shape), field })
    }

    fn path(&self, item: &Item) -> Option<PathBuf> {
        let rel = text(item.data.get(&self.field));
        (rel != "—").then(|| self.text.base_dir.join(rel))
    }
}

impl Presenter for Image {
    fn load(&mut self, source: &Source) -> Result<Vec<Item>> {
        self.text.load(source)
    }

    fn lines(&self, item: &Item) -> Text<'static> {
        let mut t = self.text.lines(item);
        if let Some(p) = self.path(item) {
            t.lines.push(Line::raw(format!("  {}", p.display())));
        }
        t
    }

    /// The image fills the card; the text card takes the last few rows.
    fn card(&self, item: &Item, area: Rect, canvas: &mut Canvas<'_, '_>) {
        let words = self.text.lines(item);
        let rows = (words.lines.len() as u16).min(area.height / 3);
        let [pic, below] = Layout::vertical([Constraint::Min(1), Constraint::Length(rows)]).areas(area);
        let drawn = match self.path(item) {
            Some(p) => canvas.image(&p, pic).map_err(|e| format!("cannot show {}: {e}", p.display())),
            None => Err(format!("no `{}` field", self.field)),
        };
        if let Err(msg) = drawn {
            canvas.text(pic, Text::raw(msg));
        }
        canvas.text(below, words);
    }

    fn row(&self, item: &Item) -> Line<'static> {
        self.text.row(item)
    }

    fn title(&self, item: &Item) -> String {
        self.text.title(item)
    }

    /// The text summary plus the image's absolute path, so an agent can look.
    fn summary(&self, item: &Item) -> serde_json::Value {
        let mut v = self.text.summary(item);
        if let Some(p) = self.path(item) {
            let abs = std::path::absolute(&p).unwrap_or(p);
            v["image"] = serde_json::json!(abs.display().to_string());
        }
        v
    }

    fn open_target(&self, item: &Item) -> Option<String> {
        self.text.open_target(item)
    }

    fn finished(&self, item: &Item) -> bool {
        self.text.finished(item)
    }
}
