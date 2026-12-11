// Draft: the interfaces are real, the bodies are todo!().
#![allow(unused)]

use std::path::PathBuf;

use clap::{Args, Parser, Subcommand};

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

    /// Use this answer store file instead of the profile's.
    #[arg(long, global = true, env = "VS_STORE_FILE")]
    store_file: Option<PathBuf>,

    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Rank a list from scratch.
    Full {
        #[arg(long)]
        top: Option<usize>,
        /// Print this many rows even though only --top are ranked.
        #[arg(long)]
        show: Option<usize>,
        #[command(flatten)]
        out: Output,
        #[command(flatten)]
        input: Input,
    },
    /// Work new items into a ranking you already trust.
    Place {
        #[arg(long, default_value_t = 10)]
        top: usize,
        #[command(flatten)]
        out: Output,
        #[command(flatten)]
        input: Input,
    },
    /// The current ranking from stored answers. Asks nothing.
    Report {
        #[arg(long)]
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
    /// Don't open the TUI: print the next pair (or the finished ranking) and
    /// exit. Starts the session if there is none, resumes it otherwise.
    #[arg(long)]
    next: bool,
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

fn main() -> anyhow::Result<()> {
    let cli = Cli::parse();
    todo!("dispatch")
}
