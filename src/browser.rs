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
use headless_chrome::protocol::cdp::Page::GetLayoutMetrics;
use headless_chrome::protocol::cdp::Page::Viewport;

use crate::Error;
use crate::Result;

/// CSS injected in every page so screenshots are stable.
/// Id of the style element html-snap injects, removed again from [`Page::html`].
const STABILIZE_ID: &str = "html-snap-stabilize";

/// Scrollbars are hidden: they differ between systems and take width from the page.
const STABILIZE_CSS: &str = "*, *::before, *::after { \
    animation: none !important; transition: none !important; caret-color: transparent !important; } \
    * { scrollbar-width: none !important; } ::-webkit-scrollbar { display: none !important; }";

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

fn metrics_override(
	width: u32,
	height: u32,
	scale: f64,
	mobile: bool,
) -> Emulation::SetDeviceMetricsOverride {
	Emulation::SetDeviceMetricsOverride {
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
	}
}

/// Client hints (`navigator.userAgentData`) matching the mobile user agent.
fn mobile_ua_metadata() -> Emulation::UserAgentMetadata {
	let brand = |brand: &str, version: &str| Emulation::UserAgentBrandVersion {
		brand: brand.to_string(),
		version: version.to_string(),
	};
	Emulation::UserAgentMetadata {
		brands: Some(vec![
			brand("Chromium", "131"),
			brand("Google Chrome", "131"),
			brand("Not_A Brand", "24"),
		]),
		full_version_list: None,
		full_version: None,
		platform: "Android".to_string(),
		platform_version: "14.0.0".to_string(),
		architecture: String::new(),
		model: "Pixel 8".to_string(),
		mobile: true,
		bitness: None,
		wow_64: None,
		form_factors: None,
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
			// Default is 30s: a browser kept between tests would be closed in between.
			.idle_browser_timeout(Duration::from_secs(600))
			.build()
			.map_err(err)?;
		let inner = headless_chrome::Browser::new(options).map_err(err)?;
		Ok(Self { inner })
	}

	/// Opens `url` in a new tab and waits for it to load.
	pub fn open(&self, url: &str) -> Result<Page> {
		// Wrapped right away so the tab is closed even if loading fails.
		let page = Page {
			tab: self.inner.new_tab().map_err(err)?,
			device: None,
		};
		page.load(url)?;
		Ok(page)
	}

	/// Opens `url` emulating `device` (viewport, pixel density, user agent, touch).
	pub fn open_on(&self, url: &str, device: Device) -> Result<Page> {
		let page = Page {
			tab: self.inner.new_tab().map_err(err)?,
			device: Some(device),
		};
		let tab = &page.tab;
		let (width, height, scale) = device.viewport();
		let mobile = device == Device::Mobile;
		tab
			.call_method(metrics_override(width, height, scale, mobile))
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
			tab
				.call_method(Emulation::SetUserAgentOverride {
					user_agent: ua.to_string(),
					accept_language: None,
					platform: Some("Linux armv8l".to_string()),
					user_agent_metadata: Some(mobile_ua_metadata()),
				})
				.map_err(err)?;
		}
		page.load(url)?;
		Ok(page)
	}
}

impl Page {
	fn load(&self, url: &str) -> Result<()> {
		let tab = &self.tab;
		tab.set_default_timeout(Duration::from_secs(30));
		tab.navigate_to(url).map_err(err)?;
		tab.wait_until_navigated().map_err(err)?;
		self.stabilize()
	}
}

/// An open page.
pub struct Page {
	tab: Arc<Tab>,
	device: Option<Device>,
}

impl Drop for Page {
	fn drop(&mut self) {
		let _ = self.tab.close(false);
	}
}

