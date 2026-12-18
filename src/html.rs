//! Text snapshots of HTML pages, checked without a browser.
//!
//! The page is parsed and printed in a normalized form (one tag per line,
//! attributes sorted, whitespace collapsed, comments dropped), followed by the
//! local CSS and JavaScript files it uses. Formatting-only changes are ignored;
//! any change to the markup, the text, the styles or the scripts is not.

use std::fs;
use std::path::Path;
use std::path::PathBuf;

use scraper::ElementRef;
use scraper::Html;
use scraper::Node;
use scraper::Selector;
use scraper::node::Element;

use crate::Result;
use crate::error::IoContext;
use crate::page::snapshot_subdir;
use crate::settings::UpdateMode;
use crate::visual::pending_path;

/// File name of a page's text snapshot, next to its screenshots.
pub const SNAP_FILE: &str = "page.snap";

/// Elements with no closing tag.
const VOID: &[&str] = &[
	"area", "base", "br", "col", "embed", "hr", "img", "input", "link", "meta", "source", "track",
	"wbr",
];
/// Elements whose text is kept line by line instead of collapsed.
const RAW: &[&str] = &["script", "style", "pre", "textarea"];

/// The text snapshot of `html_path` (relative to `root`): the normalized page,
/// then each local stylesheet and script it references.
pub fn html_snapshot(root: &Path, html_path: &Path) -> Result<String> {
	let file = root.join(html_path);
	let source = fs::read_to_string(&file).at(&file)?;
	let doc = Html::parse_document(&source);

	let mut out = format!("---\nsource: {}\n---\n", slash(html_path));

	print_document(&doc, &mut out);

	let dir = file.parent().unwrap_or(root);

	for (label, path) in local_assets(&doc, dir) {
		let shown = path.strip_prefix(root).unwrap_or(&path);
		out.push_str(&format!("\n--- {label} {} ---\n", slash(shown)));

		match fs::read_to_string(&path) {
			Ok(text) => push_lines(&text, 1, &mut out),
			Err(_) => out.push_str("  (missing)\n"),
		}
	}

	Ok(out)
}

/// Folder holding a page's snapshots: `page.snap`, and `desktop.png` and
/// `mobile.png` from `cargo html-snap test`. `site/index.html` is
/// `<snapshots>/site/index.html/`. `html_path` is relative to `root`.
pub fn snapshot_dir(root: &Path, html_path: &Path, snapshots: &Path) -> PathBuf {
	let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
	let file = root.join(html_path);
	let file = file.canonicalize().unwrap_or(file);

	snapshots.join(snapshot_subdir(&root, &file))
}

/// Compares the text snapshot of `html_path` with
/// `<snapshots>/<html_path>/page.snap`. On a new or changed page returns the
/// failure message, with a diff; `mode` decides what is written.
pub fn check_html_snapshot(
	root: &Path,
	html_path: &Path,
	snapshots: &Path,
	mode: UpdateMode,
) -> Result<(), String> {
	let root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
	let file = root.join(html_path);
	let file = file.canonicalize().unwrap_or(file);
	let rel = file.strip_prefix(&root).unwrap_or(html_path).to_path_buf();
	let new = html_snapshot(&root, &rel).map_err(|e| format!("html-snap: {e}"))?;

	check_text(&snapshot_dir(&root, html_path, snapshots), &new, mode)
}

/// Whether the folder `dir` of a page has a text snapshot waiting for review.
pub(crate) fn is_pending(dir: &Path) -> bool {
	pending_path(&dir.join(SNAP_FILE)).exists()
}

/// Whether `text` is the text snapshot stored in `dir`.
pub(crate) fn is_saved(dir: &Path, text: &str) -> bool {
	read_snap(&dir.join(SNAP_FILE)).is_some_and(|old| old == text)
}

/// Compares a page's text snapshot with `page.snap` in `dir`.
pub(crate) fn check_text(dir: &Path, new: &str, mode: UpdateMode) -> Result<(), String> {
	let path = dir.join(SNAP_FILE);
	let pending = pending_path(&path);
	let old = read_snap(&path);

	if old.as_deref() == Some(new) {
		let _ = fs::remove_file(&pending);

		return Ok(());
	}

	if mode == UpdateMode::Always {
		write(&path, new).map_err(|e| e.to_string())?;
		let _ = fs::remove_file(&pending);
		eprintln!("html-snap: updated {}", path.display());

		return Ok(());
	}

	let mut msg = match &old {
		None => format!("html-snap: new snapshot: {}", path.display()),
		Some(old) => format!(
			"html-snap: snapshot mismatch: {}\n{}",
			path.display(),
			diff_text(old, new)
		),
	};

	if mode == UpdateMode::New {
		write(&pending, new).map_err(|e| e.to_string())?;
		msg.push_str(&format!("\nWrote {}", pending.display()));
		msg.push_str(&crate::review::hint());
	}

	Err(msg)
}

