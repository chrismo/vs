//! A picture, with the json presenter's card underneath for title and fields.

use anyhow::Result;
use ratatui::layout::Rect;
use ratatui::text::Line;

use super::json::Json;
use super::{Canvas, Presenter, Source};
use crate::item::Item;
use crate::profile::ItemShape;

pub struct Image {
    text: Json,
    field: String,
}

impl Image {
    /// Errors when the profile sets no `image` field.
    pub fn new(shape: ItemShape) -> Result<Self> {
        todo!()
    }
}

impl Presenter for Image {
    fn load(&mut self, source: &Source) -> Result<Vec<Item>> {
        self.text.load(source)
    }

    /// The image fills the card; the text card takes the last few rows.
    fn card(&self, item: &Item, area: Rect, canvas: &mut Canvas<'_, '_>) {
        todo!()
    }

    fn row(&self, item: &Item) -> Line<'static> {
        self.text.row(item)
    }

    /// The text summary plus the image's absolute path, so an agent can look.
    fn summary(&self, item: &Item) -> serde_json::Value {
        todo!()
    }

    fn open_target(&self, item: &Item) -> Option<String> {
        self.text.open_target(item)
    }

    fn finished(&self, item: &Item) -> bool {
        self.text.finished(item)
    }
}