impl Page {
	/// The rendered DOM (after JavaScript ran).
	/// The style html-snap injects is left out.
	pub fn html(&self) -> Result<String> {
		let js = format!(
			"(() => {{ const root = document.documentElement.cloneNode(true); \
			 const own = root.querySelector('#{STABILIZE_ID}'); if (own) own.remove(); \
			 const dt = document.doctype ? '<!DOCTYPE ' + document.doctype.name + '>' : ''; \
			 return dt + root.outerHTML; }})()"
		);
		self
			.tab
			.evaluate(&js, false)
			.map_err(err)?
			.value
			.and_then(|v| v.as_str().map(str::to_owned))
			.ok_or_else(|| err("could not read the page HTML"))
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
	///
	/// When `body` (not the document) is the scrolling element, its content is
	/// only painted inside the viewport, so the viewport is grown to the content
	/// size for the capture and restored afterwards. For those pages, `vh`
	/// units, fixed elements and height media queries follow the larger size.
	pub fn full_screenshot(&self) -> Result<Vec<u8>> {
		// Same source as DevTools' "capture full size screenshot": the size of the
		// whole scrollable content, whichever element scrolls.
		let metrics = self.tab.call_method(GetLayoutMetrics(None)).map_err(err)?;
		let content = metrics.css_content_size;
		let (vw, vh) = (
			metrics.css_layout_viewport.client_width,
			metrics.css_layout_viewport.client_height,
		);
		// When `body` is the scrolling element (html with overflow: hidden), the
		// layout metrics only report the viewport: ask the page too.
		let (sw, sh) = self.scroll_size().unwrap_or((0.0, 0.0));
		let width = content.width.max(f64::from(vw)).max(sw);
		let height = content.height.max(f64::from(vh)).max(sh);

		// Content of a scrolling `body` is not painted outside the viewport: grow the
		// viewport to the content height for the capture, then restore it.
		// This lays the page out on a taller (or wider) viewport, so `vh` units,
		// fixed elements and height media queries follow the bigger size. It only
		// happens for such pages, and the result is the same on every run.
		let grow_x = sw > content.width.max(f64::from(vw)) + 1.0;
		let grow_y = sh > content.height.max(f64::from(vh)) + 1.0;
		let body_scrolls = grow_x || grow_y;
		if body_scrolls {
			let (dw, dh, scale, mobile) = match self.device {
				Some(d) => {
					let (w, h, scale) = d.viewport();
					(w, h, scale, d == Device::Mobile)
				}
				None => (vw, vh, 1.0, false),
			};
			let w = if grow_x { sw.ceil() as u32 } else { dw };
			let h = if grow_y { sh.ceil() as u32 } else { dh };
			self
				.tab
				.call_method(metrics_override(w, h, scale, mobile))
				.map_err(err)?;
		}
		let captured = self.capture(width, height);
		if body_scrolls {
			match self.device {
				Some(d) => {
					let (w, h, scale) = d.viewport();
					self
						.tab
						.call_method(metrics_override(w, h, scale, d == Device::Mobile))
						.map_err(err)?;
				}
				None => {
					self
						.tab
						.call_method(Emulation::ClearDeviceMetricsOverride(None))
						.map_err(err)?;
				}
			}
		}
		captured
	}

	fn capture(&self, width: f64, height: f64) -> Result<Vec<u8>> {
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

	/// Largest scroll size of `html` and `body`, in CSS pixels.
	fn scroll_size(&self) -> Option<(f64, f64)> {
		let value = self
			.tab
			.evaluate(
				"(() => { const d = document.documentElement, b = document.body || d; \
				 return Math.max(d.scrollWidth, b.scrollWidth) + ',' + \
				 Math.max(d.scrollHeight, b.scrollHeight); })()",
				false,
			)
			.ok()?
			.value?;
		let (w, h) = value.as_str()?.split_once(',')?;
		Some((w.parse().ok()?, h.parse().ok()?))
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
               s.id = '{STABILIZE_ID}'; \
               s.textContent = {css:?}; \
               document.head.appendChild(s); \
               if (document.fonts) await document.fonts.ready; \
             }})()",
			css = STABILIZE_CSS
		);
		self.eval(&js)
	}
}
