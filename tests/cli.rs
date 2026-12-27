//! The two commands do the same, each under its own name. A browser is used for
//! the screenshots if there is one, but is not needed.
#![cfg(feature = "cli")]

mod server;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;

use image::Rgb;
use image::RgbImage;

fn test_command(root: &Path, args: &[&str], update: &str) -> Command {
	let mut cmd = Command::new(env!("CARGO_BIN_EXE_html-snap"));
	cmd
		.args(["test", "-d", "desktop"])
		.args(args)
		.current_dir(root)
		.env("HTML_SNAP_UPDATE", update);
	cmd
}

fn run_test(mut cmd: Command) -> (bool, String) {
	let out = cmd.output().unwrap();
	let text =
		String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);

	(out.status.success(), text)
}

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
		assert!(text.contains("--visual"), "{text}");
	}
}

#[test]
fn visual_requires_a_browser_even_when_text_matches() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let html = root.join("page.html");
	std::fs::write(&html, "<p>Sample</p>").unwrap();
	let run = |args: &[&str]| {
		let mut cmd = test_command(root, args, "no");
		cmd.env("CHROME", &html);
		run_test(cmd)
	};

	let (ok, text) = run(&["--accept"]);
	assert!(ok && text.contains("screenshots skipped"), "{text}");
	let (ok, text) = run(&[]);
	assert!(ok && !text.contains("screenshots skipped"), "{text}");
	let (ok, text) = run(&["--visual"]);
	assert!(
		!ok && text.contains("--visual requires screenshots"),
		"{text}"
	);
}

#[test]
#[ignore = "needs a browser"]
fn visual_fails_when_only_an_image_changes() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(root.join("page.html"), "<img src='image.png' alt='Sample'>").unwrap();
	let image = root.join("image.png");
	RgbImage::from_pixel(40, 40, Rgb([255, 0, 0]))
		.save(&image)
		.unwrap();

	let run = |args: &[&str], update| run_test(test_command(root, args, update));
	let snapshots = root.join("tests/snapshots/page.html");

	let (ok, text) = run(&["--visual", "--accept"], "no");
	assert!(ok, "{text}");
	let baseline = std::fs::read(snapshots.join("desktop.png")).unwrap();

	RgbImage::from_pixel(40, 40, Rgb([0, 0, 255]))
		.save(image)
		.unwrap();

	let (ok, text) = run(&[], "no");
	assert!(ok, "{text}");
	assert!(!snapshots.join("desktop.diff.png").exists());

	let (ok, text) = run(&["--visual"], "no");
	assert!(!ok && text.contains("visual snapshot mismatch"), "{text}");
	assert!(snapshots.join("desktop.diff.png").is_file(), "{text}");
	assert!(!snapshots.join("page.snap.new").exists());
	assert!(!snapshots.join("desktop.png.new").exists());
	assert_eq!(
		std::fs::read(snapshots.join("desktop.png")).unwrap(),
		baseline
	);

	let (ok, text) = run(&["--visual"], "new");
	assert!(!ok && snapshots.join("desktop.png.new").is_file(), "{text}");

	let (ok, text) = run(&["--visual", "--accept"], "no");
	assert!(ok, "{text}");
	assert!(!snapshots.join("desktop.diff.png").exists());
	assert!(!snapshots.join("desktop.png.new").exists());

	let (ok, text) = run(&["--visual"], "no");
	assert!(ok, "{text}");
}

#[test]
#[ignore = "needs a browser"]
fn visual_checks_urls_and_scenarios_with_matching_text() {
	let blue = Arc::new(AtomicBool::new(false));
	let color = Arc::clone(&blue);
	let origin = server::serve(move |path| match path {
		"/image.svg" => {
			let fill = if color.load(Ordering::Relaxed) {
				"blue"
			} else {
				"red"
			};
			(
				"200 OK",
				"image/svg+xml",
				format!(
					"<svg xmlns='http://www.w3.org/2000/svg' width='40' height='40'><rect width='40' height='40' fill='{fill}'/></svg>"
				),
			)
		}
		_ => (
			"200 OK",
			"text/html",
			"<img src='/image.svg' alt='Sample'>".into(),
		),
	});
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("html-snap.toml"),
		format!("url = '{origin}/'\ncrawl = false\n[[scenario]]\nname = 'image'\npage = '/'\nsteps = [{{ wait-for = 'img' }}]\n"),
	)
	.unwrap();
	let run = |args: &[&str]| run_test(test_command(root, args, "no"));

	let (ok, text) = run(&["--visual", "--accept"]);
	assert!(ok && text.contains("2 passed, 0 failed"), "{text}");
	blue.store(true, Ordering::Relaxed);

	let (ok, text) = run(&[]);
	assert!(ok && text.contains("2 passed, 0 failed"), "{text}");

	let (ok, text) = run(&["--visual"]);
	assert!(!ok && text.contains("0 passed, 2 failed"), "{text}");
	for folder in ["_url", "_scenario/image"] {
		let snapshot = root.join("tests/snapshots").join(folder);
		assert!(snapshot.join("desktop.diff.png").is_file(), "{text}");
	}
}
