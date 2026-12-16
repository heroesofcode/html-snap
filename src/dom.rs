use std::fs;
use std::path::Path;
use std::path::PathBuf;

use crate::Settings;
use crate::UpdateMode;
use crate::error::IoContext;
use crate::normalize_html;
use crate::review::render_diff;
use crate::settings::Context;

pub(crate) const HTML_EXT: &str = "html.snap";

/// Backs [`assert_html_snapshot!`](crate::assert_html_snapshot). Panics on mismatch.
#[track_caller]
pub fn assert_html(ctx: Context, html: &str, settings: &Settings) {
	let normalized = match normalize_html(html, settings) {
		Ok(n) => n,
		Err(e) => panic!("html-snap: could not normalize HTML: {e}"),
	};
	let dir = settings
		.snapshot_dir
		.clone()
		.unwrap_or_else(|| ctx.default_snapshot_dir());
	let path = dir.join(format!("{}.{HTML_EXT}", ctx.snapshot_name()));
	let mode = settings.update_mode.unwrap_or_else(UpdateMode::from_env);

	if let Err(msg) = check(&path, ctx.relative_source(), &normalized, mode) {
		panic!("{msg}");
	}
}

pub(crate) fn check(
	path: &Path,
	source: &str,
	normalized: &str,
	mode: UpdateMode,
) -> Result<(), String> {
	let pending = pending_path(path);
	let old = read_snapshot(path);

	if old.as_deref() == Some(normalized) {
		let _ = fs::remove_file(&pending);
		return Ok(());
	}

	if mode == UpdateMode::Always {
		write_snapshot(path, source, normalized).map_err(|e| e.to_string())?;
		let _ = fs::remove_file(&pending);
		eprintln!("html-snap: updated {}", path.display());
		return Ok(());
	}

	let mut msg = match &old {
		Some(old) => format!(
			"html-snap: snapshot mismatch: {}\n\n{}",
			path.display(),
			render_diff(old, normalized)
		),
		None => format!(
			"html-snap: new snapshot: {}\n\n{}",
			path.display(),
			render_diff("", normalized)
		),
	};
	if mode == UpdateMode::New {
		write_snapshot(&pending, source, normalized).map_err(|e| e.to_string())?;
		msg.push_str(&format!(
			"\nWrote {}\nRun `cargo html-snap review` to accept or reject it.",
			pending.display()
		));
	}
	Err(msg)
}

pub(crate) fn pending_path(path: &Path) -> PathBuf {
	let mut s = path.as_os_str().to_owned();
	s.push(".new");
	PathBuf::from(s)
}

/// Reads a snapshot file and returns its body (without the header).
pub(crate) fn read_snapshot(path: &Path) -> Option<String> {
	let content = fs::read_to_string(path).ok()?;
	Some(strip_header(&content).to_string())
}

fn strip_header(content: &str) -> &str {
	content
		.strip_prefix("---\n")
		.and_then(|rest| rest.split_once("\n---\n"))
		.map_or(content, |(_, body)| body)
}

fn write_snapshot(path: &Path, source: &str, body: &str) -> crate::Result<()> {
	if let Some(dir) = path.parent() {
		fs::create_dir_all(dir).at(dir)?;
	}
	fs::write(path, format!("---\nsource: {source}\n---\n{body}")).at(path)
}

#[cfg(test)]
mod tests {
	use super::*;

	#[test]
	fn header_roundtrip() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("a.html.snap");
		write_snapshot(&path, "tests/a.rs", "<p>x</p>\n").unwrap();
		assert_eq!(read_snapshot(&path).unwrap(), "<p>x</p>\n");
	}

	#[test]
	fn modes() {
		let dir = tempfile::tempdir().unwrap();
		let path = dir.path().join("a.html.snap");
		let pending = pending_path(&path);

		// Missing snapshot, mode=no: fails, writes nothing.
		assert!(check(&path, "s", "<p>1</p>\n", UpdateMode::No).is_err());
		assert!(!path.exists() && !pending.exists());

		// mode=new: fails, writes .new.
		assert!(check(&path, "s", "<p>1</p>\n", UpdateMode::New).is_err());
		assert!(pending.exists() && !path.exists());

		// mode=always: passes, writes snapshot, clears .new.
		assert!(check(&path, "s", "<p>1</p>\n", UpdateMode::Always).is_ok());
		assert!(path.exists() && !pending.exists());

		// Matching: passes.
		assert!(check(&path, "s", "<p>1</p>\n", UpdateMode::No).is_ok());

		// Mismatch: diff in message.
		let err = check(&path, "s", "<p>2</p>\n", UpdateMode::No).unwrap_err();
		assert!(
			err.contains("-<p>1</p>") && err.contains("+<p>2</p>"),
			"{err}"
		);
	}
}
