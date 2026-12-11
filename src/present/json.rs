//! Any JSON object: title on top, then the profile's fields, with deadline
//! fields annotated.

use std::path::PathBuf;

use anyhow::Result;
use ratatui::layout::Rect;
use ratatui::text::Line;

use super::{Canvas, Presenter, Source};
use crate::item::Item;
use crate::profile::ItemShape;

pub struct Json {
    pub(super) shape: ItemShape,
    pub(super) base_dir: PathBuf,
    /// `VS_TODAY`: pins today for deadline math.
    today: Option<String>,
}

impl Json {
    pub fn new(shape: ItemShape) -> Self {
        todo!()
    }
}

impl Presenter for Json {
    /// A JSON array, NDJSON, or an object holding the array under `shape.at`.
    /// Null, "" and [] all display as an em dash.
    fn load(&mut self, source: &Source) -> Result<Vec<Item>> {
        todo!()
    }

    fn card(&self, item: &Item, area: Rect, canvas: &mut Canvas<'_, '_>) {
        todo!()
    }

    fn row(&self, item: &Item) -> Line<'static> {
        todo!()
    }

    fn summary(&self, item: &Item) -> serde_json::Value {
        todo!()
    }

    fn open_target(&self, item: &Item) -> Option<String> {
        self.shape.link(item, &self.base_dir)
    }

    fn finished(&self, item: &Item) -> bool {
        self.shape.is_finished(item)
    }
}
