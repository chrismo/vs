//! A plain prompt on stderr, answers read one line at a time. What scripted
//! runs (`--answers`) and terminals without a TUI (`--plain`) use.

use std::collections::HashMap;
use std::io::{BufRead, Write};

use anyhow::Result;
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};

use crate::item::{Item, ItemId};
use crate::present::Presenter;
use crate::profile::Profile;
use crate::run::{ansi, opener, Asker, Question, Reply};
use crate::session::{Side, Verdict};

pub struct LineAsker<'a> {
    pub input: Box<dyn BufRead + 'a>,
    pub presenter: &'a dyn Presenter,
    pub profile: &'a Profile,
    pub items: &'a HashMap<ItemId, Item>,
    pub color: bool,
}

impl LineAsker<'_> {
    fn print(&self, text: Text<'_>) {
        eprint!("{}", ansi(&text, self.color));
    }

    fn dim(s: impl Into<String>) -> Span<'static> {
        Span::styled(s.into(), Style::default().add_modifier(Modifier::DIM))
    }

    fn card(&self, item: &Item, tag: &str) -> Text<'static> {
        let mut t = self.presenter.lines(item);
        if let Some(first) = t.lines.first_mut() {
            first.spans.insert(0, Span::styled(format!("[{tag}] "), Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)));
        }
        t
    }

    fn open(&self, item: &Item) {
        match self.presenter.open_target(item) {
            None => eprintln!("\nnothing to open for {}: the profile's links did not resolve", item.id.0),
            Some(target) => {
                eprintln!("\nopening {target}");
                if std::process::Command::new(opener()).arg(&target).status().map_or(true, |s| !s.success()) {
                    eprintln!("open failed");
                }
            }
        }
    }
}

impl Asker for LineAsker<'_> {
    fn ask(&mut self, q: &Question<'_>) -> Result<Reply> {
        let mut screen = vec![Line::raw(""), Line::from(Self::dim("─".repeat(64)))];
        if !q.standing.is_empty() {
            screen.push(Line::from(Self::dim(format!("standing top {}", q.standing.len()))));
            for r in q.standing {
                let title = self.items.get(&r.id).map(|i| self.presenter.title(i)).unwrap_or_default();
                screen.push(match r.rank {
                    Some(n) => Line::from(vec![
                        Span::styled(format!("  {n:2}."), Style::default().fg(Color::Green)),
                        Span::raw(format!(" {:<14} {title}", r.id.0)),
                    ]),
                    None => Line::from(Self::dim(format!("  {:>2}·  {:<14} {title}", "", r.id.0))),
                });
            }
            screen.push(Line::raw(""));
        }
        let p = q.progress;
        screen.push(Line::from(Self::dim(format!("question {}  ·  {} of {} placed", p.asked + 1, p.settled, p.window))));
        screen.push(Line::raw(""));
        self.print(Text::from(screen));
        self.print(self.card(q.left, "l"));
        eprintln!();
        self.print(self.card(q.right, "r"));
        let mut tail = vec![
            Line::raw(""),
            Line::from(vec![
                Span::styled(self.profile.question.clone(), Style::default().add_modifier(Modifier::BOLD)),
                Span::raw("  [l] left  [r] right  [m] no preference"),
            ]),
        ];
        if let Some(h) = &self.profile.hint {
            tail.push(Line::from(Self::dim(format!("  {h}"))));
        }
        self.print(Text::from(tail));
        eprint!("{}", ansi(&Text::from(Line::from(Self::dim("  [rt/rb] right tops/bottoms the group  [lt/lb] left does  [ol/or] open  [q] quit  "))), self.color).trim_end_matches('\n'));
        let _ = std::io::stderr().flush();

        loop {
            let mut line = String::new();
            if self.input.read_line(&mut line)? == 0 {
                eprintln!("\n(no more input)");
                return Ok(Reply::Quit);
            }
            let v = match line.trim().to_lowercase().as_str() {
                "l" | "1" | "" => Verdict::Prefer(Side::Left),
                "r" | "2" => Verdict::Prefer(Side::Right),
                "m" => Verdict::Either,
                "rt" | "t" => Verdict::Tops(Side::Right),
                "rb" | "b" => Verdict::Bottoms(Side::Right),
                "lt" => Verdict::Tops(Side::Left),
                "lb" => Verdict::Bottoms(Side::Left),
                "ol" | "o1" | "o" => {
                    self.open(q.left);
                    eprint!("choice? ");
                    continue;
                }
                "or" | "o2" => {
                    self.open(q.right);
                    eprint!("choice? ");
                    continue;
                }
                "q" => return Ok(Reply::Quit),
                _ => {
                    eprint!("? ");
                    continue;
                }
            };
            return Ok(Reply::Verdict(v));
        }
    }

    fn note(&mut self, msg: &str) {
        eprintln!("{}", ansi(&Text::from(Line::from(Self::dim(msg.to_string()))), self.color).trim_end());
    }
}
