//! `cargo html-snap`: check pages against text snapshots (with screenshots to
//! see what changed), export screenshots, and review pending snapshots.

use std::io::BufRead;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Result;
use clap::Parser;
use clap::Subcommand;
use clap::ValueEnum;
use html_snap::Device;
use html_snap::SNAP_FILE;
use html_snap::UpdateMode;
use html_snap::check_html_snapshot;
use html_snap::check_page_screenshot;
use html_snap::review::Pending;
use html_snap::review::find_pending;
use html_snap::screenshot;
use html_snap::snapshot_dir;

#[derive(Parser)]
#[command(
	name = "cargo-html-snap",
	version,
	about = "Visual snapshots of HTML pages"
)]
struct Cli {
	/// Project root: HTML paths and snapshots are relative to it.
	#[arg(long, global = true, default_value = ".")]
	root: PathBuf,

	#[command(subcommand)]
	command: Command,
}

#[derive(Subcommand)]
enum Command {
	/// Check HTML pages against their text snapshots (`page.snap`), no test
	/// code needed. Fails if any page is new or changed.
	///
	/// When a page is new or changed, its screenshots (`desktop.png`,
	/// `mobile.png`) are taken too, and a changed one gets a `.diff.png`, to see
	/// what changed. They never fail the check. They need Chrome or Chromium;
	/// without it, only the text snapshots are checked.
	Test {
		/// HTML files or folders to check (folders are searched for `.html`
		/// files). Default: every `.html` file under the root.
		paths: Vec<PathBuf>,
		/// Where snapshots are stored, relative to the root.
		#[arg(long, default_value = "tests/snapshots")]
		snapshots: PathBuf,
		/// Save new and changed snapshots, and pass.
		#[arg(long, conflicts_with = "review")]
		accept: bool,
		/// Review the new and changed snapshots afterwards.
		#[arg(long)]
		review: bool,
		/// Devices to take screenshots on. Default: desktop and mobile.
		#[arg(long, short, value_enum)]
		device: Vec<DeviceArg>,
	},
	/// Save a full-page screenshot of HTML pages, to put in a README or send to
	/// someone. Nothing is compared. Needs Chrome or Chromium.
	Png {
		/// HTML files to screenshot.
		#[arg(required = true)]
		paths: Vec<PathBuf>,
		/// Devices to render on. Default: desktop and mobile.
		#[arg(long, short, value_enum)]
		device: Vec<DeviceArg>,
		/// Folder to save the screenshots in, as `<page>-<device>.png`.
		#[arg(long, short, default_value = ".")]
		out: PathBuf,
	},
	/// List pending snapshots.
	Pending,
	/// Show each pending snapshot and accept, reject or skip it.
	Review,
	/// Accept all pending snapshots.
	Accept,
	/// Reject all pending snapshots.
	Reject,
}

#[derive(Clone, Copy, ValueEnum)]
enum DeviceArg {
	Desktop,
	Mobile,
}

impl From<DeviceArg> for Device {
	fn from(d: DeviceArg) -> Self {
		match d {
			DeviceArg::Desktop => Device::Desktop,
			DeviceArg::Mobile => Device::Mobile,
		}
	}
}

const SKIP_DIRS: &[&str] = &["target", ".git", "node_modules"];

fn main() -> Result<ExitCode> {
	// When run as `cargo html-snap`, cargo passes "html-snap" as the first argument.
	let args = std::env::args()
		.enumerate()
		.filter_map(|(i, a)| (i != 1 || a != "html-snap").then_some(a));
	let cli = Cli::parse_from(args);

	let ok = match &cli.command {
		Command::Test {
			paths,
			snapshots,
			accept,
			review,
			device,
		} => {
			let mode = if *accept {
				UpdateMode::Always
			} else {
				UpdateMode::from_env()
			};

			let ok = test(&cli.root, paths, snapshots, &devices(device), mode)?;

			if *review && !ok {
				let pending = find_pending(&cli.root)?;

				if !pending.is_empty() {
					self::review(&pending)?;
				}
			}

			ok
		}
		Command::Png { paths, device, out } => {
			png(&cli.root, paths, device, out)?;

			true
		}
		command => {
			manage_pending(&cli.root, command)?;

			true
		}
	};
	Ok(if ok {
		ExitCode::SUCCESS
	} else {
		ExitCode::FAILURE
	})
}

