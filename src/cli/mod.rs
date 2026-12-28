//! `html-snap` and `cargo html-snap`: check pages against text snapshots (with screenshots to
//! see what changed), and review pending snapshots.

mod crawl;
mod report;

use std::io::BufRead;
use std::io::Write;
use std::path::Path;
use std::path::PathBuf;
use std::process::ExitCode;

use anyhow::Context;
use anyhow::Result;
use clap::CommandFactory;
use clap::FromArgMatches;
use clap::Parser;
use clap::Subcommand;
use clap::ValueEnum;
use html_snap::Device;
use html_snap::PageCheck;
use html_snap::Screenshot;
use html_snap::UpdateMode;
use html_snap::UrlChecker;
use html_snap::check_page_with_screenshots;
use html_snap::review::Pending;
use html_snap::review::find_pending;

use self::crawl::Crawl;
use self::crawl::Pages;
use self::report::Kind;
use self::report::Report;
use html_snap::project::Config;
use html_snap::project::ConfiguredScenario;
use html_snap::project::checker;
use html_snap::project::file_scenarios;
use html_snap::project::site_scenarios;

/// Most pages checked when following links, if not set.
const MAX_PAGES: usize = 100;

#[derive(Parser)]
#[command(name = "html-snap", version, about = "Visual snapshots of HTML pages")]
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
	/// what changed. Use --visual to check screenshots on every run and fail
	/// when they change. Screenshots need a Chromium-based browser.
	///
	/// With a `url` in `html-snap.toml`, at the root, the pages of that site are
	/// checked instead of files. Its scenarios are checked too.
	Test {
		/// HTML files or folders to check (folders are searched for `.html`
		/// files). Default: the site in `html-snap.toml`, or else every `.html`
		/// file under the root.
		paths: Vec<PathBuf>,
		/// Page served at a URL to check instead of files, as rendered by the
		/// browser (required). Repeat it for more pages.
		#[arg(long, value_name = "URL", conflicts_with = "paths")]
		url: Vec<String>,
		/// Check every page the links of `--url` lead to, on the same site.
		#[arg(long, conflicts_with = "paths")]
		crawl: bool,
		/// Most pages to check when following links. Default: 100.
		#[arg(long, value_name = "N", conflicts_with = "paths")]
		max_pages: Option<usize>,
		/// Check only this scenario of `html-snap.toml`. Repeat it for more.
		#[arg(long, value_name = "NAME", conflicts_with_all = ["paths", "crawl", "max_pages"])]
		scenario: Vec<String>,
		/// CSS selector of elements to leave out of the snapshots of `--url`
		/// pages and scenarios, such as dates. Repeat it for more.
		#[arg(long, value_name = "SELECTOR", conflicts_with = "paths")]
		ignore: Vec<String>,
		/// Where snapshots are stored, relative to the root.
		#[arg(long, default_value = "tests/snapshots")]
		snapshots: PathBuf,
		/// Save new and changed snapshots, and pass.
		#[arg(long, conflicts_with = "review")]
		accept: bool,
		/// Compare screenshots on every run and fail on pixel changes.
		/// Requires a Chromium-based browser.
		#[arg(long)]
		visual: bool,
		/// Review the new and changed snapshots afterwards.
		#[arg(long)]
		review: bool,
		/// Write an HTML report of the run to this file, relative to the root:
		/// one file, with every text diff and image of what is new or changed.
		#[arg(long, value_name = "FILE")]
		report: Option<PathBuf>,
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

/// Runs the command. `name` is how the user calls it, for the help.
pub(crate) fn run(name: &'static str, args: Vec<String>) -> Result<ExitCode> {
	let matches = Cli::command().bin_name(name).get_matches_from(args);
	let cli = Cli::from_arg_matches(&matches)?;

	let ok = match &cli.command {
		Command::Test {
			paths,
			url,
			crawl,
			max_pages,
			scenario,
			ignore,
			snapshots,
			accept,
			visual,
			review,
			report,
			device,
		} => {
			let mut tally = Tally {
				report: report
					.as_ref()
					.map(|path| Report::create(cli.root.join(path)))
					.transpose()?,
				..Tally::default()
			};

			let mode = if *accept {
				UpdateMode::Always
			} else {
				UpdateMode::from_env()
			};

			let devices = devices(device);
			let options = TestOptions {
				devices: &devices,
				mode,
				visual: *visual,
			};

			let config = if paths.is_empty() {
				Config::read(&cli.root)?
			} else {
				Config::default()
			};

			let ok = if url.is_empty() && config.url.is_none() {
				if *crawl || max_pages.is_some() {
					anyhow::bail!(
						"--crawl and --max-pages check a site, which needs the address: --url, or `url` in html-snap.toml"
					);
				}

				let scenarios = file_scenarios(&cli.root, scenario, &config)?;

				if !ignore.is_empty() && scenarios.is_empty() {
					anyhow::bail!("--ignore is for pages served at a URL and for scenarios");
				}

				if scenario.is_empty() {
					test(
						&cli.root,
						paths,
						snapshots,
						&options,
						scenarios.is_empty(),
						&mut tally,
					)?;
				}

				if scenarios.is_empty() {
					tally.finish(&[])?
				} else {
					test_site(
						checker(&cli.root, &config, ignore)?,
						&cli.root.join(snapshots),
						Pages::new(&[], None)?,
						&scenarios,
						&options,
						tally,
					)?
				}
			} else {
				let scenarios = site_scenarios(&cli.root, url, *crawl, scenario, &config)?;
				let checker = checker(&cli.root, &config, ignore)?;
				let pages = if scenario.is_empty() {
					site_pages(url, *crawl, *max_pages, config)?
				} else {
					Pages::new(&[], None)?
				};

				test_site(
					checker,
					&cli.root.join(snapshots),
					pages,
					&scenarios,
					&options,
					tally,
				)?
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

/// How many pages passed and failed.
#[derive(Default)]
struct Tally {
	passed: usize,
	failed: usize,
	report: Option<Report>,
}

impl Tally {
	/// Prints what was found for a page or a scenario, and counts it.
	fn add(&mut self, kind: Kind, name: &str, check: &PageCheck, visual: bool) {
		let label = match kind {
			Kind::Page => name.to_string(),
			Kind::Scenario => format!("scenario {name}"),
		};

		let passed = print_check(&label, check, visual);

		if let Some(report) = &mut self.report {
			report.add(kind, name, check, passed);
		}

		if passed {
			self.passed += 1;
		} else {
			self.failed += 1;
		}
	}

	/// Prints the total and `notes`, and writes the report; returns whether
	/// every page passed.
	fn finish(self, notes: &[String]) -> Result<bool> {
		println!("\n{} passed, {} failed", self.passed, self.failed);

		for note in notes {
			println!("note: {note}");
		}

		if let Some(report) = &self.report {
			report.write(notes)?;
			println!("Report: {}", report.path().display());
		}

		Ok(self.failed == 0)
	}
}

struct TestOptions<'a> {
	devices: &'a [Device],
	mode: UpdateMode,
	visual: bool,
}

/// Checks every HTML file. Finding no page is a mistake if `required`.
fn test(
	root: &Path,
	paths: &[PathBuf],
	snapshots: &Path,
	options: &TestOptions<'_>,
	required: bool,
	tally: &mut Tally,
) -> Result<()> {
	let snapshots = root.join(snapshots);
	let pages = find_pages(root, paths, &snapshots)?;

	if pages.is_empty() && required {
		anyhow::bail!("no .html files found");
	}

	// Emptied when the browser cannot be started (none was found): the check
	// goes on with the text snapshots.
	let mut devices = options.devices;

	for page in &pages {
		let check = check_page_with_screenshots(
			root,
			page,
			&snapshots,
			devices,
			options.mode,
			options.visual,
		);

		if check.browser_error.is_some() && !options.visual {
			devices = &[];
		}

		tally.add(
			Kind::Page,
			&page.display().to_string(),
			&check,
			options.visual,
		);
	}

	Ok(())
}

/// The pages to check of a site. `--url` alone is just those pages; with
/// `--crawl`, or from `html-snap.toml`, it is the whole site.
fn site_pages(
	urls: &[String],
	crawl: bool,
	max_pages: Option<usize>,
	config: Config,
) -> Result<Pages> {
	let whole = crawl || urls.is_empty();
	let follow = crawl || (urls.is_empty() && config.crawl.unwrap_or(true));

	if max_pages.is_some() && !follow {
		anyhow::bail!("--max-pages is for following links: use it with --crawl");
	}

	let mut urls = urls.to_vec();

	if urls.is_empty() {
		urls.extend(config.url);
	}

	if whole && let Some(start) = urls.first().cloned() {
		for page in &config.pages {
			let url = url::Url::parse(&start)
				.and_then(|start| start.join(page))
				.with_context(|| format!("invalid page {page} of {start}"))?;
			urls.push(url.into());
		}
	}

	Pages::new(
		&urls,
		follow.then(|| Crawl {
			skip: config.skip,
			max_pages: max_pages.or(config.max_pages).unwrap_or(MAX_PAGES),
		}),
	)
}

/// Checks pages served at a URL, and prints the total with the ones already in
/// `tally`; returns whether all of them matched.
fn test_site(
	checker: UrlChecker,
	snapshots: &Path,
	mut pages: Pages,
	scenarios: &[ConfiguredScenario],
	options: &TestOptions<'_>,
	mut tally: Tally,
) -> Result<bool> {
	let checker = if options.visual {
		checker.always_capture_screenshots()
	} else {
		checker
	};

	while let Some(url) = pages.next() {
		let check = checker.check(url.as_str(), snapshots, options.devices, options.mode);
		pages.add_links(&url, &check.links, snapshots);

		tally.add(Kind::Page, url.as_str(), &check.page, options.visual);
	}

	for scenario in scenarios {
		let check = scenario.check(&checker, snapshots, options.devices, options.mode);
		tally.add(Kind::Scenario, scenario.name(), &check, options.visual);
	}

	tally.finish(&pages.notes())
}

/// Prints what was found for a page; returns whether it passed.
fn print_check(page: &str, check: &PageCheck, visual: bool) -> bool {
	let visual_failed = visual
		&& (check.browser_error.is_some()
			|| check
				.screenshots
				.iter()
				.any(|(_, s)| !matches!(s, Screenshot::Matched)));

	match &check.text {
		Ok(()) if visual_failed => println!("FAIL  {page}"),
		Ok(()) => println!("ok    {page}"),
		Err(msg) => println!("FAIL  {page}\n{msg}\n"),
	}

	if let Some(e) = &check.browser_error {
		if visual {
			eprintln!("error: --visual requires screenshots: {e}\n");
		} else {
			eprintln!("warning: screenshots skipped: {e}\n");
		}
	}

	for (device, screenshot) in &check.screenshots {
		match screenshot {
			Screenshot::Matched => {}
			Screenshot::Changed(msg) => println!("{msg}\n"),
			Screenshot::Failed(msg) => {
				println!("FAIL  {page} ({})\n{msg}\n", device.name())
			}
			Screenshot::NotTaken(e) => {
				let level = if visual { "error" } else { "warning" };
				eprintln!("{level}: no {} screenshot of {page}: {e}\n", device.name())
			}
		}
	}

	check.passed() && !visual_failed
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
		} else if path.extension().is_some_and(|e| e == "html") && !report::is_report(&path) {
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
