//! Snapshots of pages served at a URL (Django, React, anything): the page is
//! opened in the browser and compared as rendered, after its JavaScript ran.
//!
//! What changes on every run or build without the page changing (CSRF tokens,
//! nonces, hashes in file names, the server's address) is replaced by a
//! placeholder such as `[hash]`.

use std::collections::BTreeMap;
use std::collections::HashSet;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;

use scraper::Html;
use scraper::Node;
use scraper::Selector;
use scraper::node::Element;
use scraper::node::Text;
use url::Url;

use crate::Device;
use crate::PageCheck;
use crate::Step;
use crate::UpdateMode;
use crate::browser::Browser;
use crate::browser::Page;
use crate::browser::Rendered;
use crate::browser::SessionState;
use crate::browser::World;
use crate::project::fixtures::Fixture;

/// Folder of the URL snapshots, so they never mix with those of HTML files.
pub(crate) const URL_DIR: &str = "_url";
/// And the folder of the scenarios.
pub(crate) const SCENARIO_DIR: &str = "_scenario";

/// Form fields and `<meta>` names holding a CSRF token: Django, Rails, Laravel,
/// Spring, ASP.NET, Flask.
const CSRF_NAMES: &[&str] = &[
	"csrfmiddlewaretoken",
	"authenticity_token",
	"csrf-token",
	"csrf_token",
	"_token",
	"_csrf",
	"__RequestVerificationToken",
];

/// Extensions of the files bundlers put a hash in the name of.
const ASSET_EXTS: &[&str] = &[
	"js",
	"mjs",
	"css",
	"map",
	"json",
	"png",
	"jpg",
	"jpeg",
	"gif",
	"svg",
	"webp",
	"avif",
	"ico",
	"woff",
	"woff2",
	"ttf",
	"otf",
	"eot",
	"mp4",
	"webm",
	"wasm",
	"webmanifest",
];

/// Pages checked before the browser is restarted. Each one is opened in its own
/// incognito context, which `headless_chrome` has no way to dispose of.
const PAGES_PER_BROWSER: usize = 40;

/// Checks pages served at a URL. Keeps a browser open between them.
pub struct UrlChecker {
	/// The browser, and how many pages it checked.
	browser: Mutex<(Arc<Browser>, usize)>,
	ignore: Vec<String>,
	selectors: Vec<Selector>,
	world: World,
	always_capture: bool,
}

/// What [`UrlChecker::check`] found for one page.
#[derive(Debug)]
pub struct UrlCheck {
	pub page: PageCheck,
	/// Where the links of the page lead to, as full URLs, in page order.
	/// Without those to download a file and those in ignored elements.
	pub links: Vec<String>,
}

impl UrlCheck {
	fn failed(msg: String) -> Self {
		Self {
			page: PageCheck {
				text: Err(msg),
				screenshots: Vec::new(),
				browser_error: None,
				changes: Vec::new(),
			},
			links: Vec::new(),
		}
	}
}

/// A page served at a URL, after some steps: the error of a form, an open menu.
#[derive(Debug, Clone)]
pub struct Scenario {
	/// Names the folder of its snapshots.
	pub name: String,
	/// The page it starts at.
	pub url: String,
	pub steps: Vec<Step>,
	/// Whether screenshots without a selector show the whole page or the
	/// viewport. At the end of the scenario, an overflowing dialog that covers
	/// the viewport is captured whole even in viewport mode.
	pub full_page: bool,
}

pub(crate) struct Session {
	name: String,
	url: Url,
	steps: Vec<Step>,
	desktop: OnceLock<Result<SessionState, String>>,
	mobile: OnceLock<Result<SessionState, String>>,
}

impl Session {
	pub(crate) fn new(name: String, url: Url, steps: Vec<Step>) -> Self {
		Self {
			name,
			url,
			steps,
			desktop: OnceLock::new(),
			mobile: OnceLock::new(),
		}
	}

	fn state(
		&self,
		browser: &Browser,
		device: Device,
		world: &World,
	) -> Result<&SessionState, String> {
		let slot = match device {
			Device::Desktop => &self.desktop,
			Device::Mobile => &self.mobile,
		};

		slot
			.get_or_init(|| {
				let setup = || {
					let page = browser.open_url(&self.url, device, world)?;
					page.run(&self.steps, |_, _, _| Ok(()))?;
					page.session_state(browser, &self.url)
				};

				setup().map_err(|e| {
					format!(
						"html-snap: session {:?} ({}): {e}",
						self.name,
						device.name()
					)
				})
			})
			.as_ref()
			.map_err(Clone::clone)
	}
}

