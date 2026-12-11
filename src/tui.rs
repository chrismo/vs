//!   l / ← / Enter   prefer left          r / →   prefer right
//!   m               no preference (coin flip, remembered)
//!   t then l/r      that side tops the rest of this pass
//!   b then l/r      that side bottoms the rest of this pass
//!   o then l/r      open that item
//!   q / Esc         quit (the session file stays, so the next run resumes it)
//!
//! Draws on /dev/tty, so stdout stays free for the ranking.

use std::collections::HashMap;
use std::fs::File;
use std::io::IsTerminal;

use anyhow::{Context, Result};
use ratatui::backend::CrosstermBackend;
use ratatui::crossterm::event::{self, Event, KeyCode, KeyEventKind, KeyModifiers};
use ratatui::crossterm::execute;
use ratatui::crossterm::terminal::{disable_raw_mode, enable_raw_mode, EnterAlternateScreen, LeaveAlternateScreen};
use ratatui::layout::{Constraint, Layout};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span, Text};
use ratatui::widgets::{Block, Paragraph};
use ratatui::Terminal;
use ratatui_image::picker::Picker;

use crate::item::{Item, ItemId};
use crate::present::{Canvas, ImageCache, Presenter};
use crate::profile::{PresenterKind, Profile};
use crate::run::{opener, Asker, Question, Reply};
use crate::session::{Side, Verdict};

pub struct Tui<'a> {
    terminal: Terminal<CrosstermBackend<File>>,
    images: ImageCache,
    presenter: &'a dyn Presenter,
    profile: &'a Profile,
    items: &'a HashMap<ItemId, Item>,
    note: String,
}

#[derive(Clone, Copy)]
enum Prefix {
    Tops,
    Bottoms,
    Open,
}

impl<'a> Tui<'a> {
    pub fn new(presenter: &'a dyn Presenter, profile: &'a Profile, items: &'a HashMap<ItemId, Item>) -> Result<Self> {
        // Before anything reads events: the query's reply arrives on stdin.
        let picker = match profile.presenter {
            PresenterKind::Image if std::io::stdin().is_terminal() && std::io::stdout().is_terminal() => {
                Picker::from_query_stdio().unwrap_or_else(|_| Picker::halfblocks())
            }
            _ => Picker::halfblocks(),
        };
        let mut tty = File::options()
            .read(true)
            .write(true)
            .open("/dev/tty")
            .context("no terminal to draw on; use --next and `vs compare` instead")?;
        enable_raw_mode()?;
        execute!(tty, EnterAlternateScreen)?;
        let terminal = Terminal::new(CrosstermBackend::new(tty))?;
        Ok(Tui { terminal, images: ImageCache::new(picker), presenter, profile, items, note: String::new() })
    }

