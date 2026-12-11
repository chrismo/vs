//! Saved options for one kind of item. The file format is these structs.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use serde::Deserialize;
use serde_json::Value;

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
    /// What one item is called in messages; the plural adds an "s".
    #[serde(default = "default_noun")]
    pub noun: String,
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
    /// Card labels for fields whose capitalized name reads wrong: `{"sla": "SLA"}`.
    pub names: BTreeMap<String, String>,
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
            noun: default_noun(),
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
            names: BTreeMap::new(),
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

fn default_noun() -> String {
    "item".into()
}

impl Profile {
    /// A path if `name` contains a slash, otherwise
    /// `$XDG_CONFIG_HOME/vs/profiles/<name>.json`.
    pub fn load(name: &str) -> Result<Self> {
        let path = if name.contains('/') {
            PathBuf::from(name)
        } else {
            let base = std::env::var_os("XDG_CONFIG_HOME")
                .filter(|v| !v.is_empty())
                .map(PathBuf::from)
                .unwrap_or_else(|| PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".config"));
            base.join("vs/profiles").join(format!("{name}.json"))
        };
        let text = std::fs::read_to_string(&path).with_context(|| format!("cannot read profile {}", path.display()))?;
        serde_json::from_str(&text).with_context(|| format!("profile {}", path.display()))
    }

    pub fn nouns(&self, n: usize) -> String {
        if n == 1 { self.noun.clone() } else { format!("{}s", self.noun) }
    }
}

impl ItemShape {
    pub fn is_finished(&self, item: &Item) -> bool {
        let Some(f) = &self.finished else { return false };
        let Some(v) = item.data.get(&f.field).and_then(Value::as_str) else { return false };
        f.values.iter().any(|want| want.trim().eq_ignore_ascii_case(v.trim()))
    }

    pub fn link(&self, item: &Item, base_dir: &Path) -> Option<String> {
        self.links.iter().find_map(|t| {
            let filled = fill(t, &item.data)?;
            Some(if filled.contains("://") { filled } else { base_dir.join(filled).display().to_string() })
        })
    }

    pub fn label(&self, field: &str) -> String {
        if let Some(name) = self.names.get(field) {
            return name.clone();
        }
        let mut c = field.chars();
        c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
    }

    pub fn shown(&self, item: &Item) -> Vec<String> {
        match &self.fields {
            Some(f) => f.clone(),
            None => item
                .data
                .as_object()
                .map(|o| o.keys().filter(|k| **k != self.id && **k != self.title).cloned().collect())
                .unwrap_or_default(),
        }
    }
}

/// How a field reads on a card: null, "" and [] are an em dash, arrays join
/// with commas.
pub fn text(v: Option<&Value>) -> String {
    match v {
        None | Some(Value::Null) => "—".into(),
        Some(Value::String(s)) if s.is_empty() => "—".into(),
        Some(Value::String(s)) => s.clone(),
        Some(Value::Array(a)) if a.is_empty() => "—".into(),
        Some(Value::Array(a)) => a.iter().map(|x| text(Some(x))).collect::<Vec<_>>().join(", "),
        Some(other) => other.to_string(),
    }
}

/// `None` when any `{field}` or `${VAR}` is missing or empty.
fn fill(template: &str, data: &Value) -> Option<String> {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        let env = start > 0 && rest.as_bytes()[start - 1] == b'$';
        out.push_str(&rest[..if env { start - 1 } else { start }]);
        let end = start + rest[start..].find('}')?;
        let name = &rest[start + 1..end];
        let value = if env {
            std::env::var(name).ok().filter(|v| !v.is_empty())?
        } else {
            let t = text(data.get(name));
            if t == "—" {
                return None;
            }
            t
        };
        out.push_str(&value);
        rest = &rest[end + 1..];
    }
    out.push_str(rest);
    Some(out)
}
