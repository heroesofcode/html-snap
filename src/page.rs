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

fn shared_browser() -> crate::Result<Arc<Browser>> {
	let mut slot = BROWSER.lock().unwrap_or_else(|e| e.into_inner());

	if let Some(browser) = slot.upgrade() {
		return Ok(browser);
	}

	let browser = Arc::new(Browser::launch()?);
	*slot = Arc::downgrade(&browser);

	Ok(browser)
}

/// Renders an HTML file in headless Chrome on `device`, takes a screenshot of
/// the whole page and compares it with the one stored in `snapshots/` next to
/// the test file, in a folder named after the HTML path: `site/index.html` on
/// mobile is `snapshots/site/index.html/mobile.png`.
///
/// Fails if anything on screen changed: text, color, font, spacing, size.
///
/// `html_path` is relative to the crate root (where `Cargo.toml` is).
///
/// ```no_run
/// use html_snap::{assert_page_snapshot, Device};
///
/// #[test]
/// fn home() {
///     assert_page_snapshot("site/index.html", Device::Desktop);
///     assert_page_snapshot("site/index.html", Device::Mobile);
/// }
/// ```
#[track_caller]
pub fn assert_page_snapshot(html_path: impl AsRef<Path>, device: Device) {
	let caller = std::panic::Location::caller();
	let manifest = manifest_dir();

	let file = manifest.join(html_path.as_ref());
	let file = file.canonicalize().unwrap_or(file);
	let manifest = manifest.canonicalize().unwrap_or(manifest);
	let dir = snapshot_dir_for(&manifest, caller.file()).join(snapshot_subdir(&manifest, &file));
	let name = device.name();

	let png = match render(&file, device) {
		Ok(png) => png,
		Err(e) => panic!("html-snap: could not render {}: {e}", file.display()),
	};

	let mode = UpdateMode::from_env();

	if let Err(msg) = crate::visual::check(&dir.join(name), &png, &VisualSettings::default(), mode) {
		panic!("{msg}");
	}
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
/// use html_snap::assert_html_snapshot;
///
/// #[test]
/// fn home() {
///     assert_html_snapshot("site/index.html");
/// }
/// ```
#[track_caller]
pub fn assert_html_snapshot(html_path: impl AsRef<Path>) {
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

	if !check.passed() {
		panic!("{}", msg.trim_start());
	}
}

/// What [`check_page`] found for one page.
#[derive(Debug)]
pub struct PageCheck {
	/// The text snapshot: the failure message if the page is new or changed.
	pub text: Result<(), String>,
	/// The screenshots taken, by device. None are taken when the text snapshot
	/// matched, unless updating.
	pub screenshots: Vec<(Device, Screenshot)>,
	/// Set when the browser could not be started (none was found): no
	/// screenshot was taken.
	pub browser_error: Option<crate::Error>,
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

/// Checks a page against its text snapshot and, when the page is new or
/// changed (or `mode` is [`UpdateMode::Always`]), takes its screenshots on
/// `devices` and compares them with `desktop.png` and `mobile.png` next to
/// `page.snap`, to see what changed. Used by [`assert_html_snapshot`] and
/// `cargo html-snap test`.
///
/// A page that did not change opens no browser. Pending screenshots of a change
/// since reverted are removed then, so a stale one is not accepted; others
/// pending (skipped in a review, or from [`assert_page_snapshot`]) are kept.
///
/// `html_path` is relative to `root`.
pub fn check_page(
	root: &Path,
	html_path: &Path,
	snapshots: &Path,
	devices: &[Device],
	mode: UpdateMode,
) -> PageCheck {
	let dir = crate::html::snapshot_dir(root, html_path, snapshots);
	// A pending text snapshot is removed when the page matches again: then the
	// screenshots taken with it are stale too.
	let text_was_pending = pending_path(&dir.join(crate::SNAP_FILE)).exists();

	let mut check = PageCheck {
		text: crate::check_html_snapshot(root, html_path, snapshots, mode),
		screenshots: Vec::new(),
		browser_error: None,
	};

	if check.text.is_ok() && mode != UpdateMode::Always {
		// A `.png.new` is never written with `No` (on CI), so with a reverted
		// change it is stale in any mode. A `.diff.png` is written with `No`
		// too, maybe by an `assert_page_snapshot` failing in this run: it is
		// only removed outside CI, where every failing screenshot writes its
		// `.png.new` as well. CI starts from a clean checkout anyway.
		if text_was_pending {
			remove_pending_screenshots(&dir, mode == UpdateMode::New);
		} else if mode == UpdateMode::New {
			remove_orphan_diffs(&dir);
		}

		return check;
	}

	if devices.is_empty() {
		return check;
	}

	let browser = match shared_browser() {
		Ok(browser) => browser,
		Err(e) => {
			check.browser_error = Some(e);

			return check;
		}
	};

	let file = root.join(html_path);

	for &device in devices {
		let png = file_url(&file)
			.and_then(|url| browser.open_on(&url, device))
			.and_then(|page| page.full_screenshot());

		let screenshot = match png {
			Err(e) => Screenshot::NotTaken(e),
			Ok(png) => match check_page_screenshot(root, html_path, snapshots, device, &png, mode) {
				Ok(()) => Screenshot::Matched,
				// With `Always` a changed screenshot is saved, so an error is a
				// real one.
				Err(msg) if mode == UpdateMode::Always => Screenshot::Failed(msg),
				Err(msg) => Screenshot::Changed(msg),
			},
		};

		check.screenshots.push((device, screenshot));
	}

	check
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
/// comparison: to put in a README or send to someone. Used by
/// `cargo html-snap png`.
pub fn screenshot(html_path: impl AsRef<Path>, device: Device) -> crate::Result<Vec<u8>> {
	render(html_path.as_ref(), device)
}

/// Compares a screenshot of a page (PNG bytes, from [`screenshot`]) with
/// `<snapshots>/<page>/<device>.png`, the folder that also holds the page's
/// text snapshot: `site/index.html` on mobile is
/// `<snapshots>/site/index.html/mobile.png`. Used by
/// `cargo html-snap test --screenshots`.
///
/// `html_path` is relative to `root`. Returns the failure message if the
/// screenshot is new or changed; what is written depends on `mode`, as for
/// [`assert_page_snapshot`].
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
}

fn render(file: &Path, device: Device) -> crate::Result<Vec<u8>> {
	let browser = shared_browser()?;
	let page = browser.open_on(&file_url(file)?, device)?;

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
		// Skipped in a review, or from `assert_page_snapshot`: no `page.snap.new`.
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

		// On CI it may be from an `assert_page_snapshot` failing in the same run.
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
		// `.diff.png` may be from an `assert_page_snapshot` in the same run.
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
