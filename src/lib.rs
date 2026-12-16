//! # html-snap
//!
//! Snapshot testing for HTML.
//!
//! Two kinds of snapshots are supported:
//!
//! - **DOM snapshots** ([`assert_html_snapshot!`]): the HTML is parsed, normalized
//!   (sorted attributes, collapsed whitespace, redactions) and pretty-printed, then
//!   compared to a `.html.snap` file stored next to the test.
//! - **Visual snapshots** ([`assert_visual_snapshot!`]): a PNG (usually a browser
//!   screenshot) is compared pixel by pixel to a stored `.png`, with a tolerance.
//!
//! When a snapshot is missing or differs, a `.new` file is written next to it and
//! the test fails. Review pending snapshots with `cargo html-snap review`, or accept
//! everything by running the tests with `HTML_SNAP_UPDATE=always`.
//!
//! The simplest way: give an HTML file and a device, get a DOM snapshot and a
//! full-page screenshot, both strict:
//!
//! ```no_run
//! use html_snap::{assert_page_snapshot, Device};
//!
//! #[test]
//! fn home() {
//!     assert_page_snapshot("site/index.html", Device::Desktop);
//!     assert_page_snapshot("site/index.html", Device::Mobile);
//! }
//! ```
//!
//! For HTML strings, use the macros:
//!
//! ```no_run
//! use html_snap::assert_html_snapshot;
//!
//! #[test]
//! fn renders_card() {
//!     let html = "<div class='card'><h1>Hello</h1></div>";
//!     assert_html_snapshot!(html);
//! }
//! ```
//!
//! ## Getting HTML and screenshots
//!
//! - Static HTML: any string, or [`source::read_file`].
//! - Over HTTP (feature `http`): [`source::fetch`].
//! - Rendered by a real browser, with JavaScript (feature `browser`):
//!   [`browser::Browser`], which gives both the rendered DOM and a screenshot.
//!
//! ## Update modes
//!
//! Controlled by the `HTML_SNAP_UPDATE` environment variable:
//!
//! | value    | behavior                                                        |
//! |----------|-----------------------------------------------------------------|
//! | `new`    | write `.new` files for review (default outside CI)              |
//! | `always` | overwrite snapshots with the new value, test passes             |
//! | `no`     | write nothing, only fail (default when `CI` is set)             |

mod dom;
mod error;
mod macros;
mod normalize;
pub mod review;
mod settings;
pub mod source;
mod visual;

#[cfg(feature = "browser")]
pub mod browser;
#[cfg(feature = "browser")]
mod page;

pub use error::Error;
pub use error::Result;
pub use normalize::normalize_html;
#[cfg(feature = "browser")]
pub use page::Device;
#[cfg(feature = "browser")]
pub use page::assert_page_snapshot;
pub use settings::Settings;
pub use settings::UpdateMode;
pub use settings::VisualSettings;
pub use visual::VisualDiff;
pub use visual::compare_images;

#[doc(hidden)]
pub mod _macro_support {
	pub use crate::dom::assert_html;
	pub use crate::settings::Context;
	pub use crate::visual::assert_visual;
}
