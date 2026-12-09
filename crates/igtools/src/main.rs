//! ig-tools: Rust port of the Python tools from instagram-agent-skill
//! (MIT, Jake Schincariol; fork by Maverick Maltin). One binary, six
//! subcommands, same flags, output and exit codes as the original scripts.
//! The hook formulas and slop lexicon are built in; --hooks / --lexicon
//! override them with your own edited copies.

use igtools::beats;
use igtools::caption;
use igtools::detect;
use igtools::hookscore;
use igtools::humanize;
use igtools::swipe;


use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "ig-tools", version, about = "Instagram Reel and caption tools (Rust port of instagram-agent-skill)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Score a Reel hook on five properties (was hookscore.py)
    Hookscore {
        /// file with one hook per line, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// score a single hook given on the command line
        #[arg(long)]
        hook: Option<String>,
        #[arg(long)]
        json: bool,
    },
    /// Time a Reel script into a beat sheet (was beats.py)
    Beats {
        /// script file, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// speaking rate (default 165)
        #[arg(long)]
        wpm: Option<f64>,
        /// target length in seconds
        #[arg(long)]
        target: Option<f64>,
        #[arg(long)]
        json: bool,
    },
    /// Strip the machine fingerprint out of a draft (was humanize.py)
    Humanize {
        /// file, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// write cleaned text here instead of stdout
        #[arg(short, long)]
        out: Option<String>,
        /// print what changed, to stderr
        #[arg(long)]
        report: bool,
        /// emit {text, report} as JSON
        #[arg(long)]
        json: bool,
        /// path to slop.json (default: built in)
        #[arg(long)]
        lexicon: Option<String>,
    },
    /// Score how machine-written a draft looks (was detect.py)
    Detect {
        /// file, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// second file, to show before/after
        compare: Option<String>,
        #[arg(long)]
        json: bool,
        /// path to slop.json (default: built in)
        #[arg(long)]
        lexicon: Option<String>,
    },
    /// Lint an Instagram caption (was caption.py)
    Caption {
        /// caption file, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// characters shown before '... more'
        #[arg(long, default_value_t = caption::TRUNCATE)]
        truncate: usize,
        /// comma-separated terms you want to be found for
        #[arg(long, default_value = "")]
        keywords: String,
        #[arg(long)]
        json: bool,
    },
    /// Rank collected reels by outlier multiple (was swipe.py)
    Swipe {
        /// TSV file, or - for stdin
        #[arg(default_value = "-")]
        input: String,
        /// path to hooks.json (default: built in)
        #[arg(long)]
        hooks: Option<String>,
        /// also write the swipe file as markdown here
        #[arg(long)]
        out: Option<String>,
        #[arg(long)]
        json: bool,
    },
}

fn main() {
    let code = match Cli::parse().cmd {
        Cmd::Hookscore { input, hook, json } => hookscore::main(&input, hook, json),
        Cmd::Beats { input, wpm, target, json } => beats::main(&input, wpm, target, json),
        Cmd::Humanize { input, out, report, json, lexicon } => humanize::main(&input, out, report, json, lexicon),
        Cmd::Detect { input, compare, json, lexicon } => detect::main(&input, compare, json, lexicon),
        Cmd::Caption { input, truncate, keywords, json } => caption::main(&input, truncate, &keywords, json),
        Cmd::Swipe { input, hooks, out, json } => swipe::main(&input, hooks, out, json),
    };
    std::process::exit(code);
}
