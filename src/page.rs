//! One-call page snapshots: a full-page screenshot of an HTML file on a device,
//! and the text snapshot of a page with screenshots of what changed.

use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::Weak;

use crate::browser::Browser;
pub use crate::browser::Device;
use crate::error::IoContext;
use crate::settings::UpdateMode;
use crate::settings::VisualSettings;
use crate::settings::snapshot_dir_for;
use crate::visual::DIFF_SUFFIX;
use crate::visual::PNG_EXT;
use crate::visual::pending_path;
use crate::visual::with_suffix;

/// Browser shared by the tests running at the same time. It is dropped (and
/// Chrome closed, its temporary profile removed) when the last one finishes,
/// since a value in a `static` is never dropped.
static BROWSER: Mutex<Weak<Browser>> = Mutex::new(Weak::new());

pub(crate) fn shared_browser() -> crate::Result<Arc<Browser>> {
	let mut slot = BROWSER.lock().unwrap_or_else(|e| e.into_inner());

	if let Some(browser) = slot.upgrade() {
		return Ok(browser);
	}

	let browser = Arc::new(Browser::launch()?);
	*slot = Arc::downgrade(&browser);

	Ok(browser)
}

/// Checks an HTML file against its text snapshot, `page.snap`, in `snapshots/`
/// next to the test file, as `cargo html-snap test` does. `site/index.html` is
/// `snapshots/site/index.html/page.snap`.
///
/// Fails if the page is new or changed: its markup, text, or local CSS and
/// JavaScript. Formatting is ignored.
///
/// When the page is new or changed, screenshots on desktop and mobile are taken
/// too, `desktop.png` and `mobile.png`, and a changed one gets a `.diff.png` to
/// see what changed on screen. They never fail the test: screenshots depend on
/// the system and its fonts, the text snapshot does not. Without a
/// Chromium-based browser, a warning is printed and only the text snapshot is checked.
///
/// `html_path` is relative to the crate root (where `Cargo.toml` is).
///
/// ```no_run
/// use html_snap::assert_snapshot;
///
/// #[test]
/// fn home() {
///     assert_snapshot("site/index.html");
/// }
/// ```
#[track_caller]
pub fn assert_snapshot(html_path: impl AsRef<Path>) {
	let caller = std::panic::Location::caller();
	let manifest = manifest_dir();
	let manifest = manifest.canonicalize().unwrap_or(manifest);
	let snapshots = snapshot_dir_for(&manifest, caller.file());

	let check = check_page(
		&manifest,
		html_path.as_ref(),
		&snapshots,
		&[Device::Desktop, Device::Mobile],
		UpdateMode::from_env(),
	);

	if let Some(msg) = failure(&check) {
		panic!("{msg}");
	}
}

/// Checks the scenarios of `html-snap.toml`, at the crate root, as
/// `cargo html-snap test` does, on desktop and mobile. Their snapshots are in
/// `snapshots/_scenario/` next to the test file: `tests/home.rs` and the
/// command share `tests/snapshots`.
///
/// Fails if a scenario is new or changed, if one of its steps cannot be done,
/// or if there is none. Needs a Chromium-based browser. With `url` in
/// `html-snap.toml`, the site must be running; otherwise the files of the
/// crate are served while the scenarios run.
///
/// ```no_run
/// use html_snap::assert_scenarios;
///
/// #[test]
/// fn scenarios() {
///     assert_scenarios();
/// }
/// ```
#[track_caller]
pub fn assert_scenarios() {
	let caller = std::panic::Location::caller();
	let manifest = manifest_dir();
	let manifest = manifest.canonicalize().unwrap_or(manifest);
	let snapshots = snapshot_dir_for(&manifest, caller.file());

	let checks = crate::project::check_scenarios(
		&manifest,
		&snapshots,
		&[Device::Desktop, Device::Mobile],
		UpdateMode::from_env(),
	)
	.unwrap_or_else(|e| panic!("html-snap: {e:#}"));

	let failed: Vec<_> = checks
		.iter()
		.filter_map(|(name, check)| Some(format!("scenario {name}:\n{}", failure(check)?)))
		.collect();

	if !failed.is_empty() {
		panic!("{}", failed.join("\n\n"));
	}
}

