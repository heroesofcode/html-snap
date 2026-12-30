//! Rendering pages in headless Chrome, with device emulation and full-page
//! screenshots. Needs a Chromium-based browser installed (or `CHROME` pointing
//! at the binary): see [`crate::finder`].

use std::collections::HashSet;
use std::io::Cursor;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::time::Duration;
use std::time::Instant;

use base64::Engine;
use headless_chrome::LaunchOptions;
use headless_chrome::Tab;
use headless_chrome::browser::tab::RequestPausedDecision;
use headless_chrome::browser::tab::element::Element;
use headless_chrome::browser::transport::Transport;
use headless_chrome::protocol::cdp::CSS;
use headless_chrome::protocol::cdp::DOM;
use headless_chrome::protocol::cdp::Emulation;
use headless_chrome::protocol::cdp::Fetch;
use headless_chrome::protocol::cdp::Fetch::events::RequestPausedEvent;
use headless_chrome::protocol::cdp::Network;
use headless_chrome::protocol::cdp::Page::AddScriptToEvaluateOnNewDocument;
use headless_chrome::protocol::cdp::Page::CaptureScreenshot;
use headless_chrome::protocol::cdp::Page::CaptureScreenshotFormatOption;
use headless_chrome::protocol::cdp::Page::GetLayoutMetrics;
use headless_chrome::protocol::cdp::Page::Viewport;
use headless_chrome::protocol::cdp::Runtime;
use headless_chrome::protocol::cdp::Storage;
use headless_chrome::protocol::cdp::types::Event;
use headless_chrome::protocol::cdp::types::Method;
use serde::Serialize;
use url::Url;

use crate::Error;
use crate::Result;
use crate::finder::Search;
use crate::project::fixtures;
use crate::project::fixtures::Fixture;

const CHROME_HINT: &str = "Set CHROME to the binary of a Chromium-based browser to use it.";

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
  const wide = new Set();
  for (const el of all) {
    if (el === document.documentElement || el === document.scrollingElement) continue;
    const s = getComputedStyle(el);
    const x = scrolls(s.overflowX) && el.scrollWidth > el.clientWidth;
    const y = scrolls(s.overflowY) && el.scrollHeight > el.clientHeight;
    if (x) wide.add(el);
    if (!y) continue;
    need.set(el, true);
    for (let p = parentOf(el); p; p = parentOf(p)) if (!need.has(p)) need.set(p, false);
  }

  const saved = [];
  for (const [el, own] of need) {
    saved.push([el, el.getAttribute('style'), el.scrollLeft, el.scrollTop]);
    // Scrolls sideways too: it grows to its content but keeps its `overflow`,
    // and with it how far it is scrolled to the side.
    if (wide.has(el)) {
      el.style.setProperty('min-height', 'max-content', 'important');
      continue;
    }
    const s = getComputedStyle(el);
    // A width that clipped keeps clipping: `hidden` becomes `clip`, because
    // `visible` next to `hidden` would compute to `auto`. Anything else
    // (`visible`, `auto`, `scroll`) becomes `visible`, so the page (html and
    // body included) still scrolls and is measured in full.
    const clips = v => v === 'hidden' || v === 'clip';
    el.style.setProperty('overflow-x', clips(s.overflowX) ? 'clip' : 'visible', 'important');
    el.style.setProperty('overflow-y', 'visible', 'important');
    if (own) {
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

/// How much taller the screen must be for a window that covers it to show more
/// of what it scrolls: 0 if it shows everything, -1 if the last time did not
/// help, -2 if it did not but is worth another try. See [`Page::screen_screenshot`].
const MISSING_HEIGHT_JS: &str = r#"(async () => {
  await new Promise(done => setTimeout(done, 50));
  const { clientWidth: width, clientHeight: height } = document.documentElement;
  const covers = el => {
    const r = el.getBoundingClientRect();
    return getComputedStyle(el).position === 'fixed'
      && r.left <= 0 && r.top <= 0 && r.right >= width && r.bottom >= height;
  };
  let el = document.elementFromPoint(width / 2, height / 2);
  while (el && el.shadowRoot) {
    const inner = el.shadowRoot.elementFromPoint(width / 2, height / 2);
    if (!inner || inner === el) break;
    el = inner;
  }
  const parentOf = el => el.assignedSlot || el.parentElement || el.getRootNode().host || null;
  const scrolls = el => ['auto', 'scroll', 'overlay'].includes(getComputedStyle(el).overflowY);
  const set = (el, styles) => {
    for (const [name, value] of Object.entries(styles)) el.style.setProperty(name, value, 'important');
  };
  const path = [];
  for (; el; el = parentOf(el)) path.push(el);

  const state = window.__htmlSnapHidden || { hidden: new Map(), opened: [] };
  window.__htmlSnapHidden = state;
  if (!state.cover) {
    state.cover = path.findLast(covers);
    if (!state.cover) return 0;
    // What the window scrolls: the outermost area in the middle of the screen.
    const inside = path.slice(0, path.indexOf(state.cover) + 1);
    const main = inside.findLastIndex(el => !['TEXTAREA', 'SELECT'].includes(el.tagName)
      && scrolls(el) && el.scrollHeight > el.clientHeight);
    if (main >= 0) {
      state.main = inside[main];
      state.boxes = inside.slice(main, -1);
      // The window follows the screen, whatever its height and position were.
      set(state.cover, {
        inset: '0', margin: '0', width: 'auto', height: 'auto',
        'max-width': 'none', 'max-height': 'none', transform: 'none', translate: 'none',
      });
    }
  }
  const { cover, main, boxes, opened, hidden: before, height: from } = state;

  const all = [cover];
  const walk = root => {
    for (const el of root.querySelectorAll('*')) {
      all.push(el);
      if (el.shadowRoot) walk(el.shadowRoot);
    }
  };
  if (cover.shadowRoot) walk(cover.shadowRoot);
  walk(cover);

  const hidden = new Map();
  let missing = Infinity;
  let helped = before.size === 0;
  for (const el of all) {
    let now = scrolls(el) ? Math.max(0, el.scrollHeight - el.clientHeight) : 0;
    if (opened.includes(el)) {
      const r = el.getBoundingClientRect();
      now = Math.max(now, Math.ceil(Math.max(r.bottom, r.height) - height), Math.ceil(-r.top));
    }
    const last = before.get(el);
    if (last !== undefined && now < last) helped = true;
    if (!now) continue;
    hidden.set(el, now);
    // One with a height of its own, such as a short list, stays as it is.
    if (last === undefined) missing = Math.min(missing, now);
    // One of half the screen grows 1px every 2.
    else if (now < last) missing = Math.min(missing, now * (height - from) / (last - now));
  }
  // The box of the window has a height of its own: without it, start again.
  if (boxes?.length && !opened.length && hidden.get(main) >= before.get(main)) {
    for (const el of boxes) {
      set(el, { height: 'auto', 'max-height': 'none' });
      // In a column, the height can come from `flex-basis` too.
      let box = parentOf(el);
      while (getComputedStyle(box).display === 'contents') box = parentOf(box);
      const parent = getComputedStyle(box);
      if (parent.display.includes('flex') && parent.flexDirection.startsWith('column')) {
        set(el, { 'flex-basis': 'auto' });
      }
    }
    state.opened = boxes;
    state.hidden = new Map();
    return -2;
  }
  state.hidden = hidden;
  state.height = height;
  if (!helped) return -1;
  return missing === Infinity ? 0 : missing;
})()"#;