/// What a scenario of `html-snap.toml` has besides its steps.
#[derive(Default)]
pub(crate) struct ScenarioSetup<'a> {
	pub(crate) session: Option<&'a Session>,
	pub(crate) fixtures: Arc<[Fixture]>,
	/// The time it always is, instead of the one of the checker.
	pub(crate) date: Option<i64>,
}

struct ScenarioRun<'a> {
	steps: &'a [Step],
	full_page: bool,
	setup: ScenarioSetup<'a>,
}

struct SnapshotOutput {
	dir: PathBuf,
	/// `None` for the page itself, or the end of the scenario.
	checkpoint: Option<String>,
	text: String,
	shots: Vec<(Device, crate::Result<Vec<u8>>)>,
}

impl SnapshotOutput {
	fn new(dir: PathBuf, checkpoint: Option<String>, text: String) -> Self {
		Self {
			dir,
			checkpoint,
			text,
			shots: Vec::new(),
		}
	}

	fn remove_reverted(&self, mode: UpdateMode) {
		if crate::html::is_saved(&self.dir, &self.text) {
			let was_pending = crate::html::is_pending(&self.dir);
			let _ = crate::html::check_text(&self.dir, &self.text, mode);
			crate::page::remove_stale(&self.dir, was_pending, mode);
		}
	}
}

pub(crate) fn validate_checkpoints(steps: &[Step]) -> Result<(), String> {
	let mut folders = HashSet::new();

	for (i, step) in steps.iter().enumerate() {
		if let Step::Checkpoint { name, .. } = step
			&& (name.trim().is_empty() || !folders.insert(folder_name(name)))
		{
			return Err(format!(
				"step {}: every checkpoint needs a name of its own: {name:?}",
				i + 1
			));
		}
	}

	Ok(())
}

impl UrlChecker {
	/// Starts the browser, which is required here. `ignore` has CSS selectors
	/// of the elements left out of the snapshots: dates, random content.
	pub fn new(ignore: &[String]) -> Result<Self, String> {
		let selectors = ignore
			.iter()
			.map(|s| {
				Selector::parse(s).map_err(|e| format!("html-snap: invalid CSS selector {s:?}: {e}"))
			})
			.collect::<Result<_, _>>()?;
		let browser = crate::page::shared_browser().map_err(|e| format!("html-snap: {e}"))?;

		Ok(Self {
			browser: Mutex::new((browser, 0)),
			ignore: ignore.to_vec(),
			selectors,
			world: World::default(),
			always_capture: false,
		})
	}

	/// Stops the clock of the pages at `date`, in milliseconds since 1970, and
	/// puts them in UTC. Timers still run.
	pub fn fixed_date(mut self, date: i64) -> Self {
		self.world.date = Some(date);
		self
	}

	/// Blocks the requests of a page to any other site: APIs, fonts, scripts.
	pub fn offline(mut self) -> Self {
		self.world.offline = true;
		self
	}

	pub(crate) fn fixtures(mut self, fixtures: Vec<Fixture>) -> Self {
		self.world.fixtures = fixtures.into();
		self
	}

	/// Takes screenshots even when the text snapshot matches.
	pub fn always_capture_screenshots(mut self) -> Self {
		self.always_capture = true;
		self
	}

	/// The browser to check one page with. The old one closes when the checks
	/// still using it finish.
	fn browser(&self) -> Result<Arc<Browser>, String> {
		let mut slot = self.browser.lock().unwrap_or_else(|e| e.into_inner());

		if slot.1 >= PAGES_PER_BROWSER {
			let new = Browser::launch().map_err(|e| format!("html-snap: {e}"))?;
			*slot = (Arc::new(new), 0);
		}

		slot.1 += 1;

		Ok(Arc::clone(&slot.0))
	}

	/// Checks the page at `url` against `page.snap` in [`url_snapshot_dir`]. As
	/// with files, screenshots on `devices` are taken when the page is new or
	/// changed (or when requested by [`Self::always_capture_screenshots`]),
	/// and do not fail the check.
	///
	/// A page that cannot be opened fails. One answered with an error status
	/// (404, 500) is compared like any other: the status is in the snapshot.
	pub fn check(
		&self,
		url: &str,
		snapshots: &Path,
		devices: &[Device],
		mode: UpdateMode,
	) -> UrlCheck {
		match parse(url) {
			Ok(parsed) => {
				let dir = snapshots.join(subdir(&parsed));

				let run = ScenarioRun {
					steps: &[],
					full_page: true,
					setup: ScenarioSetup::default(),
				};

				self.check_steps(&parsed, run, &dir, devices, mode)
			}
			Err(msg) => UrlCheck::failed(msg),
		}
	}

