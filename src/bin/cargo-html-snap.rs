//! The same command as `html-snap`, as a subcommand of cargo.

#[path = "../cli/mod.rs"]
mod cli;

fn main() -> anyhow::Result<std::process::ExitCode> {
	let mut args: Vec<_> = std::env::args().collect();

	// For `cargo html-snap test`, cargo passes "html-snap" as the first argument.
	if args.get(1).is_some_and(|arg| arg == "html-snap") {
		args.remove(1);
	}

	cli::run("cargo html-snap", args)
}