/// Why a check failed, if it did. Prints what was skipped.
fn failure(check: &PageCheck) -> Option<String> {
	if let Some(e) = &check.browser_error {
		eprintln!("html-snap: screenshots skipped: {e}");
	}

	let mut msg = check.text.clone().err().unwrap_or_default();

	for (device, screenshot) in &check.screenshots {
		match screenshot {
			Screenshot::Matched => {}
			Screenshot::Changed(m) | Screenshot::Failed(m) => {
				msg.push_str(&format!("\n\n{m}"));
			}
			Screenshot::NotTaken(e) => {
				eprintln!("html-snap: no {} screenshot: {e}", device.name());
			}
		}
	}

	(!check.passed()).then(|| msg.trim_start().to_string())
}

/// What [`check_page`] found for one page.
#[derive(Debug)]
pub struct PageCheck {
	/// Failures from the text snapshots or from running the scenario.
	pub text: Result<(), String>,
	/// The screenshots taken, by device. Scenarios may include several
	/// screenshots per device, one per checkpoint and one at the end.
	pub screenshots: Vec<(Device, Screenshot)>,
	/// Set when the browser could not be started (none was found): no
	/// screenshot was taken.
	pub browser_error: Option<crate::Error>,
	/// What is new or changed in each snapshot, for the HTML report. Not part
	/// of the API: it may change in any version.
	#[doc(hidden)]
	pub changes: Vec<SnapshotChange>,
}

/// What is new or changed in the page, or in one checkpoint of a scenario.
#[doc(hidden)]
#[derive(Debug)]
pub struct SnapshotChange {
	/// `None` for the page itself, or the end of the scenario.
	pub checkpoint: Option<String>,
	/// The failure of the text snapshot, with its diff.
	pub text: Option<String>,
	pub screenshots: Vec<ScreenshotChange>,
}

#[doc(hidden)]
#[derive(Debug)]
pub struct ScreenshotChange {
	pub device: Device,
	pub message: String,
	pub image: Option<ChangeImage>,
}

#[doc(hidden)]
#[derive(Debug)]
pub enum ChangeImage {
	/// The `.diff.png` of a changed screenshot.
	Diff(PathBuf),
	/// The PNG of a screenshot with nothing to compare it with.
	New(Vec<u8>),
}

impl PageCheck {
	/// Whether the page passes: its text snapshot matched (or was saved) and,
	/// when updating, every screenshot was saved. A changed screenshot does not
	/// fail.
	pub fn passed(&self) -> bool {
		self.text.is_ok()
			&& !self
				.screenshots
				.iter()
				.any(|(_, s)| matches!(s, Screenshot::Failed(_)))
	}
}

/// One screenshot of a [`PageCheck`].
#[derive(Debug)]
pub enum Screenshot {
	/// Same as the stored one, or saved.
	Matched,
	/// New or changed: the message says where, and where the diff image is.
	/// Does not fail.
	Changed(String),
	/// Could not be saved, when updating: the stored image could not be read
	/// or written. Fails.
	Failed(String),
	/// Could not be taken.
	NotTaken(crate::Error),
}

impl PageCheck {
	/// Compares the screenshots taken of one snapshot with the ones in `dir`.
	/// `text` is the failure of its text snapshot, if any.
	pub(crate) fn add_snapshot(
		&mut self,
		dir: &Path,
		checkpoint: Option<String>,
		text: Option<String>,
		shots: Vec<(Device, crate::Result<Vec<u8>>)>,
		mode: UpdateMode,
	) {
		let mut changes = Vec::new();

		for (device, png) in shots {
			let (screenshot, change) = compare_screenshot(dir, device, png, mode);
			self.screenshots.push((device, screenshot));
			changes.extend(change);
		}

		if text.is_some() || !changes.is_empty() {
			self.changes.push(SnapshotChange {
				checkpoint,
				text,
				screenshots: changes,
			});
		}
	}
}

