//! Needs a Chromium-based browser. Run with `mise test-browser`.

use std::path::Path;

use html_snap::Device;
use html_snap::UpdateMode;
use html_snap::assert_snapshot;
use html_snap::check_page_screenshot;
use html_snap::screenshot;

const PAGE: &str = "tests/fixtures/counter.html";

/// Compares the pixels with the stored screenshots, taken on macOS.
#[track_caller]
fn check_pixels(device: Device) {
	let png = screenshot(PAGE, device).unwrap();
	let snapshots = Path::new("tests/snapshots");
	let mode = UpdateMode::from_env();

	if let Err(msg) = check_page_screenshot(
		Path::new("."),
		Path::new(PAGE),
		snapshots,
		device,
		&png,
		mode,
	) {
		panic!("{msg}");
	}
}

#[test]
#[ignore = "needs a browser"]
fn counter_desktop() {
	check_pixels(Device::Desktop);
}

#[test]
#[ignore = "needs a browser"]
fn counter_mobile() {
	check_pixels(Device::Mobile);
}

#[test]
#[ignore = "needs a browser"]
fn counter_snapshot() {
	assert_snapshot(PAGE);
}
