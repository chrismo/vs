use std::collections::HashMap;
use std::io::{IsTerminal, Read};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use anyhow::{bail, Context, Result};
use clap::{Args, Parser, Subcommand};
use serde_json::{json, Value};

use vs::item::{Item, ItemId};
use vs::knowledge::Knowledge;
use vs::line::LineAsker;
use vs::present::{self, Presenter, Source};
use vs::profile::{Finished, PresenterKind, Profile};
use vs::report::{self, Ranked};
use vs::run::{self, ansi, Asker, Ended, Run};
use vs::session::{Mode, Pair, Session, Side, Step, Tally, Verdict};
use vs::store::{self, JsonStore, MemStore, Store};
use vs::tui::Tui;

/// Rank anything by asking which of two comes first.
#[derive(Parser)]
#[command(name = "vs")]
struct Cli {
    /// Saved options for one kind of item: a name under
    /// $XDG_CONFIG_HOME/vs/profiles/, or a path to a profile file.
    #[arg(long, global = true)]
    profile: Option<String>,

    /// Overrides the profile's presenter.
    #[arg(long, global = true, value_parser = ["json", "image"])]
    presenter: Option<String>,

    /// Use this answer store file instead of the profile's; `none` keeps
    /// answers in memory only.
    #[arg(long, global = true, env = "VS_STORE_FILE")]
    store_file: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Rank a list from scratch.
    Full {
        #[arg(long, value_parser = positive)]
        top: Option<usize>,
        /// Print this many rows even though only --top are ranked.
        #[arg(long, value_parser = positive)]
        show: Option<usize>,
        #[command(flatten)]
        out: Output,
        #[command(flatten)]
        ask: Asking,
        #[command(flatten)]
        input: Input,
    },
    /// Work new items into a ranking you already trust.
    Place {
        #[arg(long, value_parser = positive, default_value_t = 10)]
        top: usize,
        #[command(flatten)]
        out: Output,
        #[command(flatten)]
        ask: Asking,
        #[command(flatten)]
        input: Input,
    },
    /// The current ranking from stored answers. Asks nothing. With no input,
    /// ranks every item the store knows, by id.
    Report {
        #[arg(long, value_parser = positive)]
        top: Option<usize>,
        #[arg(long)]
        json: bool,
        #[command(flatten)]
        input: Input,
    },
    /// Forget answers about items the input says are finished.
    Prune {
        /// Write. It is a dry run otherwise.
        #[arg(long)]
        apply: bool,
        /// Comma-separated values that count as finished, instead of the
        /// profile's.
        #[arg(long)]
        finished: Option<String>,
        #[command(flatten)]
        input: Input,
    },
    /// Record one verdict on the active session's pending pair (step API).
    /// Exits nonzero if A B is not the pending pair or the write fails.
    Compare {
        a: String,
        b: String,
        #[command(flatten)]
        verdict: VerdictArgs,
    },
}

#[derive(Args)]
struct Output {
    #[arg(long)]
    json: bool,
    /// Don't ask anything: print the next pair (or the finished ranking) and
    /// exit. Starts the session if there is none, resumes it otherwise.
    #[arg(long)]
    next: bool,
}

#[derive(Args)]
struct Asking {
    /// Read answers one per line from this file instead of the TUI.
    #[arg(long, env = "VS_INPUT")]
    answers: Option<PathBuf>,
    /// A plain prompt on the terminal instead of the TUI.
    #[arg(long)]
    plain: bool,
    /// Rows in the standing list while asking; 0 hides it. Default: --show,
    /// else --top, else 5.
    #[arg(long)]
    preview: Option<usize>,
}

#[derive(Args)]
struct Input {
    /// Read items from a file instead of stdin.
    #[arg(short = 'f', long = "file")]
    file: Option<PathBuf>,
}

#[derive(Args)]
#[group(required = true, multiple = false)]
struct VerdictArgs {
    /// The id that should come first.
    #[arg(long)]
    winner: Option<String>,
    /// No preference: coin flip, remembered.
    #[arg(long)]
    either: bool,
    /// This id beats everything left in the current pass.
    #[arg(long)]
    tops: Option<String>,
    /// This id loses to everything left in the current pass.
    #[arg(long)]
    bottoms: Option<String>,
}

fn positive(s: &str) -> Result<usize, String> {
    match s.parse::<usize>() {
        Ok(n) if n > 0 => Ok(n),
        _ => Err("needs a positive count".into()),
    }
}

/// The exit status of a run the person stopped, as the bash version had it.
const QUIT: u8 = 130;

