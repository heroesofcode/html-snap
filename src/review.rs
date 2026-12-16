//! Finding, diffing, accepting and rejecting pending snapshots.
//! Used by the `cargo html-snap` CLI.

use std::fmt::Write;
use std::fs;
use std::io::IsTerminal;
use std::path::Path;
use std::path::PathBuf;

use similar::ChangeTag;
use similar::TextDiff;

use crate::Result;
use crate::dom::HTML_EXT;
use crate::dom::read_snapshot;
use crate::error::IoContext;
use crate::visual::DIFF_SUFFIX;
use crate::visual::PNG_EXT;
use crate::visual::with_suffix;

const SKIP_DIRS: &[&str] = &["target", ".git", "node_modules"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
	Html,
	Image,
}

/// A `.new` file waiting to be accepted or rejected.
#[derive(Debug, Clone)]
pub struct Pending {
	pub kind: Kind,
	/// The snapshot it would replace (may not exist yet).
	pub snapshot: PathBuf,
	/// The `.new` file.
	pub pending: PathBuf,
}

impl Pending {
	/// For images: the `.diff.png` written next to the snapshot.
	pub fn diff_image(&self) -> Option<PathBuf> {
		if self.kind != Kind::Image {
			return None;
		}
		let s = self.snapshot.to_str()?;
		let base = s.strip_suffix(&format!(".{PNG_EXT}"))?;
		Some(with_suffix(Path::new(base), DIFF_SUFFIX))
	}

	/// Replaces the snapshot with the pending file.
	pub fn accept(&self) -> Result<()> {
		fs::rename(&self.pending, &self.snapshot).at(&self.pending)?;
		self.remove_diff_image();
		Ok(())
	}

	/// Deletes the pending file.
	pub fn reject(&self) -> Result<()> {
		fs::remove_file(&self.pending).at(&self.pending)?;
		self.remove_diff_image();
		Ok(())
	}

	/// A human-readable description of the change.
	pub fn describe(&self) -> String {
		match self.kind {
			Kind::Html => {
				let old = read_snapshot(&self.snapshot).unwrap_or_default();
				let new = read_snapshot(&self.pending).unwrap_or_default();
				render_diff(&old, &new)
			}
			Kind::Image => {
				let mut out = format!("new image: {}\n", self.pending.display());
				if self.snapshot.exists() {
					let _ = writeln!(out, "old image: {}", self.snapshot.display());
				}
				if let Some(diff) = self.diff_image().filter(|p| p.exists()) {
					let _ = writeln!(out, "diff:      {}", diff.display());
				}
				out
			}
		}
	}

	fn remove_diff_image(&self) {
		if let Some(diff) = self.diff_image() {
			let _ = fs::remove_file(diff);
		}
	}
}

/// Recursively finds pending snapshots under `root`, skipping `target`, `.git`
/// and `node_modules`.
pub fn find_pending(root: &Path) -> Result<Vec<Pending>> {
	let mut found = Vec::new();
	walk(root, &mut found)?;
	found.sort_by(|a, b| a.pending.cmp(&b.pending));
	Ok(found)
}

fn walk(dir: &Path, found: &mut Vec<Pending>) -> Result<()> {
	for entry in fs::read_dir(dir).at(dir)? {
		let entry = entry.at(dir)?;
		let path = entry.path();
		let file_type = entry.file_type().at(&path)?;
		let name = entry.file_name().to_string_lossy().into_owned();

		if file_type.is_dir() {
			if !SKIP_DIRS.contains(&name.as_str()) {
				walk(&path, found)?;
			}
			continue;
		}

		let kind = if name.ends_with(&format!(".{HTML_EXT}.new")) {
			Kind::Html
		} else if name.ends_with(&format!(".{PNG_EXT}.new")) {
			Kind::Image
		} else {
			continue;
		};
		let snapshot = path.with_file_name(name.strip_suffix(".new").unwrap_or(&name));
		found.push(Pending {
			kind,
			snapshot,
			pending: path,
		});
	}
	Ok(())
}

/// Line diff between two snapshots, with 3 lines of context. Colored when
/// stderr is a terminal and `NO_COLOR` is unset.
pub fn render_diff(old: &str, new: &str) -> String {
	let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
	let diff = TextDiff::from_lines(old, new);
	let mut out = String::new();

	for (i, group) in diff.grouped_ops(3).iter().enumerate() {
		if i > 0 {
			out.push_str("   ...\n");
		}
		for op in group {
			for change in diff.iter_changes(op) {
				let (sign, code) = match change.tag() {
					ChangeTag::Delete => ('-', "\x1b[31m"),
					ChangeTag::Insert => ('+', "\x1b[32m"),
					ChangeTag::Equal => (' ', "\x1b[2m"),
				};
				let line = change.value().trim_end_matches('\n');
				if color {
					let _ = writeln!(out, "{code}{sign}{line}\x1b[0m");
				} else {
					let _ = writeln!(out, "{sign}{line}");
				}
			}
		}
	}
	out
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn finds_accepts_and_rejects() {
		let dir = tempfile::tempdir().unwrap();
		let snaps = dir.path().join("tests/snapshots");
		fs::create_dir_all(&snaps).unwrap();
		fs::create_dir_all(dir.path().join("target")).unwrap();
		fs::write(snaps.join("a.html.snap.new"), "---\n---\n<p>a</p>\n").unwrap();
		fs::write(snaps.join("b.png.new"), b"png").unwrap();
		fs::write(snaps.join("b.diff.png"), b"diff").unwrap();
		fs::write(dir.path().join("target/c.html.snap.new"), "ignored").unwrap();

		let pending = find_pending(dir.path()).unwrap();
		assert_eq!(pending.len(), 2);
		assert_eq!(pending[0].kind, Kind::Html);
		assert_eq!(pending[1].kind, Kind::Image);
		assert_eq!(pending[1].diff_image().unwrap(), snaps.join("b.diff.png"));

		pending[0].accept().unwrap();
		assert!(snaps.join("a.html.snap").exists());
		pending[1].reject().unwrap();
		assert!(!snaps.join("b.png.new").exists());
		assert!(!snaps.join("b.diff.png").exists());
		assert!(find_pending(dir.path()).unwrap().is_empty());
	}

	#[test]
	fn diff_shows_changes() {
		let d = render_diff("<p>1</p>\n<p>x</p>\n", "<p>2</p>\n<p>x</p>\n");
		assert!(d.contains("-<p>1</p>"));
		assert!(d.contains("+<p>2</p>"));
	}
}