	/// Checks the page at each checkpoint and at the end, as [`UrlChecker::check`]
	/// does, in [`scenario_snapshot_dir`]. Fails if a step cannot be done. For
	/// each device the scenario starts over, without the cookies of the last time.
	pub fn check_scenario(
		&self,
		scenario: &Scenario,
		snapshots: &Path,
		devices: &[Device],
		mode: UpdateMode,
	) -> PageCheck {
		self.check_configured_scenario(scenario, snapshots, devices, mode, ScenarioSetup::default())
	}

	pub(crate) fn check_configured_scenario(
		&self,
		scenario: &Scenario,
		snapshots: &Path,
		devices: &[Device],
		mode: UpdateMode,
		setup: ScenarioSetup<'_>,
	) -> PageCheck {
		if let Err(msg) = validate_checkpoints(&scenario.steps) {
			return UrlCheck::failed(format!("scenario {:?}: {msg}", scenario.name)).page;
		}

		let dir = scenario_snapshot_dir(&scenario.name, snapshots);

		match parse(&scenario.url) {
			Ok(url) => self.check_steps(
				&url,
				ScenarioRun {
					steps: &scenario.steps,
					full_page: scenario.full_page,
					setup,
				},
				&dir,
				devices,
				mode,
			),
			Err(msg) => UrlCheck::failed(msg),
		}
		.page
	}

	fn check_steps(
		&self,
		url: &Url,
		run: ScenarioRun<'_>,
		dir: &Path,
		devices: &[Device],
		mode: UpdateMode,
	) -> UrlCheck {
		let ScenarioRun {
			steps,
			full_page,
			setup: ScenarioSetup {
				session,
				fixtures,
				date,
			},
		} = run;
		// The login of a session is shared, so it keeps the date of the checker.
		let world = World {
			date: date.or(self.world.date),
			..self.world.clone()
		};
		let browser = match self.browser() {
			Ok(browser) => browser,
			Err(msg) => return UrlCheck::failed(msg),
		};

		let mut checkpoints = BTreeMap::<usize, SnapshotOutput>::new();
		let mut run = |device| {
			let state = session
				.map(|session| session.state(&browser, device, &self.world))
				.transpose()?;
			let page = browser
				.open_configured(url, device, &world, Arc::clone(&fixtures), state)
				.map_err(|e| format!("html-snap: could not open {url}: {e}"))?;
			page
				.run(steps, |index, name, selector| {
					if device == Device::Desktop {
						let (text, _) = snapshot(url, &page.rendered()?, &self.selectors);
						let dir = dir.join("checkpoints").join(folder_name(name));
						checkpoints.insert(
							index,
							SnapshotOutput::new(dir, Some(name.to_string()), text),
						);
					}

					let output = checkpoints.get_mut(&index).expect("desktop runs first");

					if devices.contains(&device) && self.should_capture(output, mode) {
						let png = page
							.checkpoint_screenshot(&self.ignore, full_page, selector)
							.map_err(|e| crate::Error::Browser(format!("checkpoint {name:?}: {e}")));
						output.shots.push((device, png));
					}

					Ok(())
				})
				.map_err(|e| format!("html-snap: {url}: {e}"))?;
			Ok::<_, String>(page)
		};

		// The text is always the desktop page, whatever the screenshots are of.
		let opened = run(Device::Desktop).and_then(|page| {
			let rendered = page
				.rendered()
				.map_err(|e| format!("html-snap: could not read {url}: {e}"))?;

			Ok((page, rendered))
		});

		let (desktop, rendered) = match opened {
			Ok(opened) => opened,
			Err(msg) => {
				for checkpoint in checkpoints.values() {
					checkpoint.remove_reverted(mode);
				}

				return UrlCheck::failed(msg);
			}
		};

		let (text, links) = snapshot(url, &rendered, &self.selectors);
		// Nothing is saved until every device is done: a step that cannot be done
		// in one, such as a button hidden on mobile, is a failure. Each
		// screenshot is taken as soon as its page is ready.
		let mut output = SnapshotOutput::new(dir.to_path_buf(), None, text);
		let capture = self.should_capture(&output, mode);

		if capture && devices.contains(&Device::Desktop) {
			output.shots.push((
				Device::Desktop,
				self.screenshot(&desktop, Device::Desktop, full_page),
			));
		}

		drop(desktop);

		for &device in devices.iter().filter(|&&d| d != Device::Desktop) {
			if steps.is_empty() && session.is_none() {
				if capture {
					let page = run(device).map_err(crate::Error::Browser);
					output.shots.push((
						device,
						page.and_then(|page| self.screenshot(&page, device, full_page)),
					));
				}

				continue;
			}

			match run(device) {
				Ok(page) if capture => output
					.shots
					.push((device, self.screenshot(&page, device, full_page))),
				Ok(_) => {}
				Err(msg) => {
					// The desktop text matches again: what was pending is stale.
					for checkpoint in checkpoints.values().chain([&output]) {
						checkpoint.remove_reverted(mode);
					}

					return UrlCheck::failed(format!("{msg} (on {})", device.name()));
				}
			}
		}

		let mut check = PageCheck {
			text: Ok(()),
			screenshots: Vec::new(),
			browser_error: None,
			changes: Vec::new(),
		};

		let mut errors = Vec::new();

		for output in checkpoints.into_values().chain([output]) {
			self.compare_snapshot(output, mode, &mut errors, &mut check);
		}

		if !errors.is_empty() {
			check.text = Err(errors.join("\n\n"));
		}

		UrlCheck { page: check, links }
	}