    fn draw(&mut self, q: &Question<'_>, prefix: Option<Prefix>) -> Result<()> {
        let Tui { terminal, images, presenter, profile, items, note } = self;
        terminal.draw(|f| {
            let standing_rows = if q.standing.is_empty() { 0 } else { q.standing.len() as u16 + 1 };
            let [head, cards, standing, foot] = Layout::vertical([
                Constraint::Length(1),
                Constraint::Min(6),
                Constraint::Length(standing_rows.min(f.area().height / 3)),
                Constraint::Length(4),
            ])
            .areas(f.area());

            let p = q.progress;
            let dim = Style::default().add_modifier(Modifier::DIM);
            let mut status = format!("question {}  ·  {} of {} placed", p.asked + 1, p.settled, p.window);
            if matches!(profile.presenter, PresenterKind::Image) {
                status += &format!("  ·  images: {}", images.protocol());
            }
            f.render_widget(Paragraph::new(Line::styled(status, dim)), head);

            let [l, r] = Layout::horizontal([Constraint::Percentage(50), Constraint::Percentage(50)]).areas(cards);
            for (area, item, tag) in [(l, q.left, "[l] left"), (r, q.right, "[r] right")] {
                let block = Block::bordered().title(Span::styled(tag, Style::default().fg(Color::Cyan).add_modifier(Modifier::BOLD)));
                let inner = block.inner(area);
                f.render_widget(block, area);
                presenter.card(item, inner, &mut Canvas { frame: f, images });
            }

            if standing_rows > 0 {
                let mut lines = vec![Line::styled(format!("standing top {}", q.standing.len()), dim)];
                for r in q.standing {
                    let title = items.get(&r.id).map(|i| presenter.title(i)).unwrap_or_default();
                    lines.push(match r.rank {
                        Some(n) => Line::from(vec![
                            Span::styled(format!("{n:3}."), Style::default().fg(Color::Green)),
                            Span::raw(format!(" {:<14} {title}", r.id.0)),
                        ]),
                        None => Line::styled(format!("   · {:<14} {title}", r.id.0), dim),
                    });
                }
                f.render_widget(Paragraph::new(lines), standing);
            }

            let mut lines = vec![Line::styled(profile.question.clone(), Style::default().add_modifier(Modifier::BOLD))];
            if let Some(h) = &profile.hint {
                lines.push(Line::styled(h.clone(), dim));
            }
            lines.push(Line::styled(
                "l/← left  r/→ right  m either  t·side tops  b·side bottoms  o·side open  q quit",
                dim,
            ));
            let status = match prefix {
                Some(Prefix::Tops) => "tops: which side? (l/r)".to_string(),
                Some(Prefix::Bottoms) => "bottoms: which side? (l/r)".to_string(),
                Some(Prefix::Open) => "open: which side? (l/r)".to_string(),
                None => note.clone(),
            };
            lines.push(Line::styled(status, Style::default().fg(Color::Yellow)));
            f.render_widget(Paragraph::new(Text::from(lines)), foot);
        })?;
        Ok(())
    }

    fn open(&mut self, item: &Item) {
        self.note = match self.presenter.open_target(item) {
            None => format!("nothing to open for {}", item.id.0),
            Some(target) => match std::process::Command::new(opener())
                .arg(&target)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
            {
                Ok(_) => format!("opened {target}"),
                Err(e) => format!("cannot open {target}: {e}"),
            },
        };
    }
}

impl Asker for Tui<'_> {
    fn ask(&mut self, q: &Question<'_>) -> Result<Reply> {
        let mut prefix = None;
        loop {
            self.draw(q, prefix)?;
            let Event::Key(key) = event::read()? else { continue };
            if key.kind != KeyEventKind::Press {
                continue;
            }
            if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
                return Ok(Reply::Quit);
            }
            let side = match key.code {
                KeyCode::Char('l') | KeyCode::Char('1') | KeyCode::Left => Some(Side::Left),
                KeyCode::Char('r') | KeyCode::Char('2') | KeyCode::Right => Some(Side::Right),
                KeyCode::Enter if prefix.is_none() => Some(Side::Left),
                _ => None,
            };
            match (prefix.take(), side, key.code) {
                (Some(Prefix::Tops), Some(s), _) => return Ok(Reply::Verdict(Verdict::Tops(s))),
                (Some(Prefix::Bottoms), Some(s), _) => return Ok(Reply::Verdict(Verdict::Bottoms(s))),
                (Some(Prefix::Open), Some(s), _) => self.open(if s == Side::Left { q.left } else { q.right }),
                (Some(_), None, _) => self.note.clear(),
                (None, Some(s), _) => {
                    self.note.clear();
                    return Ok(Reply::Verdict(Verdict::Prefer(s)));
                }
                (None, None, KeyCode::Char('m')) => {
                    self.note.clear();
                    return Ok(Reply::Verdict(Verdict::Either));
                }
                (None, None, KeyCode::Char('t')) => prefix = Some(Prefix::Tops),
                (None, None, KeyCode::Char('b')) => prefix = Some(Prefix::Bottoms),
                (None, None, KeyCode::Char('o')) => prefix = Some(Prefix::Open),
                (None, None, KeyCode::Char('q') | KeyCode::Esc) => return Ok(Reply::Quit),
                (None, None, _) => {}
            }
        }
    }

    fn note(&mut self, msg: &str) {
        self.note = msg.to_string();
    }
}

impl Drop for Tui<'_> {
    fn drop(&mut self) {
        let _ = execute!(self.terminal.backend_mut(), LeaveAlternateScreen);
        let _ = disable_raw_mode();
        let _ = self.terminal.show_cursor();
    }
}
