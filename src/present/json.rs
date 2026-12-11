//! Any JSON object: title on top, then the profile's fields, with deadline
//! fields annotated.

use std::path::PathBuf;

use anyhow::{bail, Context, Result};
use chrono::NaiveDate;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use serde_json::{json, Value};

use super::{Presenter, Source};
use crate::item::{Item, ItemId};
use crate::profile::{text, ItemShape};

pub struct Json {
    pub(super) shape: ItemShape,
    pub(super) base_dir: PathBuf,
    /// `VS_TODAY`: pins today for deadline math.
    today: Option<String>,
}

impl Json {
    pub fn new(shape: ItemShape) -> Self {
        Json { shape, base_dir: PathBuf::from("."), today: std::env::var("VS_TODAY").ok().filter(|t| !t.is_empty()) }
    }

    fn today(&self) -> NaiveDate {
        self.today
            .as_deref()
            .and_then(|t| NaiveDate::parse_from_str(t, "%Y-%m-%d").ok())
            .unwrap_or_else(|| chrono::Local::now().date_naive())
    }

    fn field_spans(&self, name: &str, value: Option<&Value>) -> Vec<Span<'static>> {
        let shown = text(value);
        if !self.shape.deadlines.iter().any(|d| d == name) || shown == "—" {
            return vec![Span::raw(shown)];
        }
        let date_part = shown.split('T').next().unwrap_or_default().to_string();
        let Ok(date) = NaiveDate::parse_from_str(&date_part, "%Y-%m-%d") else {
            return vec![Span::raw(shown)];
        };
        let days = (date - self.today()).num_days();
        let red = Style::default().fg(Color::Red);
        let note = match days {
            d if d < 0 => Span::styled(format!("OVERDUE {}d", -d), red),
            0 => Span::styled("DUE TODAY", red),
            d if d <= 7 => Span::styled(format!("(in {d}d)"), Style::default().fg(Color::Yellow)),
            d => Span::styled(format!("(in {d}d)"), Style::default().add_modifier(Modifier::DIM)),
        };
        vec![Span::raw(format!("{date_part} ")), note]
    }
}

impl Presenter for Json {
    /// A JSON array, NDJSON, or an object holding the array under `shape.at`.
    fn load(&mut self, source: &Source) -> Result<Vec<Item>> {
        self.base_dir = source.base_dir.clone();
        let mut values = vec![];
        for v in serde_json::Deserializer::from_str(&source.text).into_iter::<Value>() {
            let v = v.context("could not parse input as JSON")?;
            let v = match &self.shape.at {
                Some(at) => v.get(at).cloned().with_context(|| format!("input has no `{at}` key"))?,
                None => v,
            };
            match v {
                Value::Array(a) => values.extend(a),
                other => values.push(other),
            }
        }
        values
            .into_iter()
            .enumerate()
            .map(|(i, data)| {
                let id = match data.get(&self.shape.id) {
                    Some(Value::String(s)) if !s.is_empty() => s.clone(),
                    Some(Value::Number(n)) => n.to_string(),
                    _ => bail!("item {} has no `{}`", i + 1, self.shape.id),
                };
                Ok(Item { id: ItemId(id), data })
            })
            .collect()
    }

    fn lines(&self, item: &Item) -> Text<'static> {
        let mut lines = vec![
            Line::styled(item.id.0.clone(), Style::default().add_modifier(Modifier::BOLD)),
            Line::raw(format!("  {}", self.title(item))),
        ];
        let fields = self.shape.shown(item);
        let width = fields.iter().map(|f| self.shape.label(f).chars().count()).max().unwrap_or(0);
        for f in fields {
            let mut spans = vec![
                Span::raw("  "),
                Span::styled(format!("{:width$}", self.shape.label(&f)), Style::default().add_modifier(Modifier::DIM)),
                Span::raw(" "),
            ];
            spans.extend(self.field_spans(&f, item.data.get(&f)));
            lines.push(Line::from(spans));
        }
        Text::from(lines)
    }

    fn row(&self, item: &Item) -> Line<'static> {
        Line::raw(format!("{:<14} {}", item.id.0, self.title(item)))
    }

    fn title(&self, item: &Item) -> String {
        match text(item.data.get(&self.shape.title)) {
            t if t == "—" => "(untitled)".into(),
            t => t,
        }
    }

    fn summary(&self, item: &Item) -> Value {
        let fields: serde_json::Map<String, Value> =
            self.shape.shown(item).into_iter().map(|f| (f.clone(), item.data.get(&f).cloned().unwrap_or(Value::Null))).collect();
        let mut v = json!({"id": item.id.0, "title": self.title(item), "fields": fields});
        if let Some(link) = self.open_target(item) {
            v["link"] = json!(link);
        }
        v
    }

    fn open_target(&self, item: &Item) -> Option<String> {
        self.shape.link(item, &self.base_dir)
    }

    fn finished(&self, item: &Item) -> bool {
        self.shape.is_finished(item)
    }
}
