//! Ways to get HTML to snapshot.

use std::path::Path;

use crate::Result;
use crate::error::IoContext;

/// Reads an HTML file.
pub fn read_file(path: impl AsRef<Path>) -> Result<String> {
	let path = path.as_ref();
	std::fs::read_to_string(path).at(path)
}

/// Builds a `file://` URL for a local file, to open it in the browser.
pub fn file_url(path: impl AsRef<Path>) -> Result<String> {
	let path = path.as_ref();
	let abs = path.canonicalize().at(path)?;
	Ok(format!("file://{}", abs.display()))
}

/// Fetches a page's HTML over HTTP, without running JavaScript.
/// Use [`crate::browser::Browser`] for pages rendered client-side.
#[cfg(feature = "http")]
pub fn fetch(url: &str) -> Result<String> {
	ureq::get(url)
		.call()
		.map_err(|e| crate::Error::Http(e.to_string()))?
		.body_mut()
		.read_to_string()
		.map_err(|e| crate::Error::Http(e.to_string()))
}
