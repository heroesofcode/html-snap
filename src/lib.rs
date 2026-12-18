//! # html-snap
//!
//! Visual snapshot tests for HTML pages: give the path of an HTML file and a
//! device, and the test fails if anything on screen changed.
//!
//! ```no_run
//! use html_snap::{assert_page_snapshot, Device};
//!
//! #[test]
//! fn home_desktop() {
//!     assert_page_snapshot("site/index.html", Device::Desktop);
//! }
//!
//! #[test]
//! fn home_mobile() {
//!     assert_page_snapshot("site/index.html", Device::Mobile);
//! }
//! ```
//!
//! The page is rendered in headless Chrome and a screenshot of the whole page is
//! compared pixel by pixel with the one stored in `snapshots/`. A new or changed
//! screenshot is written next to it as `.png.new` (with a `.diff.png` showing
//! the old and new screenshots and the changed pixels side by side) and the test fails. Review them with
//! `cargo html-snap review`, or accept everything by running the tests with
//! `HTML_SNAP_UPDATE=always`.
//!
//! To test the page's markup, text, CSS and JavaScript instead, the same on
//! every system, use [`assert_html_snapshot`]: it fails only when the text
//! snapshot changes, and takes screenshots then to see what changed.

mod browser;
mod error;
mod finder;
mod html;
mod page;
mod panel;
pub mod review;
mod settings;
mod visual;

pub use browser::Device;
pub use error::Error;
pub use error::Result;
pub use html::SNAP_FILE;
pub use html::check_html_snapshot;
pub use html::diff_text;
pub use html::html_snapshot;
pub use html::snapshot_dir;
pub use page::PageCheck;
pub use page::Screenshot;
pub use page::assert_html_snapshot;
pub use page::assert_page_snapshot;
pub use page::check_page;
pub use page::check_page_screenshot;
pub use page::screenshot;
pub use settings::UpdateMode;
