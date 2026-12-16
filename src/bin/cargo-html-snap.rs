//! `cargo html-snap`: review pending snapshots.

use std::io::BufRead;
use std::io::Write;
use std::path::PathBuf;

use anyhow::Result;
use clap::Parser;
use clap::Subcommand;
use html_snap::review::Pending;
use html_snap::review::find_pending;

#[derive(Parser)]
#[command(
	name = "cargo-html-snap",
	version,
	about = "Review html-snap snapshots"
)]
struct Cli {
	/// Project root to search for pending snapshots.
	#[arg(long, global = true, default_value = ".")]
	root: PathBuf,

	#[command(subcommand)]
	command: Command,
}

#[derive(Subcommand)]
enum Command {
	/// List pending snapshots.
	Pending,
	/// Show each pending snapshot and accept, reject or skip it.
	Review,
	/// Accept all pending snapshots.
	Accept,
	/// Reject all pending snapshots.
	Reject,
}

fn main() -> Result<()> {
	// When run as `cargo html-snap`, cargo passes "html-snap" as the first argument.
	let args = std::env::args()
		.enumerate()
		.filter_map(|(i, a)| (i != 1 || a != "html-snap").then_some(a));
	let cli = Cli::parse_from(args);
	let pending = find_pending(&cli.root)?;

	if pending.is_empty() {
		println!("No pending snapshots.");
		return Ok(());
	}

	match cli.command {
		Command::Pending => {
			for p in &pending {
				println!("{}", p.pending.display());
			}
		}
		Command::Accept => {
			for p in &pending {
				p.accept()?;
				println!("accepted {}", p.snapshot.display());
			}
		}
		Command::Reject => {
			for p in &pending {
				p.reject()?;
				println!("rejected {}", p.pending.display());
			}
		}
		Command::Review => review(&pending)?,
	}
	Ok(())
}

fn review(pending: &[Pending]) -> Result<()> {
	let stdin = std::io::stdin();
	let (mut accepted, mut rejected, mut skipped) = (0, 0, 0);

	for (i, p) in pending.iter().enumerate() {
		println!("\n[{}/{}] {}", i + 1, pending.len(), p.snapshot.display());
		if !p.snapshot.exists() {
			println!("(new snapshot)");
		}
		print!("{}", p.describe());

		loop {
			print!("[a]ccept, [r]eject, [s]kip? ");
			std::io::stdout().flush()?;
			let mut line = String::new();
			if stdin.lock().read_line(&mut line)? == 0 {
				println!();
				return Ok(());
			}
			match line.trim() {
				"a" => {
					p.accept()?;
					accepted += 1;
				}
				"r" => {
					p.reject()?;
					rejected += 1;
				}
				"s" => skipped += 1,
				_ => continue,
			}
			break;
		}
	}
	println!("\n{accepted} accepted, {rejected} rejected, {skipped} skipped");
	Ok(())
}
