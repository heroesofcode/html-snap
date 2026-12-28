//! # html-snap
//!
//! Snapshot tests for HTML pages: give the path of an HTML file, and the test
//! fails if the page changed.
//!
//! ```no_run
//! use html_snap::assert_snapshot;
//!
//! #[test]
//! fn home() {
//!     assert_snapshot("site/index.html");
//! }
//! ```
//!
//! The page's markup, text, CSS and JavaScript are compared with the text
//! snapshot stored in `snapshots/`, the same on every system. When the page is
//! new or changed, screenshots on desktop and mobile are taken too, with a
//! `.diff.png` showing what changed on screen. Without a Chromium-based browser,
//! only the text snapshot is checked.
//!
//! Review the changes with `cargo html-snap review`, or accept everything by
//! running the tests with `HTML_SNAP_UPDATE=always`.

mod browser;
mod error;
mod finder;
mod html;
mod page;
mod panel;
#[doc(hidden)]
pub mod project;
pub mod review;
mod settings;
mod url;
mod visual;

pub use browser::Device;
pub use browser::Step;
pub use error::Error;
pub use error::Result;
pub use html::SNAP_FILE;
pub use html::check_html_snapshot;
pub use html::diff_text;
pub use html::html_snapshot;
pub use html::snapshot_dir;
#[doc(hidden)]
pub use page::ChangeImage;
pub use page::PageCheck;
pub use page::Screenshot;
pub use page::assert_scenarios;
pub use page::assert_snapshot;
pub use page::check_page;
pub use page::check_page_screenshot;
pub use page::check_page_with_screenshots;
pub use page::screenshot;
pub use settings::UpdateMode;
pub use url::Scenario;
pub use url::UrlCheck;
pub use url::UrlChecker;
pub use url::scenario_snapshot_dir;
pub use url::url_snapshot_dir;