/// The outcome of taking a screenshot and comparing it with the one in `dir`.
fn compare_screenshot(
	dir: &Path,
	device: Device,
	png: crate::Result<Vec<u8>>,
	mode: UpdateMode,
) -> (Screenshot, Option<ScreenshotChange>) {
	let change = |message, image| {
		Some(ScreenshotChange {
			device,
			message,
			image,
		})
	};

	let png = match png {
		Ok(png) => png,
		Err(e) => {
			let message = e.to_string();

			return (Screenshot::NotTaken(e), change(message, None));
		}
	};

	let base = dir.join(device.name());

	match crate::visual::check(&base, &png, &VisualSettings::default(), mode) {
		Ok(()) => (Screenshot::Matched, None),
		Err(mismatch) => {
			let image = match mismatch.diff_image {
				Some(path) => Some(ChangeImage::Diff(path)),
				None if mismatch.is_new => Some(ChangeImage::New(png)),
				// An error: the message says what went wrong.
				None => None,
			};

			let message = mismatch.message;
			// With `Always` a changed screenshot is saved, so an error is a
			// real one.
			let screenshot = if mode == UpdateMode::Always {
				Screenshot::Failed(message.clone())
			} else {
				Screenshot::Changed(message.clone())
			};

			(screenshot, change(message, image))
		}
	}
}

/// Checks a page against its text snapshot and, when the page is new or
/// changed (or `mode` is [`UpdateMode::Always`]), takes its screenshots on
/// `devices` and compares them with `desktop.png` and `mobile.png` next to
/// `page.snap`, to see what changed. Used by [`assert_snapshot`] and
/// `cargo html-snap test`.
///
/// A page that did not change opens no browser. Pending screenshots of a change
/// since reverted are removed then, so a stale one is not accepted; others
/// pending (skipped in a review) are kept.
///
/// `html_path` is relative to `root`. With `date` in the `html-snap.toml` of
/// `root`, that is the time in the screenshots.
pub fn check_page(
	root: &Path,
	html_path: &Path,
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
) -> PageCheck {
	check_page_with_screenshots(root, html_path, snapshots, devices, mode, false)
}

/// Like [`check_page`], with the option to take screenshots even when the
/// text snapshot matches.
pub fn check_page_with_screenshots(
	root: &Path,
	html_path: &Path,
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
	always_capture: bool,
) -> PageCheck {
	let dir = crate::html::snapshot_dir(root, html_path, snapshots);
	// A pending text snapshot is removed when the page matches again: then the
	// screenshots taken with it are stale too.
	let text_was_pending = crate::html::is_pending(&dir);

	let mut check = PageCheck {
		text: crate::check_html_snapshot(root, html_path, snapshots, mode),
		screenshots: Vec::new(),
		browser_error: None,
		changes: Vec::new(),
	};

	let text = check.text.clone().err();

	if check.text.is_ok() && mode != UpdateMode::Always {
		remove_stale(&dir, text_was_pending, mode);

		if !always_capture {
			return check;
		}
	}

	if devices.is_empty() {
		check.add_snapshot(&dir, None, text, Vec::new(), mode);

		return check;
	}

	let browser = match shared_browser() {
		Ok(browser) => browser,
		Err(e) => {
			check.browser_error = Some(e);
			check.add_snapshot(&dir, None, text, Vec::new(), mode);

			return check;
		}
	};

	let file = root.join(html_path);
	let date = crate::project::Config::read(root)
		.and_then(|config| config.date())
		.map_err(|e| format!("{e:#}"));

	let shots = devices
		.iter()
		.map(|&device| {
			let png = date
				.clone()
				.map_err(crate::Error::Browser)
				.and_then(|date| browser.open_on(&file_url(&file)?, device, date))
				.and_then(|page| page.full_screenshot());

			(device, png)
		})
		.collect();
	check.add_snapshot(&dir, None, text, shots, mode);

	check
}

/// Removes what is left in `dir` from changes since reverted, once the text
/// snapshot matches. `text_was_pending`: it had a `page.snap.new` before.
pub(crate) fn remove_stale(dir: &Path, text_was_pending: bool, mode: UpdateMode) {
	// A `.png.new` is never written with `No` (on CI), so with a reverted
	// change it is stale in any mode. A `.diff.png` is written with `No`
	// too, maybe by a `check_page_screenshot` failing in this run: it is
	// only removed outside CI, where every failing screenshot writes its
	// `.png.new` as well. CI starts from a clean checkout anyway.
	if text_was_pending {
		remove_pending_screenshots(dir, mode == UpdateMode::New);
	} else if mode == UpdateMode::New {
		remove_orphan_diffs(dir);
	}
}

