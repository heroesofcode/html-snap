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
/// Works with Unix and Windows paths; special characters are percent-encoded.
pub fn file_url(path: impl AsRef<Path>) -> Result<String> {
	let path = path.as_ref();
	let abs = path.canonicalize().at(path)?;
	Ok(path_to_file_url(&abs.to_string_lossy()))
}

/// Converts an absolute path string to a `file://` URL.
fn path_to_file_url(path: &str) -> String {
	// Windows `canonicalize` returns verbatim paths: `\\?\C:\dir`, `\\?\UNC\server\share`.
	let path = if let Some(unc) = path.strip_prefix(r"\\?\UNC\") {
		format!(r"\\{unc}")
	} else {
		path.strip_prefix(r"\\?\").unwrap_or(path).to_string()
	};
	let path = path.replace('\\', "/");

	let path = if let Some(unc) = path.strip_prefix("//") {
		// UNC share: the server becomes the URL host.
		format!("//{unc}")
	} else if path.as_bytes().get(1) == Some(&b':') {
		// Drive letter: `C:/dir` -> `/C:/dir`.
		format!("///{path}")
	} else {
		format!("//{path}")
	};
	format!("file:{}", percent_encode(&path))
}

fn percent_encode(s: &str) -> String {
	let mut out = String::with_capacity(s.len());
	for b in s.bytes() {
		match b {
			b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' | b'/' | b':' => {
				out.push(b as char)
			}
			_ => out.push_str(&format!("%{b:02X}")),
		}
	}
	out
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

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn unix_paths() {
		assert_eq!(
			path_to_file_url("/home/me/site/index.html"),
			"file:///home/me/site/index.html"
		);
		assert_eq!(
			path_to_file_url("/tmp/my site/ção.html"),
			"file:///tmp/my%20site/%C3%A7%C3%A3o.html"
		);
	}

	#[test]
	fn windows_paths() {
		assert_eq!(
			path_to_file_url(r"\\?\C:\Users\me\index.html"),
			"file:///C:/Users/me/index.html"
		);
		assert_eq!(
			path_to_file_url(r"C:\My Site\a.html"),
			"file:///C:/My%20Site/a.html"
		);
		assert_eq!(
			path_to_file_url(r"\\?\UNC\server\share\a.html"),
			"file://server/share/a.html"
		);
	}

	#[test]
	fn file_url_resolves_relative_paths() {
		let url = file_url("tests/fixtures/counter.html").unwrap();
		assert!(
			url.starts_with("file:///") && url.ends_with("/tests/fixtures/counter.html"),
			"{url}"
		);
	}
}
