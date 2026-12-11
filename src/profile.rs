//! Saved options for one kind of item. The file format is these structs.

use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use crate::item::Item;

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    #[serde(default)]
    pub presenter: PresenterKind,
    /// Answer store path under `$XDG_STATE_HOME`, without `.json`. Profiles
    /// that name the same store share answers.
    #[serde(default = "default_store")]
    pub store: String,
    #[serde(default = "default_question")]
    pub question: String,
    pub hint: Option<String>,
    #[serde(default)]
    pub items: ItemShape,
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PresenterKind {
    #[default]
    Json,
    Image,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ItemShape {
    /// Key holding the item array, e.g. `images` for `{"images": [...]}`.
    /// Unset: the input is the array itself, or NDJSON.
    pub at: Option<String>,
    pub id: String,
    pub title: String,
    /// Shown on the card, in this order. Unset: every field but id and title.
    pub fields: Option<Vec<String>>,
    /// Fields holding a date or datetime, shown with how far off it is:
    /// OVERDUE 3d, DUE TODAY, (in 5d).
    pub deadlines: Vec<String>,
    /// Link templates; the first that fully resolves wins. `{field}` is an
    /// item field, `${VAR}` an environment variable. A result that is not a
    /// URL is a path relative to the input file.
    pub links: Vec<String>,
    pub finished: Option<Finished>,
    /// Image presenter only: the field holding the image path, relative to
    /// the input file.
    pub image: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Finished {
    pub field: String,
    /// Exact, case-insensitive: "Almost Done" is not Done.
    pub values: Vec<String>,
}

impl Default for Profile {
    fn default() -> Self {
        Profile {
            presenter: PresenterKind::Json,
            store: default_store(),
            question: default_question(),
            hint: None,
            items: ItemShape::default(),
        }
    }
}

impl Default for ItemShape {
    fn default() -> Self {
        ItemShape {
            at: None,
            id: "id".into(),
            title: "title".into(),
            fields: None,
            deadlines: vec![],
            links: vec![],
            finished: None,
            image: None,
        }
    }
}

fn default_store() -> String {
    "vs/default".into()
}

fn default_question() -> String {
    "Which comes first?".into()
}

impl Profile {
    /// A path if `name` contains a slash, otherwise
    /// `$XDG_CONFIG_HOME/vs/profiles/<name>.json`.
    pub fn load(name: &str) -> Result<Self> {
        todo!()
    }
}

impl ItemShape {
    pub fn is_finished(&self, item: &Item) -> bool {
        todo!()
    }

    pub fn link(&self, item: &Item, base_dir: &Path) -> Option<String> {
        todo!()
    }
}