/// The tallest screenshot of a window, in pixels of the image.
const MAX_HEIGHT: f64 = 16_384.0;

/// How long a page served at a URL may take to load.
const LOAD_TIMEOUT: Duration = Duration::from_secs(30);

/// How long an element of a scenario may take to appear.
const STEP_TIMEOUT: Duration = Duration::from_secs(10);

/// How long a loaded page may take to stop changing.
const SETTLE_TIMEOUT: Duration = Duration::from_secs(10);

/// A page with no request and no change for this long is ready.
const QUIET: Duration = Duration::from_millis(500);

const HTML_JS: &str = "(document.doctype ? `<!DOCTYPE ${document.doctype.name}>` : '') \
    + document.documentElement.outerHTML";

/// The CSS rules not in the HTML: stylesheets from the same server, and rules
/// added by JavaScript. Read from the parsed rules, one per line, since built
/// files are minified in a single one.
const CSS_JS: &str = r#"(() => {
  let out = '';
  const add = (sheet, name) => {
    let rules;
    try { rules = [...sheet.cssRules]; } catch { return; }
    if (rules.length) out += `\n--- css ${name} ---\n`;
    for (const rule of rules) {
      for (const line of rule.cssText.split('\n')) out += `  ${line.trim()}\n`;
    }
    addImports(rules);
  };
  const addImports = rules => {
    for (const rule of rules) if (rule.styleSheet) addFile(rule.styleSheet);
  };
  const addFile = sheet => {
    const url = new URL(sheet.href, location.href);
    if (url.origin === location.origin) add(sheet, url.pathname + url.search);
  };
  for (const sheet of document.styleSheets) {
    if (sheet.href) addFile(sheet);
    else if (!sheet.ownerNode?.textContent.trim()) add(sheet, '(added by JavaScript)');
    else addImports(sheet.cssRules); // Its own rules are in the HTML.
  }
  for (const sheet of document.adoptedStyleSheets) add(sheet, '(added by JavaScript)');
  return out;
})()"#;

const STATUS_JS: &str = "performance.getEntriesByType('navigation')[0]?.responseStatus || 0";

/// CSS injected in every page so screenshots are stable. Scrollbars are
/// hidden: they differ between systems and take width from the page.
const STABILIZE_CSS: &str = "*, *::before, *::after { \
    animation: none !important; transition: none !important; caret-color: transparent !important; } \
    * { scrollbar-width: none !important; } ::-webkit-scrollbar { display: none !important; }";

/// Stops the clock of a page: a function of the time, in milliseconds.
const FIXED_DATE_JS: &str = include_str!("fixed_date.js");

/// Finds the element of a step: a function of its selector.
const FIND_JS: &str = include_str!("find.js");

/// Only lets a page, and its workers, connect to its own site. Requests are also
/// stopped one by one, but WebSockets are not requests.
const OFFLINE_POLICY: &str = "connect-src 'self' data: blob:";

fn offline_header() -> Fetch::HeaderEntry {
	Fetch::HeaderEntry {
		name: "Content-Security-Policy".into(),
		value: OFFLINE_POLICY.into(),
	}
}

/// Applies a policy to a page before anything in it runs: a function of the
/// policy. It stays after the `<meta>` is removed, and workers made from a blob
/// have it too.
const POLICY_JS: &str = "(policy => { \
    const html = document.documentElement; \
    const root = html || document.appendChild(document.createElement('html')); \
    const head = root.appendChild(document.createElement('head')); \
    const meta = document.createElement('meta'); \
    meta.httpEquiv = 'Content-Security-Policy'; \
    meta.content = policy; \
    head.append(meta); \
    head.remove(); \
    if (!html) root.remove(); })";

/// What a page served at a URL sees of the world.
#[derive(Clone, Default)]
pub(crate) struct World {
	/// The time it always is, in milliseconds since 1970, in UTC.
	pub(crate) date: Option<i64>,
	/// Whether only the site of the page can be reached.
	pub(crate) offline: bool,
	pub(crate) fixtures: Arc<[Fixture]>,
}

/// The browser state copied from a session setup into isolated scenario tabs.
pub(crate) struct SessionState {
	cookies: Vec<Network::CookieParam>,
	storage: String,
}

// The generated Storage cookie methods in headless_chrome 1.0.22 declare
// a single cookie where Chrome uses arrays.
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct GetContextCookies {
	browser_context_id: String,
}

impl Method for GetContextCookies {
	const NAME: &'static str = "Storage.getCookies";
	type ReturnObject = Network::GetCookiesReturnObject;
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct SetContextCookies<'a> {
	browser_context_id: &'a str,
	cookies: &'a [Network::CookieParam],
}

impl Method for SetContextCookies<'_> {
	const NAME: &'static str = "Storage.setCookies";
	type ReturnObject = Storage::SetCookiesReturnObject;
}

