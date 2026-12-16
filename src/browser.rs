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

use headless_chrome::LaunchOptions;
use headless_chrome::Tab;
use headless_chrome::protocol::cdp::Page::CaptureScreenshotFormatOption;

use crate::Error;
use crate::Result;

/// CSS injected in every page so screenshots are stable.
const STABILIZE_CSS: &str = "*, *::before, *::after { \
    animation: none !important; transition: none !important; caret-color: transparent !important; }";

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
