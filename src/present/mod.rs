//! Generic presenters. Anything specific to one kind of item belongs in its
//! profile, not here.

use std::path::{Path, PathBuf};

use anyhow::Result;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::Frame;

use crate::item::Item;
use crate::profile::{PresenterKind, Profile};

pub mod image;
pub mod json;

pub fn build(profile: &Profile) -> Result<Box<dyn Presenter>> {
    Ok(match profile.presenter {
        PresenterKind::Json => Box::new(json::Json::new(profile.items.clone())),
        PresenterKind::Image => Box::new(image::Image::new(profile.items.clone())?),
    })
}

/// The raw input and the directory it came from, which relative paths in it
/// (images, file links) are resolved against.
pub struct Source {
    pub text: String,
    pub base_dir: PathBuf,
}

pub trait Presenter {
    fn load(&mut self, source: &Source) -> Result<Vec<Item>>;

    /// The item in full, for the comparison screen.
    fn card(&self, item: &Item, area: Rect, canvas: &mut Canvas<'_, '_>);

    /// The item as one line, for the standing list and the report.
    fn row(&self, item: &Item) -> Line<'static>;

    /// What `--next --json` shows an agent about the item.
    fn summary(&self, item: &Item) -> serde_json::Value;

    /// What `ol`/`or` opens: a URL or a file path.
    fn open_target(&self, item: &Item) -> Option<String>;

    fn finished(&self, item: &Item) -> bool;
}

/// What a presenter draws on. The TUI owns it, which keeps image decoding and
/// the terminal's graphics protocol out of the presenters.
pub struct Canvas<'f, 'b> {
    pub frame: &'f mut Frame<'b>,
    pub images: &'f mut ImageCache,
}

impl Canvas<'_, '_> {
    pub fn text(&mut self, area: Rect, text: Text<'_>) {
        todo!()
    }

    /// Scales the image to fit `area`, using whatever graphics protocol the
    /// terminal supports, and falls back to text blocks when it supports none.
    pub fn image(&mut self, path: &Path, area: Rect) -> Result<()> {
        todo!()
    }
}

/// Decoded images, plus the graphics protocol detected once at startup. Will
/// be backed by ratatui-image.
pub struct ImageCache {}