/// Something done in a page before its snapshot. `selector` is a CSS selector;
/// or `@name` for the element with `data-testid="name"`, `text=Send` for the
/// innermost element whose text is "Send", `label=Email` for the field of that
/// `<label>` or `aria-label`. The first element that matches is used, once it is
/// visible; with `text=` and `label=`, the first visible one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Step {
	/// Writes `value` in a field, or chooses it in a `<select>`.
	Fill {
		selector: String,
		value: String,
	},
	Click {
		selector: String,
	},
	/// Moves the mouse over the element, for a menu that opens with `:hover`.
	Hover {
		selector: String,
	},
	/// Presses a key, such as `Enter` or `Escape`, in the element that has the
	/// focus: the field of the last `Fill`, or the page.
	Press {
		key: String,
	},
	/// Waits for the element to appear.
	WaitFor {
		selector: String,
	},
	/// Compares the page at this point in the scenario. If given, `selector`
	/// limits the screenshot to the element's bounding box.
	Checkpoint {
		name: String,
		selector: Option<String>,
	},
}

impl Step {
	pub(crate) fn selector(&self) -> Option<&str> {
		match self {
			Self::Fill { selector, .. }
			| Self::Click { selector }
			| Self::Hover { selector }
			| Self::WaitFor { selector } => Some(selector),
			Self::Checkpoint { selector, .. } => selector.as_deref(),
			Self::Press { .. } => None,
		}
	}
}

/// JavaScript that finds the element of `selector`, as [`Step`] says, or null.
/// Throws if it is not a valid CSS selector.
fn find(selector: &str) -> String {
	format!("({FIND_JS})({selector:?})")
}

impl std::fmt::Display for Step {
	/// Without the value, which may be a password.
	fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
		match self {
			Self::Fill { selector, .. } => write!(f, "fill {selector}"),
			Self::Click { selector } => write!(f, "click {selector}"),
			Self::Hover { selector } => write!(f, "hover {selector}"),
			Self::Press { key } => write!(f, "press {key}"),
			Self::WaitFor { selector } => write!(f, "wait-for {selector}"),
			Self::Checkpoint { name, .. } => write!(f, "checkpoint {name:?}"),
		}
	}
}

/// The screen a page is rendered on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Device {
	/// 1280x800 desktop browser.
	Desktop,
	/// 390x844 phone at 2x pixel density, with a mobile user agent and touch.
	Mobile,
}