	fn should_capture(&self, output: &SnapshotOutput, mode: UpdateMode) -> bool {
		self.always_capture
			|| mode == UpdateMode::Always
			|| !crate::html::is_saved(&output.dir, &output.text)
	}

	fn compare_snapshot(
		&self,
		output: SnapshotOutput,
		mode: UpdateMode,
		errors: &mut Vec<String>,
		check: &mut PageCheck,
	) {
		let SnapshotOutput {
			dir,
			checkpoint,
			text,
			shots,
		} = output;
		let mut error = None;
		let was_pending = crate::html::is_pending(&dir);

		match crate::html::check_text(&dir, &text, mode) {
			Err(msg) => {
				errors.push(msg.clone());
				error = Some(msg);
			}
			Ok(()) if mode != UpdateMode::Always => {
				crate::page::remove_stale(&dir, was_pending, mode);

				if !self.always_capture {
					return;
				}
			}
			Ok(()) => {}
		}

		check.add_snapshot(&dir, checkpoint, error, shots, mode);
	}

	fn screenshot(&self, page: &Page, device: Device, full_page: bool) -> crate::Result<Vec<u8>> {
		page.stabilize(&self.screenshot_css())?;

		if full_page {
			page.full_screenshot()
		} else {
			page.screen_screenshot(device)
		}
	}

	fn screenshot_css(&self) -> String {
		// One rule each: an invalid one would drop the others.
		self
			.ignore
			.iter()
			.map(|s| format!("{s} {{ visibility: hidden !important; }} "))
			.collect()
	}
}

/// Folder holding the snapshots of the page at `url`:
/// `http://localhost:8000/login/` is `<snapshots>/_url/login`. The host is not
/// part of it, so a page has the same snapshot on any port, and neither is a
/// `/` at the end.
///
/// A part of the path that is not a plain lowercase name, or has a query, gets
/// a suffix: `/Blog?page=2` is `_url/blog_page_2~df358b22`. So
/// different pages have different folders on every system.
pub fn url_snapshot_dir(url: &str, snapshots: &Path) -> Result<PathBuf, String> {
	Ok(snapshots.join(subdir(&parse(url)?)))
}

/// Folder holding the snapshots of the scenario `name`: `login-error` is
/// `<snapshots>/_scenario/login-error`.
pub fn scenario_snapshot_dir(name: &str, snapshots: &Path) -> PathBuf {
	snapshots.join(SCENARIO_DIR).join(folder_name(name))
}

fn parse(url: &str) -> Result<Url, String> {
	match Url::parse(url) {
		Ok(parsed) if matches!(parsed.scheme(), "http" | "https") => Ok(parsed),
		Err(e) if url.contains("://") => Err(format!("html-snap: invalid URL {url}: {e}")),
		_ => Err(format!(
			"html-snap: invalid URL {url}: it must start with http:// or https://"
		)),
	}
}

