//! `html-snap` and `cargo html-snap`: check pages against text snapshots (with screenshots to
//! see what changed), and review pending snapshots.

mod config;
mod crawl;
mod server;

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
use html_snap::Scenario;
use html_snap::Screenshot;
use html_snap::UpdateMode;
use html_snap::UrlChecker;
use html_snap::check_page;
use html_snap::review::Pending;
use html_snap::review::find_pending;

use self::config::Config;
use self::crawl::Crawl;
use self::crawl::Pages;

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
	/// what changed. They never fail the check. They need a Chromium-based
	/// browser; without one, only the text snapshots are checked.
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
			review,
			device,
		} => {
			let mode = if *accept {
				UpdateMode::Always
			} else {
				UpdateMode::from_env()
			};

			let devices = devices(device);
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

				let tally = if scenario.is_empty() {
					test(
						&cli.root,
						paths,
						snapshots,
						&devices,
						mode,
						scenarios.is_empty(),
					)?
				} else {
					Tally::default()
				};

				if scenarios.is_empty() {
					tally.finish()
				} else {
					test_site(
						&checker(&config, ignore)?,
						&cli.root.join(snapshots),
						Pages::new(&[], None)?,
						&scenarios,
						&devices,
						mode,
						tally,
					)
				}
			} else {
				let scenarios = site_scenarios(url, *crawl, scenario, &config)?;
				let checker = checker(&config, ignore)?;
				let pages = if scenario.is_empty() {
					site_pages(url, *crawl, *max_pages, config)?
				} else {
					Pages::new(&[], None)?
				};

				test_site(
					&checker,
					&cli.root.join(snapshots),
					pages,
					&scenarios,
					&devices,
					mode,
					Tally::default(),
				)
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
}

impl Tally {
	fn add(&mut self, passed: bool) {
		if passed {
			self.passed += 1;
		} else {
			self.failed += 1;
		}
	}

	/// Prints the total; returns whether every page passed.
	fn finish(&self) -> bool {
		println!("\n{} passed, {} failed", self.passed, self.failed);

		self.failed == 0
	}
}

/// What checks the pages in the browser, as `html-snap.toml` says.
fn checker(config: &Config, ignore: &[String]) -> Result<UrlChecker> {
	let ignore: Vec<_> = config.ignore.iter().chain(ignore).cloned().collect();
	let mut checker = UrlChecker::new(&ignore).map_err(anyhow::Error::msg)?;

	if let Some(date) = config.date()? {
		checker = checker.fixed_date(date);
	}

	if config.offline {
		checker = checker.offline();
	}

	Ok(checker)
}

/// Checks every page against its text snapshot. Only `page.snap` decides: the screenshots are there to see what
/// changed, since they depend on the system and its fonts. They are taken when
/// the text snapshot is new or changed, or with `--accept`, so a page that did
/// not change never opens the browser. Finding no page is a mistake if `required`.
fn test(
	root: &Path,
	paths: &[PathBuf],
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
	required: bool,
) -> Result<Tally> {
	let snapshots = root.join(snapshots);
	let pages = find_pages(root, paths, &snapshots)?;

	if pages.is_empty() && required {
		anyhow::bail!("no .html files found");
	}

	let mut tally = Tally::default();
	// Emptied when the browser cannot be started (none was found): the check
	// goes on with the text snapshots.
	let mut devices = devices;

	for page in &pages {
		let check = check_page(root, page, &snapshots, devices, mode);

		if check.browser_error.is_some() {
			devices = &[];
		}

		tally.add(report(&page.display().to_string(), &check));
	}

	Ok(tally)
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

/// The scenarios to check: the ones in `names`, or all of them with the whole
/// site.
fn site_scenarios(
	urls: &[String],
	crawl: bool,
	names: &[String],
	config: &Config,
) -> Result<Vec<Scenario>> {
	let start = urls.first().or(config.url.as_ref());
	let start = start.context("scenarios need the address of the site")?;

	scenarios(start, crawl || urls.is_empty(), names, config)
}

/// The scenarios to check when the pages are files: the ones in `names`, or all
/// of them. Serves the files of the project for them.
fn file_scenarios(root: &Path, names: &[String], config: &Config) -> Result<Vec<Scenario>> {
	if names.is_empty() && config.scenarios.is_empty() {
		return Ok(Vec::new());
	}

	let scenarios = scenarios(&server::serve(root)?, true, names, config)?;

	for scenario in &scenarios {
		let url = url::Url::parse(&scenario.url)?;

		// The server redirects `/blog` to `/blog/`.
		if server::find_file(root, url.path()).is_none()
			&& server::find_file(root, &format!("{}/", url.path())).is_none()
		{
			anyhow::bail!(
				"the page of scenario {:?} is not a file of the project: {}. If it is served by an app, set `url` in html-snap.toml",
				scenario.name,
				url.path()
			);
		}
	}

	Ok(scenarios)
}

/// The scenarios in `names`, or all of them if there are no names and `all` is
/// set, with their pages at the site of `start`.
fn scenarios(start: &str, all: bool, names: &[String], config: &Config) -> Result<Vec<Scenario>> {
	for name in names {
		if !config.scenarios.iter().any(|s| s.name == *name) {
			anyhow::bail!("there is no scenario {name:?} in html-snap.toml");
		}
	}

	config
		.scenarios
		.iter()
		.filter(|s| names.contains(&s.name) || (names.is_empty() && all))
		.map(|s| {
			let url = url::Url::parse(start)
				.and_then(|start| start.join(&s.page))
				.with_context(|| format!("invalid page {} of {start}", s.page))?;

			// `//example.com` is another site.
			if url.origin() != url::Url::parse(start)?.origin() {
				anyhow::bail!("`page` of scenario {:?} must be a path: {}", s.name, s.page);
			}

			Ok(Scenario {
				name: s.name.clone(),
				url: url.into(),
				steps: s.steps()?,
				full_page: s.full_page,
			})
		})
		.collect()
}

/// Checks pages served at a URL, and prints the total with the ones already in
/// `tally`; returns whether all of them matched.
fn test_site(
	checker: &UrlChecker,
	snapshots: &Path,
	mut pages: Pages,
	scenarios: &[Scenario],
	devices: &[Device],
	mode: UpdateMode,
	mut tally: Tally,
) -> bool {
	while let Some(url) = pages.next() {
		let check = checker.check(url.as_str(), snapshots, devices, mode);
		pages.add_links(&url, &check.links, snapshots);

		tally.add(report(url.as_str(), &check.page));
	}

	for scenario in scenarios {
		let check = checker.check_scenario(scenario, snapshots, devices, mode);
		tally.add(report(&format!("scenario {}", scenario.name), &check));
	}

	let ok = tally.finish();

	for note in pages.notes() {
		println!("note: {note}");
	}

	ok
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
