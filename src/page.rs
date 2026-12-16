//! One-call page snapshots: DOM and screenshot of an HTML file on a device.

use std::path::Path;
use std::path::PathBuf;
use std::sync::OnceLock;

use crate::Settings;
use crate::UpdateMode;
use crate::VisualSettings;
use crate::browser::Browser;
pub use crate::browser::Device;
use crate::normalize_html;
use crate::settings::snapshot_dir_for;
use crate::source::file_url;

/// One browser per test binary, shared by all tests.
static BROWSER: OnceLock<Result<Browser, String>> = OnceLock::new();

/// Renders an HTML file in headless Chrome on `device` and checks two snapshots,
/// stored in `snapshots/` next to the test file:
///
/// - `<file>_<device>.html.snap`: the DOM after JavaScript ran;
/// - `<file>_<device>.png`: a screenshot of the whole page.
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

	let html_path = html_path.as_ref();
	let file = manifest.join(html_path);
	let name = format!("{}_{}", snapshot_stem(html_path), device.name());
	let dir = snapshot_dir_for(&manifest, caller.file());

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
	let visual = crate::visual::check(&dir.join(&name), &png, &VisualSettings::default(), mode);

	let errors: Vec<String> = [dom, visual].into_iter().filter_map(Result::err).collect();
	if !errors.is_empty() {
		panic!("{}", errors.join("\n\n"));
	}
}

fn render(file: &Path, device: Device) -> crate::Result<(String, Vec<u8>)> {
	let browser = BROWSER
		.get_or_init(|| Browser::launch().map_err(|e| e.to_string()))
		.as_ref()
		.map_err(|e| crate::Error::Browser(e.clone()))?;
	let page = browser.open_on(&file_url(file)?, device)?;
	Ok((page.html()?, page.full_screenshot()?))
}

/// `site/blog/index.html` -> `site_blog_index`.
fn snapshot_stem(path: &Path) -> String {
	let without_ext = path.with_extension("");
	without_ext
		.to_string_lossy()
		.chars()
		.map(|c| {
			if c.is_ascii_alphanumeric() || c == '-' {
				c
			} else {
				'_'
			}
		})
		.collect::<String>()
		.trim_matches('_')
		.to_string()
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn stem_from_path() {
		assert_eq!(snapshot_stem(Path::new("index.html")), "index");
		assert_eq!(
			snapshot_stem(Path::new("site/blog/index.html")),
			"site_blog_index"
		);
		assert_eq!(snapshot_stem(Path::new("./my page.html")), "my_page");
	}
}
