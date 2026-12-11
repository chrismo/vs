//! Generic presenters. Anything specific to one kind of item belongs in its
//! profile, not here.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use anyhow::Result;
use ratatui::layout::Rect;
use ratatui::text::{Line, Text};
use ratatui::widgets::{Paragraph, Wrap};
use ratatui::Frame;
use ratatui_image::picker::Picker;
use ratatui_image::protocol::StatefulProtocol;
use ratatui_image::StatefulImage;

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

    /// The item as text: the whole card in a plain terminal, and the part
    /// under the picture in the TUI.
    fn lines(&self, item: &Item) -> Text<'static>;

    /// The item in full, for the comparison screen.
    fn card(&self, item: &Item, area: Rect, canvas: &mut Canvas<'_, '_>) {
        canvas.text(area, self.lines(item));
    }

    /// The item as one line, for the standing list and the report.
    fn row(&self, item: &Item) -> Line<'static>;

    fn title(&self, item: &Item) -> String;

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
        self.frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: false }), area);
    }

    /// Scales the image to fit `area`, using whatever graphics protocol the
    /// terminal supports, and falls back to half-block characters when it
    /// supports none.
    pub fn image(&mut self, path: &Path, area: Rect) -> Result<()> {
        let state = self.images.get(path)?;
        self.frame.render_stateful_widget(StatefulImage::default(), area, state);
        Ok(())
    }
}

/// Decoded images, plus the graphics protocol detected once at startup.
pub struct ImageCache {
    picker: Picker,
    decoded: HashMap<PathBuf, StatefulProtocol>,
}

impl ImageCache {
    pub fn new(picker: Picker) -> Self {
        ImageCache { picker, decoded: HashMap::new() }
    }

    /// Decoding a large image costs a noticeable fraction of a second, so the
    /// most recent few are kept.
    fn get(&mut self, path: &Path) -> Result<&mut StatefulProtocol> {
        if !self.decoded.contains_key(path) {
            if self.decoded.len() >= 8 {
                self.decoded.clear();
            }
            let img = ::image::ImageReader::open(path)?.with_guessed_format()?.decode()?;
            self.decoded.insert(path.to_path_buf(), self.picker.new_resize_protocol(img));
        }
        Ok(self.decoded.get_mut(path).expect("inserted above"))
    }

    pub fn protocol(&self) -> String {
        format!("{:?}", self.picker.protocol_type()).to_lowercase()
    }
}
