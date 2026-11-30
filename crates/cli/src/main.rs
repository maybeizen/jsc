//! Command-line driver for NativeJS (`njc`), the Native JavaScript Compiler.
//!
//! Only `--version` and `--help` exist today. Subcommands (`build`, `run`,
//! `check`) are added with their milestones (GOAL.md §10).

use clap::Parser;

/// NativeJS (`njc`) — Native JavaScript Compiler.
#[derive(Debug, Parser)]
#[command(name = "njc", version, about)]
struct Cli {}

fn main() {
    let _cli = Cli::parse();
}