impl Device {
	/// `"desktop"` or `"mobile"`: the snapshot file name.
	pub fn name(self) -> &'static str {
		match self {
			Self::Desktop => "desktop",
			Self::Mobile => "mobile",
		}
	}

	/// Width, height (CSS pixels) and pixel density.
	pub(crate) fn viewport(self) -> (u32, u32, f64) {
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
		// `window.screen` and `device-width/height` media queries follow the
		// device, not the size of the Chrome window.
		screen_width: Some(width),
		screen_height: Some(height),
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

/// A same-origin document for seeding web storage before the app runs.
fn session_document(request_id: Fetch::RequestId) -> Fetch::FulfillRequest {
	Fetch::FulfillRequest {
		request_id,
		response_code: 200,
		response_headers: Some(
			[
				("Content-Type", "text/html"),
				("Cache-Control", "no-store"),
				("Referrer-Policy", "no-referrer"),
			]
			.map(|(name, value)| Fetch::HeaderEntry {
				name: name.into(),
				value: value.into(),
			})
			.into(),
		),
		binary_response_headers: None,
		body: Some(
			base64::prelude::BASE64_STANDARD.encode("<!doctype html><link rel=icon href=data:,>"),
		),
		response_phrase: None,
	}
}

/// A headless Chrome instance. Launch once and reuse across pages.
pub(crate) struct Browser {
	inner: headless_chrome::Browser,
	cookie_transport: Mutex<Option<Arc<Transport>>>,
}

impl Browser {
	/// Starts the first browser found that works.
	pub(crate) fn launch() -> Result<Self> {
		// The browser is launched many times in a run: look it up once, and do
		// not try again the ones that did not start.
		static WORKING: OnceLock<PathBuf> = OnceLock::new();

		if let Some(path) = WORKING.get() {
			return Self::launch_path(path)
				.map_err(|e| Error::Browser(format!("could not start {}: {e}", path.display())));
		}

		let search = Search::new();
		let found = search.found(Path::is_file);

		if found.is_empty() {
			return Err(Error::Browser(format!(
				"no Chromium-based browser found. Searched:\n{}\n{CHROME_HINT}",
				search.describe()
			)));
		}

		let mut failures = String::new();

		for path in found {
			match Self::launch_path(&path) {
				Ok(browser) => {
					let _ = WORKING.set(path);

					return Ok(browser);
				}
				Err(e) => failures.push_str(&format!("- {}: {e}\n", path.display())),
			}
		}

		Err(Error::Browser(format!(
			"could not start a browser:\n{failures}{CHROME_HINT}"
		)))
	}

	fn launch_path(path: &Path) -> Result<Self, String> {
		let options = LaunchOptions::default_builder()
			.path(Some(path.to_path_buf()))
			// The browser picks a free port. With no port here, one that does not
			// start would be launched 11 times, waiting up to 30s each.
			.port(Some(0))
			.window_size(Some((1280, 800)))
			// Default is 30s: a browser kept between tests would be closed in between.
			.idle_browser_timeout(Duration::from_secs(600))
			.build()
			.map_err(|e| e.to_string())?;
		let inner = headless_chrome::Browser::new(options).map_err(|e| e.to_string())?;

		Ok(Self {
			inner,
			cookie_transport: Mutex::default(),
		})
	}

	/// Storage operations with an explicit context use the browser endpoint.
	fn cookie_transport(&self) -> Result<Arc<Transport>> {
		let mut transport = self
			.cookie_transport
			.lock()
			.unwrap_or_else(|e| e.into_inner());
		if let Some(transport) = transport.as_ref() {
			return Ok(Arc::clone(transport));
		}

		let ws = Url::parse(&self.inner.get_ws_url()).map_err(err)?;
		let connection =
			Arc::new(Transport::new(ws, None, Duration::from_secs(600), None).map_err(err)?);
		*transport = Some(Arc::clone(&connection));

		Ok(connection)
	}

	/// Opens `url` emulating `device` (viewport, pixel density, user agent, touch),
	/// with the clock stopped at `date`, if any.
	pub(crate) fn open_on(&self, url: &str, device: Device, date: Option<i64>) -> Result<Page> {
		let page = Page {
			tab: self.inner.new_tab().map_err(err)?,
			requests: Arc::default(),
			hovering: Mutex::default(),
		};

		page.emulate(device)?;

		if let Some(date) = date {
			page.stop_clock(date)?;
		}

		page.load(url)?;

		Ok(page)
	}

	/// Opens a page served at `url` and waits until it is rendered. It shares
	/// no cookies or storage with the other pages, so their order is irrelevant.
	/// What it leaves in memory is only freed when the browser closes.
	pub(crate) fn open_url(&self, url: &Url, device: Device, world: &World) -> Result<Page> {
		self.open_configured(url, device, world, Arc::default(), None)
	}

	pub(crate) fn open_configured(
		&self,
		url: &Url,
		device: Device,
		world: &World,
		fixtures: Arc<[Fixture]>,
		state: Option<&SessionState>,
	) -> Result<Page> {
		let context = self.inner.new_context().map_err(err)?;
		let page = Page {
			tab: context.new_tab().map_err(err)?,
			requests: Arc::default(),
			hovering: Mutex::default(),
		};

		page.emulate(device)?;
		let bootstrap = state.filter(|state| state.storage != "[[],[]]").map(|_| {
			url
				.join("/.html-snap-session")
				.expect("an HTTP origin can join a path")
		});

		page.enter(world, url, fixtures, bootstrap.clone())?;

		if let Some(state) = state {
			if !state.cookies.is_empty() {
				self
					.cookie_transport()?
					.call_method_on_browser(SetContextCookies {
						browser_context_id: context.get_id(),
						cookies: &state.cookies,
					})
					.map_err(|_| err("could not restore session cookies"))?;
			}

			if let Some(bootstrap) = bootstrap.as_ref() {
				page.restore_web_storage(&state.storage, bootstrap)?;
			}
		}

		page.load_rendered(url.as_str())?;
		page.location()?;

		Ok(page)
	}
}

impl Page {
	fn emulate(&self, device: Device) -> Result<()> {
		let tab = &self.tab;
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

		Ok(())
	}

	/// Runs `source` in every document, before the scripts of the page.
	fn run_first(&self, source: String) -> Result<()> {
		self
			.tab
			.call_method(AddScriptToEvaluateOnNewDocument {
				source,
				world_name: None,
				include_command_line_api: None,
				run_immediately: None,
			})
			.map(|_| ())
			.map_err(err)
	}

	/// Stops the clock at `date`, in milliseconds since 1970, in UTC.
	fn stop_clock(&self, date: i64) -> Result<()> {
		self
			.tab
			.call_method(Emulation::SetTimezoneOverride {
				timezone_id: "UTC".to_string(),
			})
			.map_err(err)?;
		self.run_first(format!("{}({date})", FIXED_DATE_JS.trim_end()))
	}

	/// Applies `world` to the page, before it opens `url`.
	fn enter(
		&self,
		world: &World,
		url: &Url,
		fixtures: Arc<[Fixture]>,
		bootstrap: Option<Url>,
	) -> Result<()> {
		let tab = &self.tab;

		if let Some(date) = world.date {
			self.stop_clock(date)?;
		}

		let offline = world.offline;

		if offline {
			self.run_first(format!("{POLICY_JS}({OFFLINE_POLICY:?})"))?;
		}

		let has_fixtures = !world.fixtures.is_empty() || !fixtures.is_empty();

		if has_fixtures {
			tab
				.call_method(Network::SetBypassServiceWorker { bypass: true })
				.map_err(err)?;
			tab
				.call_method(Network::SetCacheDisabled {
					cache_disabled: true,
				})
				.map_err(err)?;
		}

		if offline || has_fixtures || bootstrap.is_some() {
			let site = url.origin();
			let global = Arc::clone(&world.fixtures);
			let bootstrapped = AtomicBool::new(false);
			tab
				.enable_request_interception(Arc::new(
					move |transport: Arc<Transport>, session, event: RequestPausedEvent| {
						let params = event.params;

						let fail = |request_id| {
							RequestPausedDecision::Fail(Fetch::FailRequest {
								request_id,
								error_reason: Network::ErrorReason::InternetDisconnected,
							})
						};

						// A worker follows the policy its script came with.
						if let Some(status) = params.response_status_code {
							if (300..400).contains(&status) {
								return RequestPausedDecision::Continue(None);
							}

							let Some(mut headers) = params.response_headers else {
								return fail(params.request_id);
							};

							headers.push(offline_header());
							let sent = transport.call_method_on_target(
								session,
								Fetch::ContinueResponse {
									request_id: params.request_id.clone(),
									response_code: Some(status),
									response_phrase: None,
									response_headers: Some(headers),
									binary_response_headers: None,
								},
							);

							return match sent {
								// Already answered: this one has nothing left to do, but
								// there is no decision that changes the headers.
								Ok(_) => RequestPausedDecision::Continue(None),
								Err(_) => fail(params.request_id),
							};
						}

						let Ok(url) = Url::parse(&params.request.url) else {
							return if offline {
								fail(params.request_id)
							} else {
								RequestPausedDecision::Continue(None)
							};
						};

						if offline && matches!(url.scheme(), "http" | "https") && url.origin() != site {
							return fail(params.request_id);
						}

						if bootstrap.as_ref() == Some(&url)
							&& params.resource_Type == Network::ResourceType::Document
							&& !bootstrapped.swap(true, Ordering::Relaxed)
						{
							return RequestPausedDecision::Fulfill(session_document(params.request_id));
						}

						if let Some(mut response) = fixtures::response(
							fixtures.iter().chain(global.iter()),
							&params.request,
							params.request_id,
							&url,
							&site,
						) {
							// Fulfilled scripts never reach the response-stage interception.
							if offline {
								response
									.response_headers
									.get_or_insert_default()
									.push(offline_header());
							}

							return RequestPausedDecision::Fulfill(response);
						}

						RequestPausedDecision::Continue(None)
					},
				))
				.map_err(err)?;

			let pattern = |stage, resource_type| Fetch::RequestPattern {
				url_pattern: None,
				resource_Type: resource_type,
				request_stage: Some(stage),
			};

			// The scripts of workers are of one of these types.
			let mut patterns = vec![pattern(Fetch::RequestStage::Request, None)];

			if offline {
				patterns.push(pattern(
					Fetch::RequestStage::Response,
					Some(Network::ResourceType::Script),
				));
				patterns.push(pattern(
					Fetch::RequestStage::Response,
					Some(Network::ResourceType::Other),
				));
			}

			tab.enable_fetch(Some(&patterns), None).map_err(err)?;
		}

		Ok(())
	}

	pub(crate) fn session_state(&self, browser: &Browser, site: &Url) -> Result<SessionState> {
		let final_url = Url::parse(&self.location()?).map_err(err)?;

		if final_url.origin() != site.origin() {
			return Err(err("session setup must finish on the scenario site"));
		}

		let host = site.host_str().unwrap_or_default();
		let browser_context_id = self
			.tab
			.get_browser_context_id()
			.map_err(err)?
			.ok_or_else(|| err("could not identify the session browser context"))?;
		let cookies = browser
			.cookie_transport()?
			.call_method_on_browser(GetContextCookies { browser_context_id })
			.map_err(|_| err("could not read session cookies"))?
			.cookies
			.into_iter()
			.filter_map(|cookie| {
				let domain = cookie.domain.strip_prefix('.');
				let belongs = domain.map_or(cookie.domain == host, |domain| {
					host == domain
						|| host
							.strip_suffix(domain)
							.is_some_and(|prefix| prefix.ends_with('.'))
				});

				let domain_cookie = domain.is_some();
				(belongs && !cookie.partition_key_opaque.unwrap_or(false)).then(|| Network::CookieParam {
					name: cookie.name,
					value: cookie.value,
					url: Some(site.origin().ascii_serialization()),
					domain: domain_cookie.then_some(cookie.domain),
					path: Some(cookie.path),
					secure: Some(cookie.secure),
					http_only: Some(cookie.http_only),
					same_site: cookie.same_site,
					expires: (!cookie.session).then_some(cookie.expires),
					priority: Some(cookie.priority),
					same_party: Some(cookie.same_party),
					source_scheme: Some(cookie.source_scheme),
					source_port: Some(cookie.source_port),
					partition_key: cookie.partition_key,
				})
			})
			.collect();
		let storage = self
			.eval_string(
				"JSON.stringify([localStorage, sessionStorage].map(storage => \
			 Array.from({length: storage.length}, (_, i) => { \
			   const key = storage.key(i); return [key, storage.getItem(key)]; \
			 })))",
			)
			.map_err(|_| err("could not read session web storage"))?;
		Ok(SessionState { cookies, storage })
	}

	fn restore_web_storage(&self, storage: &str, bootstrap: &Url) -> Result<()> {
		self.tab.set_default_timeout(LOAD_TIMEOUT);
		self.tab.navigate_to(bootstrap.as_str()).map_err(err)?;
		self.tab.wait_until_navigated().map_err(err)?;
		let restored = self
			.eval_string(&format!(
				"(() => {{ \
				   if (location.href !== {:?}) return ''; \
				   const [local, session] = {}; \
				   for (const [key, value] of local) localStorage.setItem(key, value); \
				   for (const [key, value] of session) sessionStorage.setItem(key, value); \
				   return 'ok'; \
				 }})()",
				bootstrap.as_str(),
				storage
			))
			.map_err(|_| err("could not restore session web storage"))?;
		if restored != "ok" {
			return Err(err("could not open the session storage document"));
		}

		Ok(())
	}

	fn load(&self, url: &str) -> Result<()> {
		let tab = &self.tab;
		tab.set_default_timeout(Duration::from_secs(30));
		tab.navigate_to(url).map_err(err)?;
		tab.wait_until_navigated().map_err(err)?;

		self.stabilize("")
	}

	/// Loads `url` and waits until the page has no request in progress and its
	/// HTML stops changing: an app draws itself after the page loads.
	fn load_rendered(&self, url: &str) -> Result<()> {
		let tab = &self.tab;
		tab.set_default_timeout(LOAD_TIMEOUT);

		let seen = Arc::clone(&self.requests);
		tab
			.add_event_listener(Arc::new(move |event: &Event| {
				let mut seen = seen.lock().unwrap_or_else(|e| e.into_inner());

				match event {
					Event::NetworkRequestWillBeSent(e) => {
						// These stay open for as long as the page does.
						let stream = matches!(
							e.params.Type,
							Some(Network::ResourceType::EventSource | Network::ResourceType::Media)
						);

						if !stream {
							seen.insert(e.params.request_id.clone());
						}
					}
					Event::NetworkLoadingFinished(e) => {
						seen.remove(&e.params.request_id);
					}
					Event::NetworkLoadingFailed(e) => {
						seen.remove(&e.params.request_id);
					}
					_ => {}
				}
			}))
			.map_err(err)?;
		tab
			.call_method(Network::Enable {
				max_total_buffer_size: None,
				max_resource_buffer_size: None,
				max_post_data_size: None,
				report_direct_socket_traffic: None,
				enable_durable_messages: None,
			})
			.map_err(err)?;

		tab.navigate_to(url).map_err(err)?;

		self.settle()
	}

	/// Waits until the page has no request in progress and its HTML stops
	/// changing, after loading it or doing something in it.
	fn settle(&self) -> Result<()> {
		let start = Instant::now();
		let mut loaded = None;
		let mut last = String::new();
		let mut quiet_since = Instant::now();

		loop {
			std::thread::sleep(Duration::from_millis(50));

			// Fails while the page is going to another one. The empty page of a
			// new tab is complete too, until the first one replaces it.
			let state = self
				.eval_string(&format!(
					"(location.href === 'about:blank' ? 'blank' : document.readyState) + ' ' + {HTML_JS}"
				))
				.unwrap_or_default();
			let complete = state.starts_with("complete ");
			let busy = !self
				.requests
				.lock()
				.unwrap_or_else(|e| e.into_inner())
				.is_empty();

			if !complete || busy || state != last {
				quiet_since = Instant::now();
				last = state;
			}

			if !complete {
				// Also when the page went to another one: that one starts over.
				loaded = None;

				if start.elapsed() > LOAD_TIMEOUT {
					return Err(Error::Browser(format!(
						"the page did not load in {}s",
						LOAD_TIMEOUT.as_secs()
					)));
				}

				continue;
			}

			if quiet_since.elapsed() >= QUIET {
				return Ok(());
			}

			if loaded.get_or_insert_with(Instant::now).elapsed() > SETTLE_TIMEOUT {
				eprintln!(
					"html-snap: {} was still changing after {}s: the snapshot may differ every time",
					self.tab.get_url(),
					SETTLE_TIMEOUT.as_secs()
				);

				return Ok(());
			}
		}
	}

	/// The page as it is now. Call it before [`Page::stabilize`], which adds
	/// a `<style>`.
	pub(crate) fn rendered(&self) -> Result<Rendered> {
		let status = self
			.tab
			.evaluate(STATUS_JS, false)
			.map_err(err)?
			.value
			.and_then(|v| v.as_u64())
			.unwrap_or(0);

		let url = self.location()?;

		Ok(Rendered {
			html: self.eval_string(HTML_JS)?,
			css: self.eval_string(CSS_JS)?,
			url,
			status,
		})
	}

	/// The address of the page. Fails on the browser's own error page: a link
	/// or a form led to a server that does not answer.
	fn location(&self) -> Result<String> {
		let url = self.eval_string("location.href")?;

		if url.starts_with("chrome-error:") {
			return Err(Error::Browser("the next page did not open".to_string()));
		}

		Ok(url)
	}

	/// Does the steps of a scenario, waiting for the page after each one.
	pub(crate) fn run(
		&self,
		steps: &[Step],
		mut checkpoint: impl FnMut(usize, &str, Option<&str>) -> Result<()>,
	) -> Result<()> {
		for (i, step) in steps.iter().enumerate() {
			let result = if let Step::Checkpoint { name, selector } = step {
				let visible = selector.as_deref().map_or(Ok(()), |selector| {
					self
						.wait_visible(selector, true)
						.map_err(|e| Error::Browser(format!("{selector:?}: {e}")))
				});

				visible
					.and_then(|()| self.settle())
					.and_then(|()| self.location())
					.and_then(|_| checkpoint(i, name, selector.as_deref()))
			} else {
				self
					.step(step)
					.and_then(|()| self.settle())
					.and_then(|()| self.location().map(|_| ()))
			};

			result.map_err(|e| Error::Browser(format!("step {} ({step}): {e}", i + 1)))?;
		}

		Ok(())
	}

	fn step(&self, step: &Step) -> Result<()> {
		if let Step::Press { key } = step {
			self.tab.press_key(key).map_err(err)?;

			return Ok(());
		}

		let selector = step.selector().expect("every other step has a selector");

		self.wait_visible(
			selector,
			matches!(step, Step::Click { .. } | Step::Hover { .. }),
		)?;

		match step {
			Step::WaitFor { .. } | Step::Press { .. } => Ok(()),
			Step::Checkpoint { .. } => unreachable!("handled in run"),
			Step::Click { .. } => {
				let element = self.element(selector)?;
				self.keep_hover(&element)?;
				element.click().map_err(err)?;

				Ok(())
			}
			Step::Hover { .. } => {
				let element = self.element(selector)?;
				element.move_mouse_over().map_err(err)?;
				self.force_hover(&element)?;

				Ok(())
			}
			Step::Fill { value, .. } => {
				// Through the setter of the element's class: React replaces the
				// one of the element, and would miss the change.
				// A field may keep the value in another form, such as a time without
				// its seconds. One it refuses is dropped, or replaced in a range or
				// a color.
				let problem = self.eval_string(&format!(
					"(() => {{ const el = {}; \
					 const own = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(el), 'value'); \
					 if (['checkbox', 'radio'].includes(el.type)) return 'use click to choose it'; \
					 if (!own?.set || ['button', 'submit', 'reset', 'image', 'file'].includes(el.type)) \
					 return 'the element is not a field'; \
					 el.focus(); own.set.call(el, {value:?}); \
					 const asked = {value:?}, kept = el.value; \
					 const number = Object.assign(document.createElement('input'), {{ type: 'number', value: asked }}); \
					 const refused = el.type === 'range' ? number.value === '' || Number(kept) !== Number(asked) \
					 : el.type === 'color' ? kept === '#000000' && asked !== kept \
					 : el.selectedIndex === -1 || (asked !== '' && kept === ''); \
					 if (refused) return 'the field does not accept this value'; \
					 for (const type of ['input', 'change']) \
					 el.dispatchEvent(new Event(type, {{ bubbles: true }})); \
					 return ''; }})()",
					find(selector)
				))?;

				if problem.is_empty() {
					Ok(())
				} else {
					Err(Error::Browser(problem))
				}
			}
		}
	}

	/// Waits for the first element matching `selector` to be on screen or below.
	/// With `still`, also for it to stop moving, such as a menu sliding in: a
	/// click would miss it. One that never stops is accepted in the end.
	fn wait_visible(&self, selector: &str, still: bool) -> Result<()> {
		const STILL: Duration = Duration::from_millis(150);

		let start = Instant::now();
		let js = format!(
			"(() => {{ let el; \
			 try {{ el = {}; }} catch {{ return 'invalid'; }} \
			 if (!el) return 'missing'; \
			 const shown = el.getClientRects().length && getComputedStyle(el).visibility === 'visible'; \
			 if (!shown) return 'hidden'; \
			 const r = el.getBoundingClientRect(); \
			 return 'shown ' + [r.x, r.y, r.width, r.height]; }})()",
			find(selector)
		);
		let mut last = String::new();
		let mut since = Instant::now();

		loop {
			// Fails while the page is going to another one.
			let state = self.eval_string(&js).unwrap_or_default();
			let late = start.elapsed() > STEP_TIMEOUT;
			let problem = match state.as_str() {
				shown if shown.starts_with("shown") => {
					if !still || late || (shown == last && since.elapsed() >= STILL) {
						return Ok(());
					}

					if shown != last {
						last = state;
						since = Instant::now();
					}

					std::thread::sleep(Duration::from_millis(50));

					continue;
				}
				"invalid" => return Err(Error::Browser("invalid CSS selector".to_string())),
				"hidden" => "the element is hidden",
				_ => "no such element",
			};

			// Back in the same place, it may be moving again.
			last.clear();

			if late {
				return Err(Error::Browser(format!(
					"{problem}, after {}s",
					STEP_TIMEOUT.as_secs()
				)));
			}

			std::thread::sleep(Duration::from_millis(50));
		}
	}

	/// The element of a step, found as in [`find`].
	fn element(&self, selector: &str) -> Result<Element<'_>> {
		let object_id = self
			.tab
			.evaluate(&find(selector), false)
			.map_err(err)?
			.object_id
			.ok_or_else(|| Error::Browser("no such element".to_string()))?;
		self.tab.get_document().map_err(err)?;
		let node_id = self
			.tab
			.call_method(DOM::RequestNode { object_id })
			.map_err(err)?
			.node_id;

		Element::new(&self.tab, node_id).map_err(err)
	}

	fn eval_string(&self, js: &str) -> Result<String> {
		self
			.tab
			.evaluate(js, false)
			.map_err(err)?
			.value
			.and_then(|v| v.as_str().map(str::to_owned))
			.ok_or_else(|| Error::Browser("the page could not be read".to_string()))
	}
}

