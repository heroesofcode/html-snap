use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;
use std::path::PathBuf;

use regex::Regex;

/// What to do when a snapshot is missing or does not match.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateMode {
	/// Write nothing; just fail.
	No,
	/// Write a `.new` file next to the snapshot for review, and fail.
	New,
	/// Overwrite the snapshot and pass.
	Always,
}

impl UpdateMode {
	/// Reads `HTML_SNAP_UPDATE`; defaults to `No` on CI and `New` elsewhere.
	pub fn from_env() -> Self {
		match std::env::var("HTML_SNAP_UPDATE").as_deref() {
			Ok("always" | "1" | "true") => Self::Always,
			Ok("new") => Self::New,
			Ok("no" | "0" | "false") => Self::No,
			_ if std::env::var_os("CI").is_some() => Self::No,
			_ => Self::New,
		}
	}
}

/// Options for DOM snapshots.
#[derive(Debug, Clone, Default)]
pub struct Settings {
	/// Attribute names to drop. A trailing `*` matches a prefix (`data-v-*`).
	pub ignore_attributes: Vec<String>,
	/// Elements matching these selectors are removed entirely.
	pub remove_selectors: Vec<String>,
	/// Elements matching these selectors keep their tag and attributes, but
	/// their content is replaced by `[redacted]`.
	pub redact_selectors: Vec<String>,
	/// Regex replacements applied to every attribute value.
	pub attribute_redactions: Vec<(Regex, String)>,
	/// Regex replacements applied to every text node.
	pub text_redactions: Vec<(Regex, String)>,
	/// Keep HTML comments (dropped by default).
	pub keep_comments: bool,
	/// Override where snapshots are stored (default: `snapshots/` next to the test file).
	pub snapshot_dir: Option<PathBuf>,
	/// Override `HTML_SNAP_UPDATE`.
	pub update_mode: Option<UpdateMode>,
}

impl Settings {
	pub fn new() -> Self {
		Self::default()
	}

	pub fn ignore_attribute(mut self, name: impl Into<String>) -> Self {
		self.ignore_attributes.push(name.into());
		self
	}

	pub fn remove(mut self, selector: impl Into<String>) -> Self {
		self.remove_selectors.push(selector.into());
		self
	}

	pub fn redact(mut self, selector: impl Into<String>) -> Self {
		self.redact_selectors.push(selector.into());
		self
	}

	/// Replace matches of `pattern` in attribute values. Panics on an invalid regex.
	pub fn redact_attribute_values(mut self, pattern: &str, replacement: impl Into<String>) -> Self {
		let re = Regex::new(pattern).expect("invalid regex");
		self.attribute_redactions.push((re, replacement.into()));
		self
	}

	/// Replace matches of `pattern` in text. Panics on an invalid regex.
	pub fn redact_text(mut self, pattern: &str, replacement: impl Into<String>) -> Self {
		let re = Regex::new(pattern).expect("invalid regex");
		self.text_redactions.push((re, replacement.into()));
		self
	}

	pub fn keep_comments(mut self, keep: bool) -> Self {
		self.keep_comments = keep;
		self
	}

	pub fn snapshot_dir(mut self, dir: impl Into<PathBuf>) -> Self {
		self.snapshot_dir = Some(dir.into());
		self
	}

	pub fn update_mode(mut self, mode: UpdateMode) -> Self {
		self.update_mode = Some(mode);
		self
	}
}

/// Options for visual snapshots.
#[derive(Debug, Clone)]
pub struct VisualSettings {
	/// Max per-channel difference (0-255) for two pixels to count as equal.
	/// Default 0: any pixel change fails.
	pub channel_tolerance: u8,
	/// Fraction of pixels (0.0-1.0) allowed to differ before failing.
	pub max_diff_ratio: f64,
	pub snapshot_dir: Option<PathBuf>,
	pub update_mode: Option<UpdateMode>,
}

impl Default for VisualSettings {
	fn default() -> Self {
		Self {
			channel_tolerance: 0,
			max_diff_ratio: 0.0,
			snapshot_dir: None,
			update_mode: None,
		}
	}
}

impl VisualSettings {
	pub fn new() -> Self {
		Self::default()
	}

	pub fn channel_tolerance(mut self, tolerance: u8) -> Self {
		self.channel_tolerance = tolerance;
		self
	}

	pub fn max_diff_ratio(mut self, ratio: f64) -> Self {
		self.max_diff_ratio = ratio;
		self
	}

	pub fn snapshot_dir(mut self, dir: impl Into<PathBuf>) -> Self {
		self.snapshot_dir = Some(dir.into());
		self
	}

	pub fn update_mode(mut self, mode: UpdateMode) -> Self {
		self.update_mode = Some(mode);
		self
	}
}

/// Where an assertion was called from. Built by the macros.
#[doc(hidden)]
#[derive(Debug, Clone)]
pub struct Context {
	pub manifest_dir: &'static str,
	pub file: &'static str,
	pub module_path: &'static str,
	pub function: &'static str,
	pub name: Option<&'static str>,
}

thread_local! {
		static AUTO_NAME_COUNTER: RefCell<HashMap<String, usize>> = RefCell::new(HashMap::new());
}

impl Context {
	/// Snapshot base name, e.g. `my_crate__tests__renders_card`.
	pub(crate) fn snapshot_name(&self) -> String {
		let module = self.module_path.replace("::", "__");
		match self.name {
			Some(name) => format!("{module}__{name}"),
			None => {
				// Several unnamed snapshots in one test get -2, -3, ...
				let base = format!("{module}__{}", self.function);
				let n = AUTO_NAME_COUNTER.with(|c| {
					let mut c = c.borrow_mut();
					let n = c.entry(base.clone()).or_insert(0);
					*n += 1;
					*n
				});
				if n == 1 { base } else { format!("{base}-{n}") }
			}
		}
	}

	/// `snapshots/` next to the calling source file.
	pub(crate) fn default_snapshot_dir(&self) -> PathBuf {
		snapshot_dir_for(Path::new(self.manifest_dir), self.file)
	}

	pub(crate) fn relative_source(&self) -> &str {
		self.file
	}
}

/// `snapshots/` next to `file` (as given by `file!()` or `Location::file()`).
pub(crate) fn snapshot_dir_for(manifest: &Path, file: &str) -> PathBuf {
	// `file!()` is relative to the workspace root, which may be above the crate.
	let source = manifest
		.ancestors()
		.map(|dir| dir.join(file))
		.find(|p| p.exists())
		.unwrap_or_else(|| manifest.join(file));
	source.parent().unwrap_or(manifest).join("snapshots")
}

/// Name of the enclosing function. Internal.
#[doc(hidden)]
#[macro_export]
macro_rules! _function_name {
	() => {{
		fn f() {}
		fn type_name_of<T>(_: T) -> &'static str {
			::std::any::type_name::<T>()
		}
		let mut name = type_name_of(f).strip_suffix("::f").unwrap_or("");
		while let Some(rest) = name.strip_suffix("::{{closure}}") {
			name = rest;
		}
		name.rsplit("::").next().unwrap_or(name)
	}};
}