/// Removes the pending screenshots in `dir`: `.png.new` files, and with
/// `diffs` the `.diff.png` files.
fn remove_pending_screenshots(dir: &Path, diffs: bool) {
	for device in [Device::Desktop, Device::Mobile] {
		let base = dir.join(device.name());
		let _ = std::fs::remove_file(pending_path(&with_suffix(&base, PNG_EXT)));

		if diffs {
			let _ = std::fs::remove_file(with_suffix(&base, DIFF_SUFFIX));
		}
	}
}

/// Removes `.diff.png` files with no `.png.new` next to them: those are written
/// with `CI` set, where no pending screenshot is. Outside CI every failing
/// screenshot writes its `.png.new` too, so one alone is stale.
fn remove_orphan_diffs(dir: &Path) {
	for device in [Device::Desktop, Device::Mobile] {
		let base = dir.join(device.name());

		if !pending_path(&with_suffix(&base, PNG_EXT)).exists() {
			let _ = std::fs::remove_file(with_suffix(&base, DIFF_SUFFIX));
		}
	}
}

/// The crate root when run by cargo, else the current folder.
fn manifest_dir() -> PathBuf {
	std::env::var_os("CARGO_MANIFEST_DIR")
		.map(PathBuf::from)
		.or_else(|| std::env::current_dir().ok())
		.unwrap_or_default()
}

/// Full-page screenshot (PNG bytes) of an HTML file on `device`, with no
/// comparison: to put in a README or send to someone.
pub fn screenshot(html_path: impl AsRef<Path>, device: Device) -> crate::Result<Vec<u8>> {
	render(html_path.as_ref(), device)
}

/// Compares a screenshot of a page (PNG bytes, from [`screenshot`]) with
/// `<snapshots>/<page>/<device>.png`, the folder that also holds the page's
/// text snapshot: `site/index.html` on mobile is
/// `<snapshots>/site/index.html/mobile.png`.
///
/// `html_path` is relative to `root`. Returns the failure message if the
/// screenshot is new or changed; what is written depends on `mode`.
pub fn check_page_screenshot(
	root: &Path,
	html_path: &Path,
	snapshots: &Path,
	device: Device,
	png: &[u8],
	mode: UpdateMode,
) -> Result<(), String> {
	let base = crate::html::snapshot_dir(root, html_path, snapshots).join(device.name());

	crate::visual::check(&base, png, &VisualSettings::default(), mode)
		.map_err(|mismatch| mismatch.message)
}

fn render(file: &Path, device: Device) -> crate::Result<Vec<u8>> {
	let browser = shared_browser()?;
	let page = browser.open_on(&file_url(file)?, device, None)?;

	page.full_screenshot()
}

/// `file://` URL for a local file. Works with Unix and Windows paths; special
/// characters are percent-encoded.
fn file_url(path: &Path) -> crate::Result<String> {
	let abs = path.canonicalize().at(path)?;

	Ok(path_to_file_url(&abs.to_string_lossy()))
}

/// Directory for a page's snapshots, mirroring its path so that two different
/// HTML files never share one: `<crate>/site/index.html` -> `site/index.html`.
/// Files outside the crate go under `_external/` with their absolute path.
pub(crate) fn snapshot_subdir(manifest: &Path, file: &Path) -> PathBuf {
	let (base, rel) = match file.strip_prefix(manifest) {
		Ok(rel) => (PathBuf::new(), rel),
		Err(_) => (PathBuf::from("_external"), file),
	};

	let mut out = base;

	// Kept for the pages served at a URL and the scenarios.
	if let Some(Component::Normal(first)) = rel.components().next()
		&& [crate::url::URL_DIR, crate::url::SCENARIO_DIR]
			.iter()
			.any(|dir| first.eq_ignore_ascii_case(dir))
	{
		out.push("_html");
	}

	for component in rel.components() {
		match component {
			Component::Normal(part) => out.push(part),
			Component::ParentDir => out.push("_parent"),
			Component::Prefix(prefix) => out.push(
				prefix
					.as_os_str()
					.to_string_lossy()
					.replace([':', '\\', '?'], ""),
			),
			Component::RootDir | Component::CurDir => {}
		}
	}

	out
}

