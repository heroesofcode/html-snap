//! The two commands do the same, each under its own name. A browser is used for
//! the screenshots if there is one, but is not needed.
#![cfg(feature = "cli")]

use std::process::Command;

#[test]
fn commands_call_themselves_by_their_name() {
	for (exe, first, name) in [
		(env!("CARGO_BIN_EXE_html-snap"), None, "html-snap"),
		(
			env!("CARGO_BIN_EXE_cargo-html-snap"),
			Some("html-snap"),
			"cargo html-snap",
		),
	] {
		let dir = tempfile::tempdir().unwrap();
		std::fs::write(dir.path().join("a.html"), "<p>a</p>").unwrap();

		let run = |args: &[&str]| {
			let out = Command::new(exe)
				.args(first)
				.args(args)
				.current_dir(dir.path())
				.env("HTML_SNAP_UPDATE", "new")
				.output()
				.unwrap();

			(
				out.status.success(),
				String::from_utf8_lossy(&out.stdout).into_owned(),
			)
		};

		let (ok, text) = run(&["test"]);
		assert!(!ok, "{text}");
		assert!(text.contains(&format!("Run `{name} review`")), "{text}");

		let (ok, text) = run(&["test", "--help"]);
		assert!(ok, "{text}");
		assert!(text.contains(&format!("Usage: {name} test")), "{text}");
	}
}