/// A page after its JavaScript ran.
pub(crate) struct Rendered {
	pub(crate) html: String,
	/// The CSS not in `html`, as sections of a text snapshot.
	pub(crate) css: String,
	/// Where it ended up, after redirects.
	pub(crate) url: String,
	/// HTTP status, 0 if unknown.
	pub(crate) status: u64,
}

/// An open page.
pub(crate) struct Page {
	tab: Arc<Tab>,
	/// Requests in progress, for pages served at a URL.
	requests: Arc<Mutex<HashSet<String>>>,
	/// Whether a `hover` put elements in `:hover`.
	hovering: Mutex<bool>,
}

impl Drop for Page {
	fn drop(&mut self) {
		let _ = self.tab.close(false);
	}
}

impl Page {
	/// PNG screenshot of the whole page, including what is below the fold.
	///
	/// Content that scrolls down inside an element (`body`, a `div`, a web
	/// component) is captured too: those elements are expanded for the capture and
	/// restored afterwards, so the layout around them can differ from what the
	/// device shows. Content that scrolls sideways stays as on the screen, and
	/// content clipped with `overflow: hidden` stays hidden.
	pub(crate) fn full_screenshot(&self) -> Result<Vec<u8>> {
		let expanded = self.expand_scrollers()?;
		let shot = self
			.document_clip()
			.and_then(|clip| self.capture(Some(clip)));

		if expanded {
			let restored = self.eval(RESTORE_SCROLLERS_JS);
			// Report the capture error first; a failed restore only matters after.
			let png = shot?;
			restored?;

			return Ok(png);
		}

		shot
	}