fn main() -> ExitCode {
    let cli = Cli::parse();
    match dispatch(cli) {
        Ok(code) => code,
        Err(e) => {
            eprintln!("vs: {e:#}");
            ExitCode::FAILURE
        }
    }
}

struct Env {
    profile: Profile,
    presenter: Box<dyn Presenter>,
    store: Box<dyn Store>,
    /// `None` for an in-memory store: nothing to resume from either.
    store_path: Option<PathBuf>,
    session_path: Option<PathBuf>,
}

fn setup(cli: &Cli) -> Result<Env> {
    let mut profile = match &cli.profile {
        Some(name) => Profile::load(name)?,
        None => Profile::default(),
    };
    if let Some(p) = &cli.presenter {
        profile.presenter = if p == "image" { PresenterKind::Image } else { PresenterKind::Json };
    }
    let presenter = present::build(&profile)?;
    let store_path = match &cli.store_file {
        Some(p) if p.as_os_str() == "none" => None,
        Some(p) => Some(p.clone()),
        None => Some(JsonStore::named(&profile.store).path),
    };
    let store: Box<dyn Store> = match &store_path {
        None => Box::new(MemStore::default()),
        Some(p) => Box::new(JsonStore { path: p.clone() }),
    };
    let session_path = store_path.as_ref().map(|p| p.with_extension("session.json"));
    Ok(Env { profile, presenter, store, store_path, session_path })
}

fn dispatch(cli: Cli) -> Result<ExitCode> {
    let mut env = setup(&cli)?;
    match cli.cmd {
        Cmd::Full { top, show, out, ask, input } => rank(&mut env, Mode::Full { top }, show, out, ask, input),
        Cmd::Place { top, out, ask, input } => rank(&mut env, Mode::Place { top }, None, out, ask, input),
        Cmd::Report { top, json, input } => report_cmd(&mut env, top, json, input),
        Cmd::Prune { apply, finished, input } => prune(&mut env, apply, finished, input),
        Cmd::Compare { a, b, verdict } => compare(&mut env, a, b, verdict),
    }
}


fn stdin_is_data() -> bool {
    use std::os::unix::fs::FileTypeExt;
    std::fs::metadata("/dev/stdin").map(|m| m.file_type().is_fifo() || m.file_type().is_file()).unwrap_or(false)
}

fn read_items(env: &mut Env, input: &Input) -> Result<Vec<Item>> {
    let nouns = env.profile.nouns(2);
    let source = match &input.file {
        Some(f) => Source {
            text: std::fs::read_to_string(f).with_context(|| format!("cannot read {}", f.display()))?,
            base_dir: f.parent().map(Path::to_path_buf).unwrap_or_default(),
        },
        None => {
            if std::io::stdin().is_terminal() {
                bail!("no {nouns} on stdin (it is a terminal, not a pipe)\n  vs <command> -f items.json");
            }
            let mut text = String::new();
            std::io::stdin().read_to_string(&mut text)?;
            Source { text, base_dir: std::env::current_dir()? }
        }
    };
    if source.text.trim().is_empty() {
        bail!("no {nouns} on input");
    }
    let items = env.presenter.load(&source)?;
    if items.is_empty() {
        bail!("no {nouns} on input");
    }
    Ok(items)
}

fn by_id(items: &[Item]) -> HashMap<ItemId, Item> {
    items.iter().map(|i| (i.id.clone(), i.clone())).collect()
}

fn ids(items: &[Item]) -> Vec<ItemId> {
    items.iter().map(|i| i.id.clone()).collect()
}

fn knowledge(env: &Env, ids: &[ItemId]) -> Result<Knowledge> {
    let k = Knowledge::build(ids, &env.store.answers()?);
    let s = k.stats();
    if s.dropped > 0 {
        eprintln!(
            "{} answers stored, {} implied, {} stale dropped as contradicted",
            s.stored, s.implied, s.dropped
        );
    }
    Ok(k)
}


fn seed() -> u64 {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    t.as_nanos() as u64 ^ u64::from(std::process::id()).rotate_left(32)
}

/// Resumes the saved session when it is the same kind of run, adapting it to
/// a changed item list; otherwise starts fresh.
fn session_for(env: &Env, mode: &Mode, ids: Vec<ItemId>, k: &Knowledge, quiet: bool) -> Result<Session> {
    let saved = match &env.session_path {
        Some(p) => Session::load(p)?,
        None => None,
    };
    match saved {
        Some(s) if s.mode == *mode => {
            if !quiet {
                eprintln!("resuming the unfinished run ({} answered so far)", s.tally().asked);
            }
            if s.covers(&ids) { Ok(s) } else { s.rebase(ids, k) }
        }
        _ => Session::start(mode.clone(), ids, k, seed()),
    }
}

