//! `cargo html-snap`: check pages against text snapshots (with screenshots to
//! see what changed), and review pending snapshots.

use std::collections::HashMap;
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
use html_snap::PageCheck;
use html_snap::Screenshot;
use html_snap::UpdateMode;
use html_snap::UrlChecker;
use html_snap::check_page;
use html_snap::review::Pending;
use html_snap::review::find_pending;
use html_snap::url_snapshot_dir;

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
	/// what changed. They never fail the check. They need a Chromium-based
	/// browser; without one, only the text snapshots are checked.
	Test {
		/// HTML files or folders to check (folders are searched for `.html`
		/// files). Default: every `.html` file under the root.
		paths: Vec<PathBuf>,
		/// Page served at a URL to check instead of files, as rendered by the
		/// browser (required). Repeat it for more pages.
		#[arg(long, value_name = "URL", conflicts_with = "paths")]
		url: Vec<String>,
		/// CSS selector of elements to leave out of the snapshots of `--url`
		/// pages, such as dates. Repeat it for more.
		#[arg(long, value_name = "SELECTOR", requires = "url")]
		ignore: Vec<String>,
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
	/// Show each pending snapshot and accept, reject or skip it.
	Review,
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
			url,
			ignore,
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

			let devices = devices(device);
			let ok = if url.is_empty() {
				test(&cli.root, paths, snapshots, &devices, mode)?
			} else {
				test_urls(&cli.root.join(snapshots), url, ignore, &devices, mode)?
			};

			if *review && !ok {
				let pending = find_pending(&cli.root)?;

				if !pending.is_empty() {
					self::review(&pending)?;
				}
			}

			ok
		}
		Command::Review => {
			let pending = find_pending(&cli.root)?;

			if pending.is_empty() {
				println!("No pending snapshots.");
			} else {
				review(&pending)?;
			}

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
	// Emptied when the browser cannot be started (none was found): the check
	// goes on with the text snapshots.
	let mut devices = devices;

	for page in &pages {
		let check = check_page(root, page, &snapshots, devices, mode);

		if check.browser_error.is_some() {
			devices = &[];
		}

		if report(&page.display().to_string(), &check) {
			passed += 1;
		} else {
			failed += 1;
		}
	}

	println!("\n{passed} passed, {failed} failed");

	Ok(failed == 0)
}

/// Checks the pages served at `urls`; returns whether all of them matched.
fn test_urls(
	snapshots: &Path,
	urls: &[String],
	ignore: &[String],
	devices: &[Device],
	mode: UpdateMode,
) -> Result<bool> {
	// Two pages saving to the same folder would overwrite each other. Lowercase:
	// on macOS and Windows `/A` and `/a` are the same folder.
	let mut dirs = HashMap::new();
	let mut pages = Vec::new();

	for url in urls {
		let dir = url_snapshot_dir(url, snapshots).map_err(anyhow::Error::msg)?;
		let key = dir.to_string_lossy().to_lowercase();

		match dirs.insert(key, url) {
			None => pages.push(url),
			Some(other) if other == url => {}
			Some(other) => anyhow::bail!(
				"{other} and {url} have the same snapshot, {}: check them apart, with a different --snapshots",
				dir.display()
			),
		}
	}

	let checker = UrlChecker::new(ignore).map_err(anyhow::Error::msg)?;
	let mut failed = 0;

	for url in &pages {
		if !report(url, &checker.check(url, snapshots, devices, mode)) {
			failed += 1;
		}
	}

	println!("\n{} passed, {failed} failed", pages.len() - failed);

	Ok(failed == 0)
}

/// Prints what was found for a page; returns whether it passed.
fn report(page: &str, check: &PageCheck) -> bool {
	match &check.text {
		Ok(()) => println!("ok    {page}"),
		Err(msg) => println!("FAIL  {page}\n{msg}\n"),
	}

	if let Some(e) = &check.browser_error {
		eprintln!("warning: screenshots skipped: {e}\n");
	}

	for (device, screenshot) in &check.screenshots {
		match screenshot {
			Screenshot::Matched => {}
			Screenshot::Changed(msg) => println!("{msg}\n"),
			Screenshot::Failed(msg) => {
				println!("FAIL  {page} ({})\n{msg}\n", device.name())
			}
			Screenshot::NotTaken(e) => {
				eprintln!("warning: no {} screenshot of {page}: {e}\n", device.name())
			}
		}
	}

	check.passed()
}

/// The chosen devices, or desktop and mobile if none was.
fn devices(devices: &[DeviceArg]) -> Vec<Device> {
	if devices.is_empty() {
		vec![Device::Desktop, Device::Mobile]
	} else {
		devices.iter().map(|&d| d.into()).collect()
	}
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