/// Checks every page against its text snapshot; returns whether all of them
/// matched. Only `page.snap` decides: the screenshots are there to see what
/// changed, since they depend on the system and its fonts. They are taken when
/// the text snapshot is new or changed, or with `--accept`, so a page that did
/// not change never opens the browser.
fn test(
	root: &Path,
	paths: &[PathBuf],
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
) -> Result<bool> {
	let snapshots = root.join(snapshots);
	let pages = find_pages(root, paths, &snapshots)?;

	if pages.is_empty() {
		anyhow::bail!("no .html files found");
	}

	let (mut passed, mut failed) = (0, 0);
	// Whether Chrome works: unknown until the first screenshot. If that one
	// cannot be taken, Chrome is taken as not found and the check goes on with
	// the text snapshots.
	let mut browser = None;

	for page in &pages {
		let dir = snapshot_dir(root, page, &snapshots);
		// A pending text snapshot is removed when the page matches again: then
		// the screenshots taken with it are stale too.
		let text_was_pending = dir.join(format!("{SNAP_FILE}.new")).exists();
		let text = check_html_snapshot(root, page, &snapshots, mode);

		match &text {
			Ok(()) => println!("ok    {}", page.display()),
			Err(msg) => println!("FAIL  {}\n{msg}\n", page.display()),
		}

		let mut page_ok = text.is_ok();

		if page_ok && mode != UpdateMode::Always {
			// The change that took these screenshots was reverted: remove them,
			// so a stale one is not accepted. Others pending (skipped in a
			// review, or from `assert_page_snapshot`) are kept.
			if text_was_pending {
				remove_pending_screenshots(&dir);
			} else {
				remove_orphan_diffs(&dir);
			}

			passed += 1;

			continue;
		}

		for &device in devices {
			if browser == Some(false) {
				break;
			}

			let png = match screenshot(root.join(page), device) {
				Ok(png) => png,
				Err(e) if browser.is_none() => {
					eprintln!("warning: screenshots skipped: {}\n", chrome_hint(e));
					browser = Some(false);

					break;
				}
				Err(e) => {
					eprintln!(
						"warning: no {} screenshot of {}: {e}\n",
						device.name(),
						page.display()
					);

					continue;
				}
			};

			browser = Some(true);

			if let Err(msg) = check_page_screenshot(root, page, &snapshots, device, &png, mode) {
				// With `Always` a changed screenshot is saved, so an error is a
				// real one: the stored image could not be read or written.
				if mode == UpdateMode::Always {
					page_ok = false;
					println!("FAIL  {} ({})\n{msg}\n", page.display(), device.name());
				} else {
					println!("{msg}\n");
				}
			}
		}

		if page_ok {
			passed += 1;
		} else {
			failed += 1;
		}
	}

	println!("\n{passed} passed, {failed} failed");

	Ok(failed == 0)
}

/// Saves `<out>/<page>-<device>.png` for every page and device.
fn png(root: &Path, paths: &[PathBuf], devices: &[DeviceArg], out: &Path) -> Result<()> {
	let devices = self::devices(devices);

	std::fs::create_dir_all(out)?;

	for page in paths {
		let stem = page.file_stem().unwrap_or_default().to_string_lossy();

		for &device in &devices {
			let bytes = screenshot(root.join(page), device).map_err(chrome_hint)?;

			let file = out.join(format!("{stem}-{}.png", device.name()));
			std::fs::write(&file, bytes)?;
			println!("saved {}", file.display());
		}
	}

	Ok(())
}

/// Removes the screenshots pending in `dir`: `.png.new` and `.diff.png` files.
fn remove_pending_screenshots(dir: &Path) {
	for device in [Device::Desktop, Device::Mobile] {
		let name = device.name();
		let _ = std::fs::remove_file(dir.join(format!("{name}.png.new")));
		let _ = std::fs::remove_file(dir.join(format!("{name}.diff.png")));
	}
}

/// Removes `.diff.png` files with no `.png.new` next to them: those are
/// written with `CI` set, where no pending screenshot is, and are stale once
/// the page matches again.
fn remove_orphan_diffs(dir: &Path) {
	for device in [Device::Desktop, Device::Mobile] {
		let name = device.name();

		if !dir.join(format!("{name}.png.new")).exists() {
			let _ = std::fs::remove_file(dir.join(format!("{name}.diff.png")));
		}
	}
}

/// The chosen devices, or desktop and mobile if none was.
fn devices(devices: &[DeviceArg]) -> Vec<Device> {
	if devices.is_empty() {
		vec![Device::Desktop, Device::Mobile]
	} else {
		devices.iter().map(|&d| d.into()).collect()
	}
}

/// A screenshot error, with a hint for when Chrome is not found.
fn chrome_hint(e: html_snap::Error) -> anyhow::Error {
	anyhow::anyhow!(
		"{e}\nScreenshots need Chrome or Chromium; set CHROME to its binary if it is not found"
	)
}

/// HTML files to check, relative to `root`: the given files, the `.html`
/// files in the given folders, or every `.html` file under `root`.
fn find_pages(root: &Path, paths: &[PathBuf], snapshots: &Path) -> Result<Vec<PathBuf>> {
	let roots = if paths.is_empty() {
		vec![PathBuf::new()]
	} else {
		paths.to_vec()
	};

	let mut pages = Vec::new();

	for path in roots {
		let full = root.join(&path);

		if full.is_dir() {
			walk_html(root, &full, snapshots, &mut pages)?;
		} else if full.is_file() {
			pages.push(path);
		} else {
			anyhow::bail!("not found: {}", full.display());
		}
	}

	pages.sort();
	pages.dedup();

	Ok(pages)
}

fn walk_html(root: &Path, dir: &Path, snapshots: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
	for entry in std::fs::read_dir(dir)? {
		let path = entry?.path();
		let name = path.file_name().unwrap_or_default().to_string_lossy();

		if path.is_dir() {
			if !SKIP_DIRS.contains(&name.as_ref()) && !name.starts_with('.') && path != snapshots {
				walk_html(root, &path, snapshots, out)?;
			}
		} else if path.extension().is_some_and(|e| e == "html") {
			out.push(path.strip_prefix(root).unwrap_or(&path).to_path_buf());
		}
	}

	Ok(())
}

/// `pending`, `review`, `accept` and `reject`.
fn manage_pending(root: &Path, command: &Command) -> Result<()> {
	let pending = find_pending(root)?;

	if pending.is_empty() {
		println!("No pending snapshots.");

		return Ok(());
	}

	match command {
		Command::Test { .. } | Command::Png { .. } => {}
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
