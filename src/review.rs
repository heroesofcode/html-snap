//! Finding, accepting and rejecting pending screenshots.
//! Used by the `cargo html-snap` CLI.

use std::fmt::Write;
use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::Result;
use crate::error::IoContext;
use crate::visual::DIFF_SUFFIX;
use crate::visual::PNG_EXT;
use crate::visual::with_suffix;

const SKIP_DIRS: &[&str] = &["target", ".git", "node_modules"];

/// A `.png.new` screenshot or `.snap.new` text snapshot waiting to be accepted
/// or rejected.
#[derive(Debug, Clone)]
pub struct Pending {
	/// The snapshot it would replace (may not exist yet).
	pub snapshot: PathBuf,
	/// The `.new` file.
	pub pending: PathBuf,
}

impl Pending {
	/// The `.diff.png` written next to the snapshot: old, new and changed pixels side by side.
	pub fn diff_image(&self) -> Option<PathBuf> {
		let s = self.snapshot.to_str()?;
		let base = s.strip_suffix(&format!(".{PNG_EXT}"))?;

		Some(with_suffix(Path::new(base), DIFF_SUFFIX))
	}

	/// Replaces the snapshot with the pending screenshot.
	pub fn accept(&self) -> Result<()> {
		fs::rename(&self.pending, &self.snapshot).at(&self.pending)?;
		self.remove_diff_image();

		Ok(())
	}

	/// Deletes the pending screenshot.
	pub fn reject(&self) -> Result<()> {
		fs::remove_file(&self.pending).at(&self.pending)?;
		self.remove_diff_image();

		Ok(())
	}

	/// What changed: the diff for a text snapshot, where to look for a screenshot.
	pub fn describe(&self) -> String {
		if self.snapshot.extension().is_some_and(|e| e == "snap") {
			let old = crate::html::read_snap(&self.snapshot).unwrap_or_default();
			let new = crate::html::read_snap(&self.pending).unwrap_or_default();

			return crate::html::diff_text(&old, &new);
		}

		let mut out = format!("new:  {}\n", self.pending.display());

		if self.snapshot.exists() {
			let _ = writeln!(out, "old:  {}", self.snapshot.display());
		}

		if let Some(diff) = self.diff_image().filter(|p| p.exists()) {
			let _ = writeln!(out, "diff: {}", diff.display());
		}

		out
	}

	fn remove_diff_image(&self) {
		if let Some(diff) = self.diff_image() {
			let _ = fs::remove_file(diff);
		}
	}
}

/// How to review what was just written, with the command being run. Tests, run
/// by `cargo test`, have cargo.
pub(crate) fn hint() -> String {
	let exe = std::env::current_exe().unwrap_or_default();
	let command = match exe.file_stem() {
		Some(name) if name == "html-snap" => "html-snap",
		_ => "cargo html-snap",
	};

	format!("\nRun `{command} review` to accept or reject it.")
}

/// Recursively finds pending screenshots under `root`, skipping `target`, `.git`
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

		if let Some(snapshot) = name
			.strip_suffix(".new")
			.filter(|n| n.ends_with(&format!(".{PNG_EXT}")) || n.ends_with(".snap"))
		{
			found.push(Pending {
				snapshot: path.with_file_name(snapshot),
				pending: path,
			});
		}
	}

	Ok(())
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn finds_accepts_and_rejects() {
		let dir = tempfile::tempdir().unwrap();
		let snaps = dir.path().join("tests/snapshots/page.html");
		fs::create_dir_all(&snaps).unwrap();
		fs::create_dir_all(dir.path().join("target")).unwrap();
		fs::write(snaps.join("desktop.png.new"), b"png").unwrap();
		fs::write(snaps.join("mobile.png.new"), b"png").unwrap();
		fs::write(snaps.join("mobile.diff.png"), b"diff").unwrap();
		fs::write(snaps.join("page.snap.new"), b"<p>x</p>\n").unwrap();
		fs::write(dir.path().join("target/x.png.new"), b"ignored").unwrap();

		let pending = find_pending(dir.path()).unwrap();
		assert_eq!(pending.len(), 3);
		assert_eq!(
			pending[1].diff_image().unwrap(),
			snaps.join("mobile.diff.png")
		);
		assert!(pending[2].describe().contains("+<p>x</p>"));
		pending[2].accept().unwrap();
		assert!(snaps.join("page.snap").exists());

		pending[0].accept().unwrap();
		assert!(snaps.join("desktop.png").exists());
		pending[1].reject().unwrap();
		assert!(!snaps.join("mobile.png.new").exists());
		assert!(!snaps.join("mobile.diff.png").exists());
		assert!(find_pending(dir.path()).unwrap().is_empty());
	}
}