fn subdir(url: &Url) -> PathBuf {
	let path = url.path();
	let path = path.strip_prefix('/').unwrap_or(path);
	let path = path.strip_suffix('/').unwrap_or(path);
	let mut parts: Vec<String> = path.split('/').map(str::to_string).collect();

	// `/?q=a` and `/#/login` are pages of their own.
	if let Some(last) = parts.last_mut() {
		for (mark, part) in [('?', url.query()), ('#', url.fragment())] {
			if let Some(part) = part.filter(|p| !p.is_empty()) {
				last.push(mark);
				last.push_str(part);
			}
		}
	}

	let mut dir = PathBuf::from(URL_DIR);

	// The root page has a single, empty part.
	if parts != [""] {
		dir.extend(parts.iter().map(|part| folder_name(part)));
	}

	dir
}

/// `part` itself if it is a plain name, else a readable version of it with a
/// hash, which makes it unique.
fn folder_name(part: &str) -> String {
	if is_plain_name(part) {
		return part.to_string();
	}

	let readable: String = part
		.chars()
		.take(60)
		.map(|c| {
			if c.is_ascii_alphanumeric() || c == '-' {
				c.to_ascii_lowercase()
			} else {
				'_'
			}
		})
		.collect();
	// FNV-1a: the standard library's hash may change between versions of Rust.
	let hash = part.bytes().fold(0x811c_9dc5_u32, |hash, byte| {
		(hash ^ u32::from(byte)).wrapping_mul(0x0100_0193)
	});

	format!("{readable}~{hash:08x}")
}

/// Whether `part` can be a folder as it is, on every system, and is not taken
/// for something else.
fn is_plain_name(part: &str) -> bool {
	let base = part.split('.').next().unwrap_or_default();
	// Device names on Windows, with any extension.
	let device = matches!(base, "con" | "prn" | "aux" | "nul")
		|| (base.len() == 4
			&& (base.starts_with("com") || base.starts_with("lpt"))
			&& base.ends_with(|c: char| c.is_ascii_digit()));
	// The files of the page above, and folders `review` skips.
	let taken = part.starts_with("page.snap")
		|| part.starts_with("desktop.")
		|| part.starts_with("mobile.")
		|| matches!(part, "target" | "node_modules");

	(1..=80).contains(&part.len())
		&& !part.starts_with('.')
		&& !part.ends_with('.')
		&& !device
		&& !taken
		&& part
			.bytes()
			.all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"-_.".contains(&b))
}

/// The text snapshot of a rendered page, the normalized page and then its CSS,
/// and where its links lead to.
fn snapshot(requested: &Url, page: &Rendered, ignore: &[Selector]) -> (String, Vec<String>) {
	let mut doc = Html::parse_document(&page.html);
	remove_ignored(&mut doc, ignore);
	let links = links(&doc, &page.url);
	mask_document(&mut doc);

	let path_of = |url: &Url| url[url::Position::BeforePath..].to_string();
	let mut out = format!("---\nsource: {}\n", path_of(requested));

	if let Ok(url) = Url::parse(&page.url)
		&& url != *requested
	{
		let to = if url.origin() == requested.origin() {
			path_of(&url)
		} else {
			url.to_string()
		};

		out.push_str(&format!("redirected: {to}\n"));
	}

	if page.status != 0 {
		out.push_str(&format!("status: {}\n", page.status));
	}

	out.push_str("---\n");
	crate::html::print_document(&doc, &mut out);
	out.push_str(&mask_hashes(&page.css));

	let text = mask_origin(&out, &requested.origin().ascii_serialization());

	(text, links)
}

fn links(doc: &Html, page_url: &str) -> Vec<String> {
	let Ok(mut base) = Url::parse(page_url) else {
		return Vec::new();
	};

	let select = |selector| Selector::parse(selector).expect("valid");

	if let Some(href) = doc
		.select(&select("base[href]"))
		.find_map(|el| el.attr("href"))
		&& let Ok(url) = base.join(href)
	{
		base = url;
	}

	doc
		.select(&select(
			"a[href]:not([download]), area[href]:not([download])",
		))
		.filter_map(|el| base.join(el.attr("href")?).ok())
		.map(String::from)
		.collect()
}

/// Empties the elements matching `ignore`. The element itself stays, so its
/// removal from the page is still a change.
fn remove_ignored(doc: &mut Html, ignore: &[Selector]) {
	let ids: Vec<_> = ignore
		.iter()
		.flat_map(|s| doc.select(s).map(|el| el.id()))
		.collect();

	for id in ids {
		let Some(mut node) = doc.tree.get_mut(id) else {
			continue;
		};

		while let Some(mut child) = node.first_child() {
			child.detach();
		}

		let mut void = false;

		if let Node::Element(el) = node.value() {
			el.attrs.clear();
			void = crate::html::is_void(el.name());
		}

		if !void {
			node.append(Node::Text(Text {
				text: "[ignored]".into(),
			}));
		}
	}
}