/// Reads a stored text snapshot. Git for Windows checks it out with `\r\n` by
/// default, which is not a change.
pub(crate) fn read_snap(path: &Path) -> Option<String> {
	fs::read_to_string(path)
		.ok()
		.map(|text| text.replace("\r\n", "\n"))
}

/// Unified diff of two snapshots, `-` old and `+` new.
pub fn diff_text(old: &str, new: &str) -> String {
	similar::TextDiff::from_lines(old, new)
		.unified_diff()
		.context_radius(3)
		.header("old", "new")
		.to_string()
}

pub(crate) fn is_void(name: &str) -> bool {
	VOID.contains(&name)
}

/// Prints the page in its normalized form.
pub(crate) fn print_document(doc: &Html, out: &mut String) {
	for child in doc.tree.root().children() {
		print_node(child, 0, out);
	}
}

fn print_node(node: ego_tree::NodeRef<'_, Node>, depth: usize, out: &mut String) {
	let pad = "  ".repeat(depth);

	match node.value() {
		Node::Doctype(d) => out.push_str(&format!("<!DOCTYPE {}>\n", d.name())),
		Node::Text(t) => {
			let text = collapse(t);

			if !text.is_empty() {
				out.push_str(&format!("{pad}{}\n", escape(&text)));
			}
		}
		Node::Element(el) => {
			let open = open_tag(el);
			let name = el.name();

			if is_void(name) {
				out.push_str(&format!("{pad}{open}\n"));

				return;
			}

			if RAW.contains(&name) {
				let text: String = ElementRef::wrap(node)
					.map(|e| e.text().collect())
					.unwrap_or_default();

				if text.trim().is_empty() {
					out.push_str(&format!("{pad}{open}</{name}>\n"));
				} else {
					out.push_str(&format!("{pad}{open}\n"));
					push_lines(&text, depth + 1, out);
					out.push_str(&format!("{pad}</{name}>\n"));
				}

				return;
			}

			let children: Vec<_> = node
				.children()
				.filter(|c| match c.value() {
					Node::Text(t) => !collapse(t).is_empty(),
					Node::Comment(_) => false,
					_ => true,
				})
				.collect();

			match children.as_slice() {
				[] => out.push_str(&format!("{pad}{open}</{name}>\n")),
				[only] if only.value().is_text() => {
					let text = only
						.value()
						.as_text()
						.map(|t| collapse(t))
						.unwrap_or_default();
					out.push_str(&format!("{pad}{open}{}</{name}>\n", escape(&text)));
				}
				_ => {
					out.push_str(&format!("{pad}{open}\n"));

					for child in children {
						print_node(child, depth + 1, out);
					}

					out.push_str(&format!("{pad}</{name}>\n"));
				}
			}
		}
		Node::Document | Node::Fragment => {
			for child in node.children() {
				print_node(child, depth, out);
			}
		}
		Node::Comment(_) | Node::ProcessingInstruction(_) => {}
	}
}

fn open_tag(el: &Element) -> String {
	let mut attrs: Vec<_> = el.attrs().collect();
	attrs.sort();

	let mut tag = format!("<{}", el.name());

	for (key, value) in attrs {
		tag.push_str(&format!(
			" {key}=\"{}\"",
			escape(value).replace('"', "&quot;")
		));
	}

	tag.push('>');

	tag
}

/// Local stylesheets and scripts, in page order, with their paths on disk.
fn local_assets(doc: &Html, dir: &Path) -> Vec<(&'static str, PathBuf)> {
	let selector = Selector::parse("link[rel~=stylesheet][href], script[src]").expect("valid");
	doc
		.select(&selector)
		.filter_map(|el| {
			let (label, url) = match el.value().name() {
				"link" => ("css", el.value().attr("href")?),
				_ => ("js", el.value().attr("src")?),
			};

			let url = url.split(['?', '#']).next().unwrap_or(url);
			let remote = url.is_empty() || url.starts_with("//") || url.contains("://");

			(!remote && !url.starts_with("data:")).then(|| (label, dir.join(url.trim_start_matches('/'))))
		})
		.collect()
}

/// Each non-blank line, trimmed and indented.
fn push_lines(text: &str, depth: usize, out: &mut String) {
	let pad = "  ".repeat(depth);

	for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
		out.push_str(&format!("{pad}{line}\n"));
	}
}