	fn document_clip(&self) -> Result<Viewport> {
		let (width, height) = self.content_size()?;

		Ok(Viewport {
			x: 0.0,
			y: 0.0,
			width,
			height,
			scale: 1.0,
		})
	}

	/// Finds the element's border box in document coordinates.
	fn element_clip(&self, selector: &str) -> Result<Viewport> {
		let bounds = self.eval_string(&format!(
			"(() => {{ const r = {}?.getBoundingClientRect(); if (!r) return ''; \
			 const x = Math.max(0, r.left + scrollX), y = Math.max(0, r.top + scrollY); \
			 return [x, y, r.right + scrollX - x, r.bottom + scrollY - y].join(' '); }})()",
			find(selector)
		))?;
		let coords: Vec<f64> = bounds
			.split_whitespace()
			.filter_map(|n| n.parse().ok())
			.collect();
		match coords.as_slice() {
			&[x, y, width, height] if width > 0.0 && height > 0.0 => Ok(Viewport {
				x,
				y,
				width,
				height,
				scale: 1.0,
			}),
			_ => Err(Error::Browser(format!(
				"{selector:?} has no area to capture"
			))),
		}
	}

	/// Captures the current layout without injecting styles or expanding scrollers.
	pub(crate) fn checkpoint_screenshot(
		&self,
		ignore: &[String],
		full_page: bool,
		selector: Option<&str>,
	) -> Result<Vec<u8>> {
		self.eval("document.fonts?.ready")?;
		let clip = match selector {
			Some(selector) => Some(self.element_clip(selector)?),
			None if full_page => Some(self.document_clip()?),
			None => None,
		};

		if ignore.is_empty() {
			return self.capture(clip);
		}

		// Read the regions before capturing so masking never changes the page.
		let metrics = self.tab.call_method(GetLayoutMetrics(None)).map_err(err)?;
		let viewport = metrics.css_visual_viewport;
		let (x, y, width, height) = clip.as_ref().map_or(
			(
				viewport.page_x,
				viewport.page_y,
				viewport.client_width,
				viewport.client_height,
			),
			|clip| (clip.x, clip.y, clip.width, clip.height),
		);
		let rectangles = self.eval_string(&format!(
			"Array.from(document.querySelectorAll({:?}), el => {{ \
			 const r = el.getBoundingClientRect(); \
			 return [r.left + scrollX, r.top + scrollY, r.right + scrollX, r.bottom + scrollY].join(' '); \
			 }}).join('\\n')",
			ignore.join(", ")
		))?;
		let png = self.capture(clip)?;

		if rectangles.is_empty() {
			return Ok(png);
		}

		let mut image = image::load_from_memory(&png).map_err(err)?.to_rgba8();
		let (w, h) = image.dimensions();
		let sx = f64::from(w) / width;
		let sy = f64::from(h) / height;

		for rect in rectangles.lines() {
			let coords: Vec<f64> = rect
				.split_whitespace()
				.filter_map(|n| n.parse().ok())
				.collect();
			let &[left, top, right, bottom] = coords.as_slice() else {
				continue;
			};

			if left >= right || top >= bottom {
				continue;
			}

			let x0 = ((left - x) * sx).floor().clamp(0.0, f64::from(w)) as u32;
			let y0 = ((top - y) * sy).floor().clamp(0.0, f64::from(h)) as u32;
			let x1 = ((right - x) * sx).ceil().clamp(0.0, f64::from(w)) as u32;
			let y1 = ((bottom - y) * sy).ceil().clamp(0.0, f64::from(h)) as u32;

			for y in y0..y1 {
				for x in x0..x1 {
					image.put_pixel(x, y, image::Rgba([255, 255, 255, 255]));
				}
			}
		}

		let mut masked = Cursor::new(Vec::new());
		image
			.write_to(&mut masked, image::ImageFormat::Png)
			.map_err(err)?;
		Ok(masked.into_inner())
	}