fn mask_document(doc: &mut Html) {
	for node in doc.tree.values_mut() {
		if let Node::Element(el) = node {
			mask_element(el);
		}
	}

	// Inline scripts and styles name hashed files too.
	let raw = Selector::parse("script, style").expect("valid");
	let texts: Vec<_> = doc
		.select(&raw)
		.flat_map(|el| el.children().map(|c| c.id()))
		.collect();

	for id in texts {
		if let Some(mut node) = doc.tree.get_mut(id)
			&& let Node::Text(text) = node.value()
		{
			text.text = mask_hashes(&text.text).as_str().into();
		}
	}
}

fn mask_element(el: &mut Element) {
	let token_attr = match el.name() {
		"input" => "value",
		"meta" => "content",
		_ => "",
	};

	let csrf = el.attr("name").is_some_and(|n| CSRF_NAMES.contains(&n));

	for (name, value) in el.attrs.iter_mut() {
		let name: &str = &name.local;

		if csrf && name == token_attr {
			*value = "[csrf]".into();
		} else if name == "nonce" {
			*value = "[nonce]".into();
		} else if name == "integrity" {
			// The hash of the file's content.
			*value = "[hash]".into();
		} else {
			let masked = mask_hashes(value);

			if masked != **value {
				*value = masked.as_str().into();
			}
		}
	}
}

/// Replaces the server's address, which often has a random port in tests.
fn mask_origin(text: &str, origin: &str) -> String {
	let mut out = String::with_capacity(text.len());
	let mut rest = text;

	while let Some(at) = rest.find(origin) {
		let (before, after) = (&rest[..at], &rest[at + origin.len()..]);
		// `http://localhost:80` is not the start of `http://localhost:8000`.
		let longer = after.starts_with(|c: char| c.is_ascii_alphanumeric() || ":.-".contains(c));
		out.push_str(before);
		out.push_str(if longer { origin } else { "[origin]" });
		rest = after;
	}

	out.push_str(rest);

	out
}

/// Replaces the hash bundlers put in file names: `/assets/index-BsX3kLmP.js`
/// becomes `/assets/index-[hash].js`.
fn mask_hashes(text: &str) -> String {
	let in_url = |c: char| c.is_ascii_alphanumeric() || "_-./:?=&%~@+".contains(c);
	let mut out = String::with_capacity(text.len());
	let mut rest = text;

	while !rest.is_empty() {
		let end = rest.find(|c| !in_url(c)).unwrap_or(rest.len());
		let (url, after) = rest.split_at(end);
		mask_url(url, &mut out);

		let next = after.find(in_url).unwrap_or(after.len());
		out.push_str(&after[..next]);
		rest = &after[next..];
	}

	out
}

fn mask_url(url: &str, out: &mut String) {
	let (path, query) = match url.split_once('?') {
		Some((path, query)) => (path, Some(query)),
		None => (url, None),
	};

	let (dir, name) = path.split_at(path.rfind('/').map_or(0, |i| i + 1));
	let asset = name
		.rsplit_once('.')
		.filter(|(_, ext)| ASSET_EXTS.contains(ext));

	let Some((stem, ext)) = asset else {
		out.push_str(url);

		return;
	};

	out.push_str(dir);

	for (i, part) in stem.split('.').enumerate() {
		if i > 0 {
			out.push('.');
		}

		out.push_str(&mask_name_part(part, i == 0));
	}

	out.push('.');
	out.push_str(ext);

	if let Some(query) = query {
		// Cache busting: `app.js?v=0a1b2c3d`. A plain `?v=2` is kept.
		let query: Vec<_> = query
			.split('&')
			.map(|pair| match pair.split_once('=') {
				Some((key, value)) if is_hex_hash(value, 8) => format!("{key}=[hash]"),
				_ if is_hex_hash(pair, 8) => "[hash]".to_string(),
				_ => pair.to_string(),
			})
			.collect();
		out.push('?');
		out.push_str(&query.join("&"));
	}
}