fn rank(env: &mut Env, mode: Mode, show: Option<usize>, out: Output, ask: Asking, input: Input) -> Result<ExitCode> {
    let items = read_items(env, &input)?;
    let ids = ids(&items);
    let n = ids.len();
    let mut k = knowledge(env, &ids)?;
    let session = session_for(env, &mode, ids.clone(), &k, out.next)?;

    if out.next {
        return step(env, session, &mut k, &items, out.json);
    }

    let top = match mode {
        Mode::Full { top } => top.filter(|&t| t < n),
        Mode::Place { top } => Some(top),
    };
    let window = top.unwrap_or(n);
    let profile = &env.profile;
    match mode {
        Mode::Full { .. } => {
            let (est, placed, new) = estimate(&ids, &k, top);
            let known = match (placed >= 2, new) {
                (true, 0) => " - all already placed".to_string(),
                (true, new) => format!(" - {placed} already placed, {new} new"),
                _ => String::new(),
            };
            match top {
                Some(t) => eprintln!("{n} {}, top {t} only{known} - ~{est} questions.", profile.nouns(n)),
                None => eprintln!("{n} {}{known}, ~{est} questions.", profile.nouns(n)),
            }
        }
        Mode::Place { .. } if session.newcomers() == 0 => {
            eprintln!("nothing new to place - all {n} {} are already compared.", profile.nouns(n));
        }
        Mode::Place { top } => {
            let head = n - session.newcomers();
            eprintln!("{head} already compared, {} new - cut at {}.", session.newcomers(), top.min(head));
        }
    }

    let items_by_id = by_id(&items);
    let preview = ask.preview.unwrap_or(show.or(top).unwrap_or(5)).min(n);
    let run = Run { session, k, store: env.store.as_mut(), session_path: env.session_path.clone(), preview };
    let color = std::io::stderr().is_terminal();
    let lines = match (&ask.answers, ask.plain) {
        (Some(path), _) => Some(std::fs::File::open(path).with_context(|| format!("cannot read answers from {}", path.display()))?),
        (None, true) => Some(std::fs::File::open("/dev/tty").context("--plain needs a terminal")?),
        (None, false) => None,
    };
    let ended = if let Some(file) = lines {
        let input = Box::new(std::io::BufReader::new(file));
        let mut a = LineAsker { input, presenter: env.presenter.as_ref(), profile, items: &items_by_id, color };
        run.drive(&items_by_id, &mut a)?
    } else {
        let mut tui = Tui::new(env.presenter.as_ref(), profile, &items_by_id)?;
        let ended = run.drive(&items_by_id, &mut tui as &mut dyn Asker);
        drop(tui);
        ended?
    };

    let (ranked, tally) = match ended {
        Ended::Quit(t) => {
            eprintln!("vs: aborted after {} questions", t.asked);
            return Ok(ExitCode::from(QUIT));
        }
        Ended::Done(r, t) => (r, t),
    };
    eprintln!("\n{}\n", done_line(&tally, matches!(mode, Mode::Full { .. })));
    let shown = show.unwrap_or(0).max(window).min(ranked.len());
    print_ranking(&ranked[..shown], &items_by_id, env.presenter.as_ref(), out.json);
    if shown > window {
        let settled = ranked[window..shown].iter().filter(|r| r.rank.is_some()).count();
        let mut note = format!("{window} ranked as asked");
        if settled > 0 {
            note += &format!(", {settled} more position{} settled along the way", plural(settled));
        }
        eprintln!("\n{note}, {} shown but not ranked.", shown - window - settled);
    }
    Ok(ExitCode::SUCCESS)
}

fn plural(n: usize) -> &'static str {
    if n == 1 { "" } else { "s" }
}

fn done_line(t: &Tally, full: bool) -> String {
    let mut s = format!("Done - {} question{}", t.asked, plural(t.asked));
    if full && t.reused() > 0 {
        s += &format!(", {} answer{} reused", t.reused(), plural(t.reused()));
    }
    if t.flips > 0 {
        s += &format!(", {} coin flip{}", t.flips, plural(t.flips));
    }
    if t.by_standing > 0 {
        s += &format!(", {} settled by t/b", t.by_standing);
    }
    s + "."
}