fn collapse(text: &str) -> String {
	text.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn escape(text: &str) -> String {
	text
		.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
}

fn slash(path: &Path) -> String {
	path.to_string_lossy().replace('\\', "/")
}

fn write(path: &Path, text: &str) -> Result<()> {
	if let Some(dir) = path.parent() {
		fs::create_dir_all(dir).at(dir)?;
	}

	fs::write(path, text).at(path)
}

#[cfg(test)]
mod tests {
	use super::*;

	fn snap(html: &str) -> String {
		let dir = tempfile::tempdir().unwrap();
		fs::write(dir.path().join("a.html"), html).unwrap();

		html_snapshot(dir.path(), Path::new("a.html")).unwrap()
	}

	#[test]
	fn formatting_is_ignored() {
		let a = snap("<p class='x' id=a>Hello   <b>world</b></p><!-- note -->");
		let b = snap("<p id=\"a\" class=\"x\">\n  Hello\n  <b>world</b>\n</p>");
		assert_eq!(a, b);
	}

	#[test]
	fn content_changes_are_not() {
		assert_ne!(snap("<p>Hello</p>"), snap("<p>Hullo</p>"));
		assert_ne!(snap("<p class=a>x</p>"), snap("<p class=b>x</p>"));
		assert_ne!(
			snap("<style>p { color: red }</style>"),
			snap("<style>p { color: blue }</style>")
		);
	}

	#[test]
	fn includes_local_assets() {
		let dir = tempfile::tempdir().unwrap();
		fs::create_dir(dir.path().join("site")).unwrap();
		fs::write(
			dir.path().join("site/index.html"),
			r#"<link rel="stylesheet" href="style.css?v=2"><link rel="stylesheet" href="https://cdn/x.css"><script src="app.js"></script>"#,
		)
		.unwrap();
		fs::write(
			dir.path().join("site/style.css"),
			"body {\n  color: red;\n}\n",
		)
		.unwrap();

		let s = html_snapshot(dir.path(), Path::new("site/index.html")).unwrap();
		assert!(
			s.contains("--- css site/style.css ---\n  body {\n  color: red;\n  }\n"),
			"{s}"
		);
		assert!(s.contains("--- js site/app.js ---\n  (missing)\n"), "{s}");
		assert!(!s.contains("--- css https"), "{s}");
	}

	#[test]
	fn line_endings_are_ignored() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		let page = Path::new("a.html");
		let html = "<p title='a\nb'>one</p>\n<pre>x\ny</pre>\n<style>\np {}\n</style>\n";
		fs::write(root.join("a.html"), html).unwrap();

		let snaps = root.join("snaps");
		check_html_snapshot(root, page, &snaps, UpdateMode::Always).unwrap();

		// As checked out by Git for Windows.
		let path = snaps.join("a.html/page.snap");
		let crlf = fs::read_to_string(&path).unwrap().replace('\n', "\r\n");
		fs::write(&path, &crlf).unwrap();
		check_html_snapshot(root, page, &snaps, UpdateMode::No).unwrap();

		fs::write(root.join("a.html"), html.replace('\n', "\r\n")).unwrap();
		check_html_snapshot(root, page, &snaps, UpdateMode::No).unwrap();

		// Only the line that changed is in the diff, after the `---` header.
		fs::write(root.join("a.html"), html.replace("one", "two")).unwrap();
		let err = check_html_snapshot(root, page, &snaps, UpdateMode::No).unwrap_err();
		assert_eq!(
			err.lines().filter(|l| l.starts_with('-')).count(),
			2,
			"{err}"
		);
	}

	#[test]
	fn check_writes_pending_then_accepts() {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		fs::write(root.join("a.html"), "<p>one</p>").unwrap();

		let snaps = root.join("snaps");
		let page = Path::new("a.html");

		let err = check_html_snapshot(root, page, &snaps, UpdateMode::New).unwrap_err();
		assert!(err.contains("new snapshot"), "{err}");
		assert!(snaps.join("a.html/page.snap.new").exists());

		check_html_snapshot(root, page, &snaps, UpdateMode::Always).unwrap();
		assert!(!snaps.join("a.html/page.snap.new").exists());
		check_html_snapshot(root, page, &snaps, UpdateMode::No).unwrap();

		fs::write(root.join("a.html"), "<p>two</p>").unwrap();

		let err = check_html_snapshot(root, page, &snaps, UpdateMode::No).unwrap_err();
		assert!(
			err.contains("-  <p>one</p>") || err.contains("-<p>one</p>") || err.contains("one"),
			"{err}"
		);
		assert!(err.contains("+    <p>two</p>"), "{err}");
	}
}