/// `part` is a piece of a file name between dots; `first` if it starts the name.
fn mask_name_part(part: &str, first: bool) -> String {
	// A whole name is only a hash when long: `decade12.css` is a name.
	if is_hex_hash(part, if first { 12 } else { 8 }) || (!first && is_mixed_hash(part)) {
		return "[hash]".to_string();
	}

	if let Some(i) = part.rfind(['-', '_'])
		&& is_hex_hash(&part[i + 1..], 8)
	{
		return format!("{}[hash]", &part[..=i]);
	}

	// Vite's and esbuild's are 8 characters, and may have a `-` inside.
	if part.len() > 9 {
		let (name, hash) = part.split_at(part.len() - 8);

		if name.ends_with('-') && is_mixed_hash(hash) {
			return format!("{name}[hash]");
		}
	}

	part.to_string()
}

/// Hexadecimal, with digits and letters: `20261218` is a date.
fn is_hex_hash(s: &str, min: usize) -> bool {
	s.len() >= min
		&& s
			.bytes()
			.all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
		&& s.bytes().any(|b| b.is_ascii_digit())
		&& s.bytes().any(|b| b.is_ascii_alphabetic())
}

/// 8 characters of base64, base36 or base32, told from a word (`homepage`,
/// `DarkMode`, `version2`) by its capitals and digits.
fn is_mixed_hash(s: &str) -> bool {
	let upper = s.bytes().filter(u8::is_ascii_uppercase).count();
	let digits = s.bytes().filter(u8::is_ascii_digit).count();
	// `k3lm9xq2`, but not `photos12`.
	let digit_inside = s
		.as_bytes()
		.windows(2)
		.any(|w| w[0].is_ascii_digit() && w[1].is_ascii_alphabetic());

	s.len() == 8
		&& s
			.bytes()
			.all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
		&& ((upper > 0 && digits > 0) || upper > 2 || (digits > 1 && digit_inside))
}

#[cfg(test)]
mod tests {
	use super::*;

	fn snap(html: &str, ignore: &[&str]) -> String {
		let url = parse("http://localhost:8000/a/").unwrap();
		let page = Rendered {
			html: html.to_string(),
			css: String::new(),
			url: url.to_string(),
			status: 200,
		};

		let ignore: Vec<_> = ignore.iter().map(|s| Selector::parse(s).unwrap()).collect();

		snapshot(&url, &page, &ignore).0
	}

	#[test]
	fn links_are_resolved() {
		let found = |html: &str| links(&Html::parse_document(html), "http://x/a/b");

		assert_eq!(
			found("<a href=c>c</a><a href=/d>d</a><a>e</a><a href=f download>f</a><a href='//y/z'>z</a>"),
			["http://x/a/c", "http://x/d", "http://y/z"]
		);
		assert_eq!(
			found("<base href=/app/><a href=c>c</a>"),
			["http://x/app/c"]
		);
	}

	#[test]
	#[ignore = "needs a browser"]
	fn browser_is_restarted() {
		let checker = UrlChecker::new(&[]).unwrap();
		let first = checker.browser().unwrap();

		for _ in 1..PAGES_PER_BROWSER {
			assert!(Arc::ptr_eq(&first, &checker.browser().unwrap()));
		}

		let second = checker.browser().unwrap();
		assert!(!Arc::ptr_eq(&first, &second));
		assert!(Arc::ptr_eq(&second, &checker.browser().unwrap()));
	}

	#[test]
	fn folders() {
		let dir = |url: &str| url_snapshot_dir(url, Path::new("s")).unwrap();

		assert_eq!(dir("http://localhost:8000"), Path::new("s/_url"));
		assert_eq!(
			dir("http://localhost:8000/blog/a/"),
			Path::new("s/_url/blog/a")
		);
		assert_eq!(dir("http://x/../../etc"), Path::new("s/_url/etc"));
		assert_eq!(dir("http://x/a"), dir("http://y:1/a/"));
	}

	/// Distinct pages never share a folder, not even where case is ignored, and
	/// the names are valid on Windows.
	#[test]
	fn folders_are_distinct_and_portable() {
		let long = format!("/{}", "a".repeat(400));
		let paths = [
			"/",
			"/a",
			"/A",
			"/a?q=b",
			"/a%3Fq=b",
			"/a%3fq=b",
			"/a#q=b",
			"/a%23q=b",
			"/a:b",
			"/a_b",
			"/a%3Ab",
			"/a//b",
			"/a/b",
			"/?q",
			"/#/login",
			"/login",
			"/con",
			"/CON.txt",
			"/report.",
			"/report",
			"/a/page.snap",
			"/a/desktop.png",
			"/target/x",
			"/.well-known/x",
			"/ol%C3%A1",
			&long,
		];
		let dirs: Vec<_> = paths
			.iter()
			.map(|p| {
				url_snapshot_dir(&format!("http://x{p}"), Path::new(""))
					.unwrap()
					.to_string_lossy()
					.replace('\\', "/")
			})
			.collect();

		for (i, dir) in dirs.iter().enumerate() {
			assert!(!dirs[..i].contains(dir), "{} {dir}", paths[i]);
			assert_eq!(*dir, dir.to_lowercase());

			for name in dir.split('/').skip(1) {
				assert!(name.len() < 100, "{name}");
				assert!(!name.ends_with('.') && !name.starts_with('.'), "{name}");
				assert!(
					name
						.chars()
						.all(|c| c.is_ascii_alphanumeric() || "_-.~".contains(c)),
					"{name}"
				);
				assert!(
					!["con", "target", "page.snap", "desktop.png"].contains(&name)
						&& !name.starts_with("con."),
					"{name}"
				);
			}
		}
	}

