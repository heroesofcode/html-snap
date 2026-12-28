//! The HTML report of a run: one file, images included, that opens anywhere,
//! such as from the artifacts of a CI run.

use std::fmt::Write;
use std::fs;
use std::io::Read;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use base64::Engine;
use base64::prelude::BASE64_STANDARD;
use html_snap::ChangeImage;
use html_snap::PageCheck;

/// Start of every report. Tells it apart from the pages of the project.
const MARK: &str = "<!DOCTYPE html>\n<!-- html-snap report -->\n";
const STYLE: &str = include_str!("report.css");

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
	Page,
	Scenario,
}

/// One page or scenario that was checked.
struct Entry {
	kind: Kind,
	name: String,
	passed: bool,
	/// The HTML of what is new or changed. Empty if there is nothing to show.
	body: String,
}

pub(crate) struct Report {
	path: PathBuf,
	entries: Vec<Entry>,
}

impl Report {
	/// Starts the report to be written to `path`, removing the one of an
	/// earlier run, so that it is never taken for this one's.
	pub(crate) fn create(path: PathBuf) -> Result<Self> {
		if path.exists() {
			if !is_report(&path) {
				anyhow::bail!(
					"--report would overwrite {}, which is not a report",
					path.display()
				);
			}

			fs::remove_file(&path).with_context(|| format!("could not replace {}", path.display()))?;
		}

		Ok(Self {
			path,
			entries: Vec::new(),
		})
	}

	pub(crate) fn path(&self) -> &Path {
		&self.path
	}

	pub(crate) fn add(&mut self, kind: Kind, name: &str, check: &PageCheck, passed: bool) {
		self.entries.push(Entry {
			kind,
			name: name.to_string(),
			passed,
			body: body(kind, check),
		});
	}

	pub(crate) fn write(&self, notes: &[String]) -> Result<()> {
		if let Some(dir) = self.path.parent() {
			fs::create_dir_all(dir).with_context(|| format!("could not create {}", dir.display()))?;
		}

		fs::write(&self.path, self.html(notes))
			.with_context(|| format!("could not write {}", self.path.display()))
	}

	fn html(&self, notes: &[String]) -> String {
		let failed = self.entries.iter().filter(|e| !e.passed).count();
		let passed = self.entries.len() - failed;
		let mut out = format!(
			"{MARK}<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
			<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n\
			<title>html-snap: {failed} failed, {passed} passed</title>\n\
			<style>\n{STYLE}</style>\n</head>\n<body>\n<main>\n<h1>html-snap report</h1>\n\
			<p class=\"total\"><span class=\"failed\">{failed} failed</span> \
			<span class=\"passed\">{passed} passed</span></p>\n"
		);

		for note in notes {
			let _ = writeln!(out, "<p class=\"note\">{}</p>", escape(note));
		}

		let shown: Vec<_> = self
			.entries
			.iter()
			.enumerate()
			.filter(|(_, e)| !e.passed || !e.body.is_empty())
			.collect();

		if shown.len() > 1 {
			out.push_str("<nav aria-label=\"Changes\">\n<ul>\n");

			for (i, entry) in &shown {
				let _ = writeln!(
					out,
					"<li><a href=\"#check-{i}\">{}</a></li>",
					escape(&entry.name)
				);
			}

			out.push_str("</ul>\n</nav>\n");
		}

		for (kind, title) in [(Kind::Page, "Pages"), (Kind::Scenario, "Scenarios")] {
			if !self.entries.iter().any(|e| e.kind == kind) {
				continue;
			}

			let _ = writeln!(out, "<section>\n<h2>{title}</h2>");

			for (i, entry) in shown.iter().filter(|(_, e)| e.kind == kind) {
				let status = if entry.passed { "passed" } else { "failed" };
				let _ = writeln!(
					out,
					"<article id=\"check-{i}\">\n<h3>{} <span class=\"{status}\">{status}</span></h3>\n{}</article>",
					escape(&entry.name),
					entry.body
				);
			}

			let unchanged: Vec<_> = self
				.entries
				.iter()
				.filter(|e| e.kind == kind && e.passed && e.body.is_empty())
				.collect();

			if !unchanged.is_empty() {
				let _ = writeln!(
					out,
					"<details>\n<summary>{} with nothing to review</summary>\n<ul>",
					unchanged.len()
				);

				for entry in unchanged {
					let _ = writeln!(out, "<li>{}</li>", escape(&entry.name));
				}

				out.push_str("</ul>\n</details>\n");
			}

			out.push_str("</section>\n");
		}

		out.push_str("</main>\n</body>\n</html>\n");

		out
	}
}

/// Whether the file at `path` is a report, by its first bytes.
pub(crate) fn is_report(path: &Path) -> bool {
	let mut start = Vec::new();

	fs::File::open(path)
		.and_then(|file| file.take(MARK.len() as u64).read_to_end(&mut start))
		.is_ok_and(|_| start == MARK.as_bytes())
}

fn body(kind: Kind, check: &PageCheck) -> String {
	let mut out = String::new();

	// An error of the check itself, such as a step that cannot be done.
	if let Err(msg) = &check.text
		&& check.changes.iter().all(|c| c.text.is_none())
	{
		push_message(msg, &mut out);
	}

	if let Some(e) = &check.browser_error {
		push_message(&format!("No screenshots: {e}"), &mut out);
	}

	for change in &check.changes {
		match &change.checkpoint {
			Some(name) => {
				let _ = writeln!(out, "<h4>Checkpoint: {}</h4>", escape(name));
			}
			None if kind == Kind::Scenario => out.push_str("<h4>End of the scenario</h4>\n"),
			None => {}
		}

		if let Some(text) = &change.text {
			push_message(text, &mut out);
		}

		for shot in &change.screenshots {
			let device = shot.device.name();
			let _ = writeln!(out, "<section class=\"device\">\n<h5>{device}</h5>");
			push_message(&shot.message, &mut out);

			match &shot.image {
				Some(ChangeImage::Diff(path)) => match fs::read(path) {
					Ok(png) => push_image(
						&png,
						&format!("{device}: reference, failure and difference side by side"),
						&mut out,
					),
					Err(e) => push_message(&format!("Could not read {}: {e}", path.display()), &mut out),
				},
				Some(ChangeImage::New(png)) => {
					push_image(png, &format!("{device}: new screenshot"), &mut out);
				}
				None => {}
			}

			out.push_str("</section>\n");
		}
	}

	out
}

/// A message, with the lines of a diff in color.
fn push_message(message: &str, out: &mut String) {
	out.push_str("<pre>");

	for line in message.trim().lines() {
		let class = match line.as_bytes().first() {
			Some(b'+') => "added",
			Some(b'-') => "removed",
			Some(b'@') => "hunk",
			_ => "",
		};

		if class.is_empty() {
			let _ = writeln!(out, "{}", escape(line));
		} else {
			let _ = writeln!(out, "<span class=\"{class}\">{}</span>", escape(line));
		}
	}

	out.push_str("</pre>\n");
}

/// An image that fits the page, and has its real size when checked.
fn push_image(png: &[u8], alt: &str, out: &mut String) {
	let _ = writeln!(
		out,
		"<label class=\"shot\"><input type=\"checkbox\"> Actual size\n\
		<span><img alt=\"{}\" src=\"data:image/png;base64,{}\"></span></label>",
		escape(alt),
		BASE64_STANDARD.encode(png)
	);
}

fn escape(text: &str) -> String {
	text
		.replace('&', "&amp;")
		.replace('<', "&lt;")
		.replace('>', "&gt;")
		.replace('"', "&quot;")
}