	/// PNG screenshot of what is on the screen of `device`, where the page is
	/// scrolled to. If a window with `position: fixed` covers it and scrolls, the
	/// screen gets taller until all of it shows, and is left like that.
	pub(crate) fn screen_screenshot(&self, device: Device) -> Result<Vec<u8>> {
		let (width, screen, scale) = device.viewport();
		let max = (MAX_HEIGHT / scale) as u32;
		let resize = |height: u32| {
			let mut metrics = metrics_override(width, height, scale, device == Device::Mobile);
			metrics.screen_height = Some(screen);

			self.tab.call_method(metrics).map(|_| ()).map_err(err)
		};

		let (mut height, mut last) = (screen, screen);

		// How much an area grows with the screen is only known after the first time.
		for _ in 0..20 {
			let missing = self
				.tab
				.evaluate(MISSING_HEIGHT_JS, true)
				.map_err(err)?
				.value
				.and_then(|v| v.as_f64())
				.unwrap_or(0.0);

			if missing < 0.0 {
				resize(last)?;
				height = last;

				if missing == -1.0 {
					break;
				}

				continue;
			}

			if missing == 0.0 || height >= max {
				break;
			}

			last = height;
			height = height.saturating_add(missing.ceil() as u32).min(max);
			resize(height)?;
		}

		self.capture(None)
	}

