//! Snapshot test for the home page in `site/index.html`.
//!
//! The page is compared with `tests/snapshots/site/index.html/page.snap`. Change
//! a text, a color or the layout in `site/` and the test fails, with
//! screenshots of what changed.

use html_snap::assert_snapshot;

#[test]
fn home() {
	assert_snapshot("site/index.html");
}
