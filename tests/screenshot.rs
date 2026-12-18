//! Finds a browser and renders a page, on any system: the pixels are not
//! compared, since they depend on the system and its fonts. Needs a
//! Chromium-based browser. Run with `mise test-screenshot`.

use html_snap::Device;
use html_snap::screenshot;

#[test]
#[ignore = "needs a browser"]
fn renders_a_png_of_the_device_size() {
	for (device, width, height) in [(Device::Desktop, 1280, 800), (Device::Mobile, 780, 1688)] {
		let png = screenshot("tests/fixtures/counter.html", device).unwrap();
		let image = image::load_from_memory_with_format(&png, image::ImageFormat::Png).unwrap();

		assert_eq!(image.width(), width, "{device:?}");
		assert!(image.height() >= height, "{device:?}: {}", image.height());
	}
}