	/// Keeps `element` and its ancestors in `:hover`, as DevTools does, until
	/// the mouse leaves them. The mouse alone is not enough: the page moves under
	/// it while the screenshot is prepared, and headless Chrome only applies
	/// `:hover` when it paints. They are listed in the page, since the ids of
	/// the nodes change whenever an element is looked up.
	fn force_hover(&self, element: &Element) -> Result<()> {
		self.move_hover(
			element,
			"function() { const old = window[Symbol.for('html-snap hover')] || [], now = []; \
			 for (let e = this; e; e = e.parentElement) now.push(e); \
			 window[Symbol.for('html-snap hover')] = now; return old.filter(e => !now.includes(e)); }",
		)?;
		*self.hovering.lock().unwrap_or_else(|e| e.into_inner()) = true;

		Ok(())
	}

	/// The mouse goes to `element`: what holds it stays in `:hover`, such as the
	/// menu of an item, and the rest of the last `hover` ends.
	fn keep_hover(&self, element: &Element) -> Result<()> {
		if !*self.hovering.lock().unwrap_or_else(|e| e.into_inner()) {
			return Ok(());
		}

		self.move_hover(
			element,
			"function() { const old = window[Symbol.for('html-snap hover')] || []; \
			 window[Symbol.for('html-snap hover')] = old.filter(e => e.contains(this)); \
			 return old.filter(e => !e.contains(this)); }",
		)
	}

	/// Runs `update` on `element`, which changes the list of elements in
	/// `:hover` and returns the ones that left it; then applies the list.
	fn move_hover(&self, element: &Element, update: &str) -> Result<()> {
		self
			.tab
			.call_method(DOM::Enable {
				include_whitespace: None,
			})
			.map_err(err)?;
		self.tab.call_method(CSS::Enable(None)).map_err(err)?;

		let left = self.nodes(element, update)?;
		let now = self.nodes(
			element,
			"function() { return window[Symbol.for('html-snap hover')] || []; }",
		)?;

		for (nodes, classes) in [(left, Vec::new()), (now, vec!["hover".to_string()])] {
			for node_id in nodes {
				self
					.tab
					.call_method(CSS::ForcePseudoState {
						node_id,
						forced_pseudo_classes: classes.clone(),
					})
					.map_err(err)?;
			}
		}

		Ok(())
	}

	/// The nodes of the elements that `function`, run on `element`, returns.
	fn nodes(&self, element: &Element, function: &str) -> Result<Vec<DOM::NodeId>> {
		let Some(array) = element
			.call_js_fn(function, Vec::new(), false)
			.map_err(err)?
			.object_id
		else {
			return Ok(Vec::new());
		};

		let properties = self
			.tab
			.call_method(Runtime::GetProperties {
				object_id: array,
				own_properties: Some(true),
				accessor_properties_only: None,
				generate_preview: None,
				non_indexed_properties_only: None,
			})
			.map_err(err)?
			.result;

		properties
			.into_iter()
			.filter(|p| p.name.parse::<usize>().is_ok())
			.filter_map(|p| p.value?.object_id)
			.map(|object_id| {
				self
					.tab
					.call_method(DOM::RequestNode { object_id })
					.map(|node| node.node_id)
					.map_err(err)
			})
			.collect()
	}

	/// Content scrolled inside an element (`body`, a `div`, also inside shadow
	/// roots) is only painted within that element. Each element that really
	/// scrolls down (`overflow: auto` or `scroll`, with more content than fits) is
	/// opened to its full height, and its ancestors stop clipping theirs, so its
	/// whole content is laid out in the page. Widths are not opened, which would
	/// make the page wider than the device. Styles and scroll offsets are saved
	/// and put back by [`RESTORE_SCROLLERS_JS`].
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

	/// A rectangle of the page, or what is on the screen.
	fn capture(&self, clip: Option<Viewport>) -> Result<Vec<u8>> {
		let capture_beyond_viewport = clip.is_some();
		let data = self
			.tab
			.call_method(CaptureScreenshot {
				format: Some(CaptureScreenshotFormatOption::Png),
				quality: None,
				clip,
				from_surface: Some(true),
				capture_beyond_viewport: Some(capture_beyond_viewport),
				optimize_for_speed: None,
			})
			.map_err(err)?
			.data;
		base64::prelude::BASE64_STANDARD.decode(data).map_err(err)
	}

	/// Runs JavaScript in the page.
	fn eval(&self, js: &str) -> Result<()> {
		self.tab.evaluate(js, true).map(|_| ()).map_err(err)
	}

	/// Stops animations and waits for the fonts, for a screenshot. `css` is
	/// added to the page too.
	pub(crate) fn stabilize(&self, css: &str) -> Result<()> {
		self.eval(&format!(
			"(async () => {{ \
               const s = document.createElement('style'); \
               s.textContent = {css:?}; \
               document.head.appendChild(s); \
               if (document.fonts) await document.fonts.ready; \
             }})()",
			css = format!("{STABILIZE_CSS} {css}")
		))
	}
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn names_steps_without_their_value() {
		let steps = [
			Step::Fill {
				selector: "#password".into(),
				value: "secret".into(),
			},
			Step::Hover {
				selector: "@menu".into(),
			},
			Step::Press {
				key: "Enter".into(),
			},
		];

		assert_eq!(
			steps.map(|step| step.to_string()),
			["fill #password", "hover @menu", "press Enter"]
		);
	}
}