/// Converts an absolute path string to a `file://` URL.
fn path_to_file_url(path: &str) -> String {
	// Windows `canonicalize` returns verbatim paths: `\\?\C:\dir`, `\\?\UNC\server\share`.
	let path = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
		format!(r"\\{unc}")
	} else {
		path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
	};

	let path = path.replace('\\', "/");

	let path = if let Some(unc) = path.strip_prefix("//") {
		// UNC share: the server becomes the URL host.
		format!("//{unc}")
	} else if path.as_bytes().get(1) == Some(&b':') {
		// Drive letter: `C:/dir` -> `/C:/dir`.
		format!("///{path}")
	} else {
		format!("//{path}")
	};

	format!("file:{}", percent_encode(&path))
}

fn percent_encode(s: &str) -> String {
	let mut out = String::with_capacity(s.len());

	for b in s.bytes() {
		match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
				out.push(b as char)
			}
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}

	out
}

#[cfg(test)]
mod tests {
	use super::*;

	/// A project with `index.html`, and the folder of its snapshots.
	fn project(html: &str) -> (tempfile::TempDir, PathBuf) {
		let root = tempfile::tempdir().unwrap();
		std::fs::write(root.path().join("index.html"), html).unwrap();
		let root_path = root.path().canonicalize().unwrap();
		let dir = root_path.join("snaps/index.html");

		(root, dir)
	}

	fn check(root: &Path, mode: UpdateMode) -> PageCheck {
		check_page(
			root,
			Path::new("index.html"),
			&root.join("snaps"),
			&[],
			mode,
		)
	}

	fn touch(dir: &Path, names: &[&str]) {
		for name in names {
			std::fs::write(dir.join(name), b"png").unwrap();
		}
	}

	fn exists(dir: &Path, name: &str) -> bool {
		dir.join(name).exists()
	}

	#[test]
	fn text_snapshot_decides() {
		let (root, _) = project("<p>a</p>");
		let root = root.path();

		let new = check(root, UpdateMode::New);
		assert!(!new.passed());
		assert!(new.screenshots.is_empty() && new.browser_error.is_none());

		assert!(check(root, UpdateMode::Always).passed());
		assert!(check(root, UpdateMode::New).passed());

		std::fs::write(root.join("index.html"), "<p>b</p>").unwrap();
		assert!(!check(root, UpdateMode::No).passed());
	}

	#[test]
	fn only_a_screenshot_with_no_baseline_is_new() {
		let dir = tempfile::tempdir().unwrap();
		let mut png = std::io::Cursor::new(Vec::new());
		image::RgbaImage::new(2, 2)
			.write_to(&mut png, image::ImageFormat::Png)
			.unwrap();
		let compare = || {
			let png = Ok(png.get_ref().clone());
			let (_, change) = compare_screenshot(dir.path(), Device::Desktop, png, UpdateMode::No);

			change.unwrap()
		};

		assert!(matches!(compare().image, Some(ChangeImage::New(_))));

		touch(dir.path(), &["desktop.png"]);
		let change = compare();
		assert!(change.image.is_none());
		assert!(
			change.message.contains("could not read"),
			"{}",
			change.message
		);
	}

	#[test]
	fn reverted_change_removes_its_screenshots() {
		let (root, dir) = project("<p>a</p>");
		let root = root.path();
		check(root, UpdateMode::Always);

		std::fs::write(root.join("index.html"), "<p>b</p>").unwrap();
		check(root, UpdateMode::New);
		assert!(exists(&dir, "page.snap.new"));
		touch(
			&dir,
			&["desktop.png.new", "desktop.diff.png", "mobile.png.new"],
		);

		std::fs::write(root.join("index.html"), "<p>a</p>").unwrap();
		assert!(check(root, UpdateMode::New).passed());
		for name in [
			"page.snap.new",
			"desktop.png.new",
			"desktop.diff.png",
			"mobile.png.new",
		] {
			assert!(!exists(&dir, name), "{name}");
		}
	}

	#[test]
	fn other_pending_screenshots_are_kept() {
		// Skipped in a review, or from `check_page_screenshot`: no `page.snap.new`.
		let (root, dir) = project("<p>a</p>");
		let root = root.path();
		check(root, UpdateMode::Always);
		touch(&dir, &["desktop.png.new", "desktop.diff.png"]);

		assert!(check(root, UpdateMode::New).passed());
		assert!(exists(&dir, "desktop.png.new"));
		assert!(exists(&dir, "desktop.diff.png"));
	}

