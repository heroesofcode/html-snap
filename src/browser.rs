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

/// See [`Page::expand_scrollers`].
const EXPAND_SCROLLERS_JS: &str = r#"(() => {
  const scrolls = v => v === 'auto' || v === 'scroll' || v === 'overlay';
  const parentOf = el => el.parentElement || el.getRootNode().host || null;
  const all = [];
  const walk = root => {
    for (const el of root.querySelectorAll('*')) {
      all.push(el);
      if (el.shadowRoot) walk(el.shadowRoot);
    }
  };
  walk(document);

  const need = new Map();
  const mark = (el, x, y, own) => {
    const n = need.get(el) || { x: false, y: false, ownY: false };
    n.x = n.x || x;
    n.y = n.y || y;
    n.ownY = n.ownY || (own && y);
    need.set(el, n);
  };
  for (const el of all) {
    if (el === document.documentElement || el === document.scrollingElement) continue;
    const s = getComputedStyle(el);
    const x = scrolls(s.overflowX) && el.scrollWidth > el.clientWidth;
    const y = scrolls(s.overflowY) && el.scrollHeight > el.clientHeight;
    if (!x && !y) continue;
    mark(el, x, y, true);
    for (let p = parentOf(el); p; p = parentOf(p)) mark(p, x, y, false);
  }

  const saved = [];
  for (const [el, n] of need) {
    const s = getComputedStyle(el);
    // An axis that clipped keeps clipping: `hidden` becomes `clip`, because
    // `visible` next to `hidden` would compute to `auto`. Any other axis
    // (`visible`, `auto`, `scroll`) becomes `visible`, so the page (html and
    // body included) still scrolls and is measured in full.
    const clips = v => v === 'hidden' || v === 'clip';
    const ox = n.x || !clips(s.overflowX) ? 'visible' : 'clip';
    const oy = n.y || !clips(s.overflowY) ? 'visible' : 'clip';
    saved.push([el, el.getAttribute('style'), el.scrollLeft, el.scrollTop]);
    el.style.setProperty('overflow-x', ox, 'important');
    el.style.setProperty('overflow-y', oy, 'important');
    if (n.ownY) {
      el.style.setProperty('height', 'auto', 'important');
      el.style.setProperty('max-height', 'none', 'important');
    }
  }
  window.__htmlSnapSaved = saved;
  return saved.length;
})()"#;

const RESTORE_SCROLLERS_JS: &str = r#"(() => {
  const saved = window.__htmlSnapSaved || [];
  for (const [el, style] of saved) {
    if (style === null) el.removeAttribute('style');
    else el.setAttribute('style', style);
  }
  // `instant`: with `scroll-behavior: smooth` a plain assignment would animate.
  for (const [el, , left, top] of saved) {
    el.scrollTo({ left, top, behavior: 'instant' });
  }
  delete window.__htmlSnapSaved;
})()"#;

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
		};
		page.load(url)?;
		Ok(page)
	}

	/// Opens `url` emulating `device` (viewport, pixel density, user agent, touch).
	pub fn open_on(&self, url: &str, device: Device) -> Result<Page> {
		let page = Page {
			tab: self.inner.new_tab().map_err(err)?,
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
	/// Content that scrolls inside an element (`body`, a `div`, a web component)
	/// is captured too: those elements are expanded on the axis that scrolls for
	/// the capture and restored afterwards, so the layout around them can differ
	/// from what the device shows. Content clipped with `overflow: hidden` stays
	/// hidden.
	pub fn full_screenshot(&self) -> Result<Vec<u8>> {
		let expanded = self.expand_scrollers()?;
		let shot = self.content_size().and_then(|(w, h)| self.capture(w, h));
		if expanded {
			let restored = self.eval(RESTORE_SCROLLERS_JS);
			// Report the capture error first; a failed restore only matters after.
			let png = shot?;
			restored?;
			return Ok(png);
		}
		shot
	}

	/// Content scrolled inside an element (`body`, a `div`, also inside shadow
	/// roots) is only painted within that element. Each element that really
	/// scrolls (`overflow: auto` or `scroll`, with more content than fits) is
	/// opened on the axis that scrolls, and its ancestors stop clipping that axis,
	/// so its whole content is laid out in the page. The other axis keeps
	/// clipping if it did (`hidden` becomes the equivalent `clip`). Styles and
	/// scroll offsets are saved and put back by [`RESTORE_SCROLLERS_JS`].
	/// Returns whether anything was changed.
	fn expand_scrollers(&self) -> Result<bool> {
		let n = self
			.tab
			.evaluate(EXPAND_SCROLLERS_JS, false)
			.map_err(err)?
			.value
			.and_then(|v| v.as_u64())
			.unwrap_or(0);
		Ok(n > 0)
	}

	/// Size of the whole document (same source as DevTools' "capture full size
	/// screenshot"), at least the viewport.
	fn content_size(&self) -> Result<(f64, f64)> {
		let metrics = self.tab.call_method(GetLayoutMetrics(None)).map_err(err)?;
		let content = metrics.css_content_size;
		let (vw, vh) = (
			f64::from(metrics.css_layout_viewport.client_width),
			f64::from(metrics.css_layout_viewport.client_height),
		);
		// The content size includes overflow the page clips with `overflow: hidden`
		// on the root (or on `body`, which propagates to the viewport): keep that
		// axis to the viewport so hidden content stays out of the screenshot.
		let clipped = self
			.tab
			.evaluate(
				"(() => { const h = getComputedStyle(document.documentElement); \
				 const b = document.body && getComputedStyle(document.body); \
				 const s = (h.overflowX === 'visible' && h.overflowY === 'visible' && b) ? b : h; \
				 const c = v => v === 'hidden' || v === 'clip'; \
				 return (c(s.overflowX) ? 'x' : '') + (c(s.overflowY) ? 'y' : ''); })()",
				false,
			)
			.map_err(err)?
			.value
			.and_then(|v| v.as_str().map(str::to_owned))
			.unwrap_or_default();
		let width = if clipped.contains('x') {
			vw
		} else {
			content.width.max(vw)
		};
		let height = if clipped.contains('y') {
			vh
		} else {
			content.height.max(vh)
		};
		Ok((width, height))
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
