//! Rendering pages in headless Chrome (feature `browser`).
//!
//! Needs Chrome or Chromium installed (or `CHROME` pointing at the binary).
//!
//! ```no_run
//! use html_snap::browser::Browser;
//! use html_snap::{assert_html_snapshot, assert_visual_snapshot};
//!
//! let browser = Browser::launch().unwrap();
//! let page = browser.open("http://localhost:3000").unwrap();
//! assert_html_snapshot!("home", page.html().unwrap());
//! assert_visual_snapshot!("home", page.screenshot().unwrap());
//! ```

use std::sync::Arc;
use std::time::Duration;

use base64::Engine;
use headless_chrome::LaunchOptions;
use headless_chrome::Tab;
use headless_chrome::protocol::cdp::Emulation;
use headless_chrome::protocol::cdp::Page::CaptureScreenshot;
use headless_chrome::protocol::cdp::Page::CaptureScreenshotFormatOption;
use headless_chrome::protocol::cdp::Page::Viewport;

use crate::Error;
use crate::Result;

/// CSS injected in every page so screenshots are stable.
const STABILIZE_CSS: &str = "*, *::before, *::after { \
    animation: none !important; transition: none !important; caret-color: transparent !important; }";

/// The screen a page is rendered on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
	/// 1280x800 desktop browser.
	Desktop,
	/// 390x844 phone at 2x pixel density, with a mobile user agent and touch.
	Mobile,
}

impl Device {
	pub fn name(self) -> &'static str {
		match self {
			Self::Desktop => "desktop",
			Self::Mobile => "mobile",
		}
	}

	/// Width, height (CSS pixels) and pixel density.
	pub fn viewport(self) -> (u32, u32, f64) {
		match self {
			Self::Desktop => (1280, 800, 1.0),
			Self::Mobile => (390, 844, 2.0),
		}
	}

	fn user_agent(self) -> Option<&'static str> {
		match self {
			Self::Desktop => None,
			Self::Mobile => Some(
				"Mozilla/5.0 (Linux; Android 14; Pixel 8) AppleWebKit/537.36 \
				 (KHTML, like Gecko) Chrome/131.0.0.0 Mobile Safari/537.36",
			),
		}
	}
}

fn err(e: impl std::fmt::Display) -> Error {
	Error::Browser(e.to_string())
}

/// A headless Chrome instance. Launch once and reuse across pages.
pub struct Browser {
	inner: headless_chrome::Browser,
}

impl Browser {
	/// Launches Chrome with a 1280x720 viewport.
	pub fn launch() -> Result<Self> {
		Self::with_viewport(1280, 720)
	}

	pub fn with_viewport(width: u32, height: u32) -> Result<Self> {
		let options = LaunchOptions::default_builder()
			.window_size(Some((width, height)))
			.build()
			.map_err(err)?;
		let inner = headless_chrome::Browser::new(options).map_err(err)?;
		Ok(Self { inner })
	}

	/// Opens `url` in a new tab and waits for it to load.
	pub fn open(&self, url: &str) -> Result<Page> {
		let tab = self.inner.new_tab().map_err(err)?;
		Self::load(tab, url)
	}

	/// Opens `url` emulating `device` (viewport, pixel density, user agent, touch).
	pub fn open_on(&self, url: &str, device: Device) -> Result<Page> {
		let tab = self.inner.new_tab().map_err(err)?;
		let (width, height, scale) = device.viewport();
		let mobile = device == Device::Mobile;
		tab
			.call_method(Emulation::SetDeviceMetricsOverride {
				width,
				height,
				device_scale_factor: scale,
				mobile,
				scale: None,
				screen_width: None,
				screen_height: None,
				position_x: None,
				position_y: None,
				dont_set_visible_size: None,
				screen_orientation: None,
				viewport: None,
				display_feature: None,
				device_posture: None,
			})
			.map_err(err)?;
		if mobile {
			tab
				.call_method(Emulation::SetTouchEmulationEnabled {
					enabled: true,
					max_touch_points: Some(5),
				})
				.map_err(err)?;
		}
		if let Some(ua) = device.user_agent() {
			tab.set_user_agent(ua, None, None).map_err(err)?;
		}
		Self::load(tab, url)
	}

