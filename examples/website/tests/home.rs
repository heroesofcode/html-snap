//! Snapshot tests for the home page in `site/index.html`.
//!
//! Each test opens the page in headless Chrome, takes a screenshot of the
//! whole page and compares it with `tests/snapshots/site/index.html/<device>.png`.
//! Change a color, a font, a text or the layout in `site/` and the test fails.

use html_snap::Device;
use html_snap::assert_page_snapshot;

#[test]
fn home_desktop() {
	assert_page_snapshot("site/index.html", Device::Desktop);
}

#[test]
fn home_mobile() {
	assert_page_snapshot("site/index.html", Device::Mobile);
}