	#[test]
	fn diff_images_left_by_ci_are_removed_outside_ci() {
		let (root, dir) = project("<p>a</p>");
		let root = root.path();
		check(root, UpdateMode::Always);
		touch(&dir, &["mobile.diff.png"]);

		// On CI it may be from a `check_page_screenshot` failing in the same run.
		assert!(check(root, UpdateMode::No).passed());
		assert!(exists(&dir, "mobile.diff.png"));

		assert!(check(root, UpdateMode::New).passed());
		assert!(!exists(&dir, "mobile.diff.png"));
	}

	#[test]
	fn reverted_change_on_ci_removes_pending_screenshots_only() {
		let (root, dir) = project("<p>a</p>");
		let root = root.path();
		check(root, UpdateMode::Always);
		std::fs::write(root.join("index.html"), "<p>b</p>").unwrap();
		check(root, UpdateMode::New);
		touch(&dir, &["desktop.png.new", "desktop.diff.png"]);

		// `page.snap.new` goes, and the `.png.new` taken with it; the
		// `.diff.png` may be from a `check_page_screenshot` in the same run.
		std::fs::write(root.join("index.html"), "<p>a</p>").unwrap();
		assert!(check(root, UpdateMode::No).passed());
		assert!(!exists(&dir, "page.snap.new"));
		assert!(!exists(&dir, "desktop.png.new"));
		assert!(exists(&dir, "desktop.diff.png"));

		// Outside CI, it is left alone with no `.png.new`: stale.
		assert!(check(root, UpdateMode::New).passed());
		assert!(!exists(&dir, "desktop.diff.png"));
	}

	#[test]
	fn subdir_mirrors_path() {
		let m = Path::new("/repo");
		assert_eq!(
			snapshot_subdir(m, Path::new("/repo/index.html")),
			Path::new("index.html")
		);
		assert_eq!(
			snapshot_subdir(m, Path::new("/repo/site/blog/index.html")),
			Path::new("site/blog/index.html")
		);
	}

	#[test]
	fn different_paths_never_collide() {
		let m = Path::new("/repo");
		let names = [
			"/repo/site/index.html",
			"/repo/site_index.html",
			"/repo/foo.bar.html",
			"/repo/foo/bar.html",
		]
		.map(|p| snapshot_subdir(m, Path::new(p)));

		for (i, a) in names.iter().enumerate() {
			for b in &names[i + 1..] {
				assert_ne!(a, b);
			}
		}
	}

	#[test]
	fn files_outside_the_crate() {
		assert_eq!(
			snapshot_subdir(Path::new("/repo"), Path::new("/other/page.html")),
			Path::new("_external/other/page.html")
		);
	}

	#[test]
	fn url_folder_is_not_shared() {
		assert_eq!(
			snapshot_subdir(Path::new("/repo"), Path::new("/repo/_url/login.html")),
			Path::new("_html/_url/login.html")
		);
		assert_eq!(
			snapshot_subdir(Path::new("/repo"), Path::new("/repo/_scenario/a.html")),
			Path::new("_html/_scenario/a.html")
		);
	}

	#[test]
	fn unix_paths() {
		assert_eq!(
			path_to_file_url("/home/me/site/index.html"),
			"file:///home/me/site/index.html"
		);
		assert_eq!(
			path_to_file_url("/tmp/my site/ção.html"),
			"file:///tmp/my%20site/%C3%A7%C3%A3o.html"
		);
	}

	#[test]
	fn windows_paths() {
		assert_eq!(
			path_to_file_url(r"\\?\C:\Users\me\index.html"),
			"file:///C:/Users/me/index.html"
		);
		assert_eq!(
			path_to_file_url(r"C:\My Site\a.html"),
			"file:///C:/My%20Site/a.html"
		);
		assert_eq!(
			path_to_file_url(r"\\?\UNC\server\share\a.html"),
			"file://server/share/a.html"
		);
	}

	#[test]
	fn file_url_resolves_relative_paths() {
		let url = file_url(Path::new("tests/fixtures/counter.html")).unwrap();
		assert!(
			url.starts_with("file://") && url.ends_with("/tests/fixtures/counter.html"),
			"{url}"
		);
	}
}