/// A ballpark for the opening line. Items the store already orders against
/// each other form a chain that newcomers binary-insert into; with no chain
/// it is n log n, or n + k log k for --top.
fn estimate(ids: &[ItemId], k: &Knowledge, top: Option<usize>) -> (usize, usize, usize) {
    let mut by_known: Vec<(usize, &ItemId)> =
        ids.iter().map(|a| (ids.iter().filter(|b| a != *b && k.order(a, b).is_some()).count(), a)).collect();
    by_known.sort_by_key(|(n, _)| std::cmp::Reverse(*n));
    let mut chain: Vec<&ItemId> = vec![];
    for (_, cand) in by_known {
        if chain.iter().all(|m| k.order(cand, m).is_some()) {
            chain.push(cand);
        }
    }
    let (placed, new) = (chain.len(), ids.len() - chain.len());
    let lg = |x: usize| (x as f64).log2();
    let n = ids.len();
    let est = if placed >= 2 && new == 0 {
        0.0
    } else if placed >= 2 {
        new as f64 * lg(placed + 1) + if new > 1 { new as f64 * lg(new) } else { 0.0 }
    } else if let Some(t) = top {
        n as f64 + if t > 1 { t as f64 * lg(t) } else { 0.0 }
    } else if n > 1 {
        n as f64 * lg(n)
    } else {
        0.0
    };
    (est as usize, placed, new)
}


