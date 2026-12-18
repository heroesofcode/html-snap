//! One-call page snapshots: a full-page screenshot of an HTML file on a device.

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
	let manifest = std::env::var_os("CARGO_MANIFEST_DIR")
		.map(PathBuf::from)
		.or_else(|| std::env::current_dir().ok())
		.unwrap_or_default();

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
	let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
	let file = root.join(html_path);
	let file = file.canonicalize().unwrap_or(file);
	let base = snapshots
		.join(snapshot_subdir(&root, &file))
		.join(device.name());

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
