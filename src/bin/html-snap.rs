//! The `html-snap` command, for those who install it without cargo.

#[path = "../cli/mod.rs"]
mod cli;

fn main() -> anyhow::Result<std::process::ExitCode> {
	cli::run("html-snap", std::env::args().collect())
}
