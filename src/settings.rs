use std::path::Path;
use std::path::PathBuf;

/// What to do when a snapshot is missing or does not match, from `HTML_SNAP_UPDATE`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateMode {
	/// Write nothing; just fail.
	No,
	/// Write a `.new` file next to the snapshot for review, and fail.
	New,
	/// Overwrite the snapshot and pass.
	Always,
}

impl UpdateMode {
	/// Reads `HTML_SNAP_UPDATE`; defaults to `No` on CI and `New` elsewhere.
	pub(crate) fn from_env() -> Self {
		match std::env::var("HTML_SNAP_UPDATE").as_deref() {
			Ok("always" | "1" | "true") => Self::Always,
			Ok("new") => Self::New,
			Ok("no" | "0" | "false") => Self::No,
			_ if std::env::var_os("CI").is_some() => Self::No,
			_ => Self::New,
		}
	}
}

/// How strict the screenshot comparison is.
#[derive(Debug, Clone, Default)]
pub(crate) struct VisualSettings {
	/// Max per-channel difference (0-255) for two pixels to count as equal.
	/// 0: any pixel change fails.
	pub(crate) channel_tolerance: u8,
	/// Fraction of pixels (0.0-1.0) allowed to differ before failing.
	pub(crate) max_diff_ratio: f64,
}

/// `snapshots/` next to `file` (as given by `Location::file()`).
pub(crate) fn snapshot_dir_for(manifest: &Path, file: &str) -> PathBuf {
	// `file` is relative to the workspace root, which may be above the crate.
	let source = manifest
		.ancestors()
		.map(|dir| dir.join(file))
		.find(|p| p.exists())
		.unwrap_or_else(|| manifest.join(file));
	source.parent().unwrap_or(manifest).join("snapshots")
}
