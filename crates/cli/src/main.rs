//! Command-line driver for the experimental native JavaScript compiler.
//!
//! Only `--version` and `--help` exist today. Subcommands (`build`, `run`,
//! `check`) are added with their milestones (GOAL.md §10).

use clap::Parser;

/// Experimental ahead-of-time compiler from JavaScript to native executables.
#[derive(Debug, Parser)]
#[command(name = "jsc", version, about)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
}