	#[test]
	fn only_http_urls() {
		for url in ["localhost:8000/a", "file:///a.html", "/a", "http://"] {
			assert!(parse(url).is_err(), "{url}");
		}
	}

	#[test]
	fn hashes_in_file_names() {
		for (url, masked) in [
			("/assets/index-BsX3kLmP.js", "/assets/index-[hash].js"),
			("/assets/index-Bs-3kLmP.js", "/assets/index-[hash].js"),
			("/assets/index-BsXkLmPq.css", "/assets/index-[hash].css"),
			("main-5KX7ZQ2A.js", "main-[hash].js"),
			("index-k3lm9xq2.js", "index-[hash].js"),
			("/pkg/app_bg-BsX3kLmP.wasm", "/pkg/app_bg-[hash].wasm"),
			("/static/js/main.0a1b2c3d.js", "/static/js/main.[hash].js"),
			("main.0a1b2c3d.chunk.js", "main.[hash].chunk.js"),
			("/static/base.5af66c1b1797.css", "/static/base.[hash].css"),
			("0a1b2c3d4e5f6a7b.js", "[hash].js"),
			("app.js?v=0a1b2c3d", "app.js?v=[hash]"),
			(
				"a.0a1b2c3d.png 1x, b.0a1b2c3d.png 2x",
				"a.[hash].png 1x, b.[hash].png 2x",
			),
			("url(\"/f.0a1b2c3d.woff2\")", "url(\"/f.[hash].woff2\")"),
		] {
			assert_eq!(mask_hashes(url), masked);
		}

		for url in [
			"/static/style.css",
			"/static/site-homepage.js",
			"logo-DarkMode.svg",
			"site-version2.js",
			"trip-photos12.jpg",
			"report-20261218.png",
			"jquery-3.7.1.min.js",
			"app.js?v=2",
			"/users/0a1b2c3d4e5f",
			"olá, ção",
		] {
			assert_eq!(mask_hashes(url), url);
		}
	}

	#[test]
	fn tokens() {
		let page = |token: &str| {
			snap(
				&format!(
					"<meta name=csrf-token content={token}><script nonce={token}>a</script>\
					 <input type=hidden name=csrfmiddlewaretoken value={token}><input name=q value=kept>"
				),
				&[],
			)
		};

		assert_eq!(page("one"), page("two"));
		assert!(page("one").contains("kept"));
	}

	#[test]
	fn ignored_elements() {
		let page = |time: &str| {
			format!("<p>a</p><time datetime={time}>at <b>{time}</b></time><img class=r src={time}>")
		};

		let ignore = ["time", "time b", ".r"];
		let s = snap(&page("1"), &ignore);

		assert_eq!(s, snap(&page("2"), &ignore));
		assert!(s.contains("<time>[ignored]</time>\n"), "{s}");
		assert!(s.contains("<img>\n"), "{s}");
		assert_ne!(s, snap("<p>a</p>", &ignore));
	}

	#[test]
	fn origin() {
		assert_eq!(
			mask_origin("http://a:80/x http://a:8000/x http://a:80", "http://a:80"),
			"[origin]/x http://a:8000/x [origin]"
		);
	}

	#[test]
	fn redirects_and_status() {
		let requested = parse("http://localhost:8000/admin/").unwrap();
		let page = Rendered {
			html: "<p>a</p>".to_string(),
			css: String::new(),
			url: "http://localhost:8000/login/?next=/admin/".to_string(),
			status: 404,
		};

		let (s, _) = snapshot(&requested, &page, &[]);
		assert!(
			s.starts_with("---\nsource: /admin/\nredirected: /login/?next=/admin/\nstatus: 404\n---\n"),
			"{s}"
		);
	}
}
