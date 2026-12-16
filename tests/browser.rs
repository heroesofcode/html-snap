//! Needs Chrome. Run with `cargo test --features browser -- --ignored`.
#![cfg(feature = "browser")]

use html_snap::VisualSettings;
use html_snap::assert_html_snapshot;
use html_snap::assert_visual_snapshot;
use html_snap::browser::Browser;
use html_snap::source::file_url;

#[test]
#[ignore = "needs Chrome"]
fn renders_page_with_javascript() {
	let browser = Browser::with_viewport(800, 600).unwrap();
	let url = file_url("tests/fixtures/counter.html").unwrap();
	let page = browser.open(&url).unwrap();
	page.wait_for("#count[data-ready]").unwrap();

	assert_html_snapshot!("counter_dom", page.element_html("main").unwrap());
	assert_visual_snapshot!(
		"counter",
		page.screenshot().unwrap(),
		// Font rendering differs slightly across machines.
		&VisualSettings::new().max_diff_ratio(0.001)
	);
}