	fn load(tab: Arc<Tab>, url: &str) -> Result<Page> {
		tab.set_default_timeout(Duration::from_secs(30));
		tab.navigate_to(url).map_err(err)?;
		tab.wait_until_navigated().map_err(err)?;
		let page = Page { tab };
		page.stabilize()?;
		Ok(page)
	}
}

/// An open page.
pub struct Page {
	tab: Arc<Tab>,
}

impl Page {
	/// The rendered DOM (after JavaScript ran).
	pub fn html(&self) -> Result<String> {
		self.tab.get_content().map_err(err)
	}

	/// Outer HTML of the first element matching `selector`.
	pub fn element_html(&self, selector: &str) -> Result<String> {
		self
			.tab
			.wait_for_element(selector)
			.map_err(err)?
			.get_content()
			.map_err(err)
	}

	/// PNG screenshot of the viewport.
	pub fn screenshot(&self) -> Result<Vec<u8>> {
		self
			.tab
			.capture_screenshot(CaptureScreenshotFormatOption::Png, None, None, true)
			.map_err(err)
	}

	/// PNG screenshot of the whole page, including what is below the fold.
	pub fn full_screenshot(&self) -> Result<Vec<u8>> {
		let size = self
			.tab
			.evaluate(
				"JSON.stringify([document.documentElement.scrollWidth, \
				 document.documentElement.scrollHeight])",
				false,
			)
			.map_err(err)?
			.value
			.and_then(|v| v.as_str().map(str::to_owned))
			.ok_or_else(|| err("could not read the page size"))?;
		let (width, height) = size
			.trim_matches(|c| c == '[' || c == ']')
			.split_once(',')
			.and_then(|(w, h)| Some((w.parse::<f64>().ok()?, h.parse::<f64>().ok()?)))
			.ok_or_else(|| err(format!("unexpected page size {size}")))?;

		let data = self
			.tab
			.call_method(CaptureScreenshot {
				format: Some(CaptureScreenshotFormatOption::Png),
				quality: None,
				clip: Some(Viewport {
					x: 0.0,
					y: 0.0,
					width,
					height,
					scale: 1.0,
				}),
				from_surface: Some(true),
				capture_beyond_viewport: Some(true),
				optimize_for_speed: None,
			})
			.map_err(err)?
			.data;
		base64::prelude::BASE64_STANDARD.decode(data).map_err(err)
	}

	/// PNG screenshot of the first element matching `selector`.
	pub fn element_screenshot(&self, selector: &str) -> Result<Vec<u8>> {
		self
			.tab
			.wait_for_element(selector)
			.map_err(err)?
			.capture_screenshot(CaptureScreenshotFormatOption::Png)
			.map_err(err)
	}

	/// Waits until an element matching `selector` exists.
	pub fn wait_for(&self, selector: &str) -> Result<()> {
		self.tab.wait_for_element(selector).map(|_| ()).map_err(err)
	}

	/// Runs JavaScript in the page.
	pub fn eval(&self, js: &str) -> Result<()> {
		self.tab.evaluate(js, true).map(|_| ()).map_err(err)
	}

	/// The underlying `headless_chrome` tab, for anything not covered here.
	pub fn tab(&self) -> &Arc<Tab> {
		&self.tab
	}

	fn stabilize(&self) -> Result<()> {
		let js = format!(
			"(async () => {{ \
               const s = document.createElement('style'); \
               s.textContent = {css:?}; \
               document.head.appendChild(s); \
               if (document.fonts) await document.fonts.ready; \
             }})()",
			css = STABILIZE_CSS
		);
		self.eval(&js)
	}
}
