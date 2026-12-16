//! One-call page snapshots: DOM and screenshot of an HTML file on a device.

use std::path::Component;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::Weak;

use crate::Settings;
use crate::UpdateMode;
use crate::VisualSettings;
use crate::browser::Browser;
pub use crate::browser::Device;
use crate::normalize_html;
use crate::settings::snapshot_dir_for;
use crate::source::file_url;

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

/// Renders an HTML file in headless Chrome on `device` and checks two snapshots,
/// stored in `snapshots/` next to the test file:
///
/// - `<html path>/<device>.html.snap`: the DOM after JavaScript ran;
/// - `<html path>/<device>.png`: a screenshot of the whole page.
///
/// For example `site/index.html` on mobile gives
/// `snapshots/site/index.html/mobile.png`.
///
/// Fails on any change: markup, text, color, font, spacing, size.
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

	let (html, png) = match render(&file, device) {
		Ok(r) => r,
		Err(e) => panic!("html-snap: could not render {}: {e}", file.display()),
	};

	let normalized = match normalize_html(&html, &Settings::default()) {
		Ok(n) => n,
		Err(e) => panic!("html-snap: could not normalize HTML: {e}"),
	};
	let mode = UpdateMode::from_env();

	// Check both before failing, so both `.new` files get written.
	let dom = crate::dom::check(
		&dir.join(format!("{name}.{}", crate::dom::HTML_EXT)),
		caller.file(),
		&normalized,
		mode,
	);
	let visual = crate::visual::check(&dir.join(name), &png, &VisualSettings::default(), mode);

	let errors: Vec<String> = [dom, visual].into_iter().filter_map(Result::err).collect();
	if !errors.is_empty() {
		panic!("{}", errors.join("\n\n"));
	}
}

fn render(file: &Path, device: Device) -> crate::Result<(String, Vec<u8>)> {
	let browser = shared_browser()?;
	let page = browser.open_on(&file_url(file)?, device)?;
	Ok((page.html()?, page.full_screenshot()?))
}

/// Directory for a page's snapshots, mirroring its path so that two different
/// HTML files never share one: `<crate>/site/index.html` -> `site/index.html`.
/// Files outside the crate go under `_external/` with their absolute path.
fn snapshot_subdir(manifest: &Path, file: &Path) -> PathBuf {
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
}