fn step(env: &mut Env, mut session: Session, k: &mut Knowledge, items: &[Item], json: bool) -> Result<ExitCode> {
    let (step, out) = session.next(k, &run::now());
    env.store.record(&out.record)?;
    let items = by_id(items);
    let p = env.presenter.as_ref();
    match step {
        Step::Done(ranked) => {
            if let Some(path) = &env.session_path {
                let _ = std::fs::remove_file(path);
            }
            if json {
                println!("{}", json!({"done": true, "ranked": ranking_json(&ranked, &items)}));
            } else {
                print_ranking(&ranked, &items, p, false);
            }
        }
        Step::Ask { pair, progress } => {
            if let Some(path) = &env.session_path {
                session.save(path)?;
            }
            let (l, r) = (&items[&pair.left], &items[&pair.right]);
            if json {
                let v = json!({
                    "pair": {"left": p.summary(l), "right": p.summary(r)},
                    "progress": progress,
                    "question": env.profile.question,
                    "hint": env.profile.hint,
                    "answer": format!("vs compare {} {} --winner <id> | --either | --tops <id> | --bottoms <id>", pair.left.0, pair.right.0),
                });
                println!("{v}");
            } else {
                let color = std::io::stdout().is_terminal();
                print!("{}\n{}", ansi(&p.lines(l), color), ansi(&p.lines(r), color));
                println!("\n{}", env.profile.question);
                println!("  vs compare {} {} --winner {}", pair.left.0, pair.right.0, pair.left.0);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn compare(env: &mut Env, a: String, b: String, v: VerdictArgs) -> Result<ExitCode> {
    let path = env.session_path.clone().context("no session with an in-memory store")?;
    let mut session = Session::load(&path)?.context("no run in progress; start one with `vs full --next` or `vs place --next`")?;
    let (a, b) = (ItemId(a), ItemId(b));
    let pair = Pair { left: a.clone(), right: b.clone() };
    let swapped = Pair { left: b.clone(), right: a.clone() };
    let mut k = knowledge(env, &session.items)?;
    // The pending pair, oriented the way it was asked.
    let (pair, flip) = match session.next(&mut k, &run::now()) {
        (Step::Ask { pair: p, .. }, out) if p == pair || p == swapped => {
            env.store.record(&out.record)?;
            (p.clone(), p != pair)
        }
        (Step::Ask { pair: p, .. }, _) => bail!("{} vs {} is not the pending pair; that is {} vs {}", a.0, b.0, p.left.0, p.right.0),
        (Step::Done(_), _) => bail!("the run is finished; nothing is pending"),
    };
    let side_of = |id: &str| -> Result<Side> {
        let s = if id == a.0 { Side::Left } else if id == b.0 { Side::Right } else { bail!("{id} is neither {} nor {}", a.0, b.0) };
        Ok(if flip { if s == Side::Left { Side::Right } else { Side::Left } } else { s })
    };
    let verdict = match (v.winner, v.either, v.tops, v.bottoms) {
        (Some(w), ..) => Verdict::Prefer(side_of(&w)?),
        (_, true, ..) => Verdict::Either,
        (_, _, Some(t), _) => Verdict::Tops(side_of(&t)?),
        (_, _, _, Some(b)) => Verdict::Bottoms(side_of(&b)?),
        _ => unreachable!("clap requires one"),
    };
    let out = session.answer(&pair, verdict, &mut k, &run::now())?;
    env.store.record(&out.record)?;
    session.save(&path)?;
    if let Some(s) = out.flip {
        let won = if s == Side::Left { &pair.left } else { &pair.right };
        eprintln!("coin flip -> {}", won.0);
    }
    Ok(ExitCode::SUCCESS)
}


fn report_cmd(env: &mut Env, top: Option<usize>, json: bool, input: Input) -> Result<ExitCode> {
    let piped = input.file.is_some() || stdin_is_data();
    let items = if piped {
        read_items(env, &input)?
    } else {
        let Some(path) = &env.store_path else {
            bail!("no answer store to report on (it is in memory only)");
        };
        if !path.exists() {
            bail!("no comparisons yet at {}\n  rank some first:  vs full -f items.json", path.display());
        }
        let mut ids: Vec<String> =
            env.store.answers()?.into_iter().flat_map(|a| [a.winner.0, a.loser.0]).collect();
        ids.sort();
        ids.dedup();
        if ids.is_empty() {
            bail!("no comparisons in {}", path.display());
        }
        ids.into_iter().map(|id| Item { data: json!({"id": id}), id: ItemId(id) }).collect()
    };
    let ids = ids(&items);
    let k = knowledge(env, &ids)?;
    let ranked = report::from_knowledge(&ids, &k, top);
    // Items made up from store ids have no title to show.
    let shown = if piped { by_id(&items) } else { HashMap::new() };
    print_ranking(&ranked, &shown, env.presenter.as_ref(), json);
    eprintln!("\nfrom stored comparisons only - no questions asked.");
    Ok(ExitCode::SUCCESS)
}

fn prune(env: &mut Env, apply: bool, finished: Option<String>, input: Input) -> Result<ExitCode> {
    if let Some(list) = finished {
        let field = env.profile.items.finished.as_ref().map_or("status".to_string(), |f| f.field.clone());
        env.profile.items.finished = Some(Finished { field, values: list.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect() });
        env.presenter = present::build(&env.profile)?;
    }
    let items = read_items(env, &input)?;
    let Some(field) = env.profile.items.finished.as_ref().map(|f| f.field.clone()) else {
        bail!("the profile says nothing about what finished means (items.finished)");
    };
    let done: Vec<&Item> = items.iter().filter(|i| env.presenter.finished(i)).collect();
    let nouns = |n| env.profile.nouns(n);
    if done.is_empty() {
        eprintln!("nothing to prune - no finished {} in the input.", nouns(2));
        return Ok(ExitCode::SUCCESS);
    }
    let gone: Vec<ItemId> = done.iter().map(|i| i.id.clone()).collect();
    let dropping = store::mentioning(&env.store.answers()?, &gone);
    if dropping == 0 {
        eprintln!("nothing to prune - no stored comparisons mention those {}.", nouns(2));
        return Ok(ExitCode::SUCCESS);
    }
    eprintln!("\nwould drop {dropping} comparison{} for {} finished {}:", plural(dropping), done.len(), nouns(done.len()));
    for i in &done {
        eprintln!("  {:<14} {}", i.id.0, vs::profile::text(i.data.get(&field)));
    }
    if !apply {
        eprintln!("\n(dry run - add --apply to write)");
        return Ok(ExitCode::SUCCESS);
    }
    let dropped = env.store.forget(&gone)?;
    eprintln!("\ndropped {dropped}, {} remain", env.store.answers()?.len());
    Ok(ExitCode::SUCCESS)
}


fn ranking_json(rows: &[Ranked], items: &HashMap<ItemId, Item>) -> Vec<Value> {
    rows.iter()
        .map(|r| {
            let mut v = items.get(&r.id).map(|i| i.data.clone()).unwrap_or_else(|| json!({"id": r.id.0}));
            if let Value::Object(o) = &mut v {
                o.insert("rank".into(), json!(r.rank));
                o.insert("beats".into(), json!(r.beats));
            }
            v
        })
        .collect()
}

/// A row is numbered with its position only when the answers establish it;
/// otherwise it gets a dot, so a gap in the numbers is a real unknown.
fn print_ranking(rows: &[Ranked], items: &HashMap<ItemId, Item>, p: &dyn Presenter, json: bool) {
    if json {
        println!("{}", serde_json::to_string_pretty(&ranking_json(rows, items)).expect("values serialize"));
        return;
    }
    let dim = std::io::stdout().is_terminal();
    for r in rows {
        let title = items.get(&r.id).map(|i| p.title(i)).unwrap_or_default();
        match r.rank {
            Some(n) => println!("{n:2}. {:<10} {title}", r.id.0),
            None if dim => println!("\x1b[2m  ·  {:<10} {title}\x1b[0m", r.id.0),
            None => println!("  ·  {:<10} {title}", r.id.0),
        }
    }
}
