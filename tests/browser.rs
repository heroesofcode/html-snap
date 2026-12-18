//! Needs Chrome. Run with `mise test-browser`.

use html_snap::Device;
use html_snap::assert_html_snapshot;
use html_snap::assert_page_snapshot;

#[test]
#[ignore = "needs Chrome"]
fn counter_desktop() {
	assert_page_snapshot("tests/fixtures/counter.html", Device::Desktop);
}

#[test]
#[ignore = "needs Chrome"]
fn counter_mobile() {
	assert_page_snapshot("tests/fixtures/counter.html", Device::Mobile);
}

#[test]
#[ignore = "needs Chrome"]
fn counter_html() {
	assert_html_snapshot("tests/fixtures/counter.html");
}
