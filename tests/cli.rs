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
fn the_date_applies_to_the_screenshots_of_files() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("page.html"),
		"<body><script>document.body.style.background = \
		 new Date().toISOString().startsWith('2001-02-03') ? 'red' : 'blue'</script>",
	)
	.unwrap();
	let date = |day: &str| {
		std::fs::write(root.join("html-snap.toml"), format!("date = '{day}'\n")).unwrap();
	};
	let run = |args: &[&str]| run_test(test_command(root, args, "no"));

	date("2001-02-03");
	let (ok, text) = run(&["--visual", "--accept"]);
	assert!(ok, "{text}");
	let png = root.join("tests/snapshots/page.html/desktop.png");
	let image = image::open(png).unwrap().to_rgb8();
	assert_eq!(image.get_pixel(5, 5), &Rgb([255, 0, 0]));

	// Also with the page given by its path.
	let (ok, text) = run(&["--visual", "page.html"]);
	assert!(ok, "{text}");

	date("2001-02-04");
	let (ok, text) = run(&["--visual"]);
	assert!(!ok && text.contains("visual snapshot mismatch"), "{text}");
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

#[test]
fn report_shows_what_changed_and_is_not_a_page() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let html = root.join("page.html");
	std::fs::write(&html, "<p>Before</p>").unwrap();
	std::fs::write(root.join("same.html"), "<p>Same</p>").unwrap();
	let run = |args: &[&str]| {
		let mut cmd = test_command(root, args, "no");
		// Not a browser: only the text is checked.
		cmd.env("CHROME", &html);
		run_test(cmd)
	};

	let read = || std::fs::read_to_string(root.join("out/report.html")).unwrap();

	let (ok, text) = run(&["--accept"]);
	assert!(ok, "{text}");
	std::fs::write(&html, "<p>After & <b>more</b></p>").unwrap();

	let (ok, text) = run(&["--report", "out/report.html"]);
	assert!(!ok && text.contains("Report: "), "{text}");
	let report = read();
	assert!(report.contains("1 failed, 1 passed"), "{report}");
	assert!(
		report.contains("page.html <span class=\"failed\">"),
		"{report}"
	);
	assert!(report.contains("&lt;p&gt;Before&lt;/p&gt;"), "{report}");
	assert!(!report.contains("<b>more</b>"), "{report}");
	assert!(report.contains("<li>same.html</li>"), "{report}");

	// The report of the last run is replaced, and never checked as a page.
	std::fs::write(&html, "<p>Before</p>").unwrap();
	let (ok, text) = run(&["--report", "out/report.html"]);
	assert!(ok && text.contains("2 passed, 0 failed"), "{text}");
	assert!(read().contains("0 failed, 2 passed"));
	let (ok, text) = run(&[]);
	assert!(ok && text.contains("2 passed, 0 failed"), "{text}");
}

#[test]
fn report_never_overwrites_a_page() {
	let dir = tempfile::tempdir().unwrap();
	let page = dir.path().join("page.html");
	std::fs::write(&page, "<p>Sample</p>").unwrap();

	let (ok, text) = run_test(test_command(dir.path(), &["--report", "page.html"], "no"));
	assert!(!ok && text.contains("is not a report"), "{text}");
	assert_eq!(std::fs::read_to_string(page).unwrap(), "<p>Sample</p>");
}

#[test]
#[ignore = "needs a browser"]
fn report_groups_images_by_page_scenario_and_device() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let html = root.join("page.html");
	std::fs::write(&html, "<p>Before</p>").unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		"[[scenario]]\nname = 'flow'\npage = '/page.html'\nsteps = [{ checkpoint = 'first' }]\n",
	)
	.unwrap();
	let run = |args: &[&str]| run_test(test_command(root, args, "no"));
	let images = |html: &str| html.matches("src=\"data:image/png;base64,").count();
	let read = || std::fs::read_to_string(root.join("report.html")).unwrap();
	let args = ["-d", "mobile", "--report", "report.html"];

	// New snapshots are not saved on CI: the report has their images.
	let (ok, text) = run(&args);
	assert!(!ok, "{text}");
	let report = read();
	assert_eq!(images(&report), 6, "{text}");
	assert!(report.contains("desktop: new screenshot"));

	let (ok, text) = run(&["-d", "mobile", "--accept"]);
	assert!(ok, "{text}");
	std::fs::write(&html, "<p>After</p>").unwrap();

	let (ok, text) = run(&args);
	assert!(!ok, "{text}");
	let report = read();
	assert_eq!(images(&report), 6, "{text}");
	assert!(report.contains("mobile: reference, failure and difference"));

	let order = [
		"<h2>Pages</h2>",
		"<h5>desktop</h5>",
		"<h5>mobile</h5>",
		"<h2>Scenarios</h2>",
		"<h4>Checkpoint: first</h4>",
		"<h4>End of the scenario</h4>",
	]
	.map(|part| report.find(part).unwrap_or_else(|| panic!("no {part}")));
	assert!(order.is_sorted(), "{order:?}");
}

#[test]
#[ignore = "needs a browser"]
fn report_shows_the_step_that_failed() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(root.join("page.html"), "<p hidden id='a'>Sample</p>").unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		"[[scenario]]\nname = 'broken'\npage = '/page.html'\nsteps = [{ press = 'NoSuchKey' }]\n",
	)
	.unwrap();

	let (ok, text) = run_test(test_command(
		root,
		&["--scenario", "broken", "--report", "report.html"],
		"no",
	));
	assert!(!ok, "{text}");
	let report =
		std::fs::read_to_string(root.join("report.html")).unwrap_or_else(|e| panic!("{e}: {text}"));
	assert!(report.contains("NoSuchKey"), "{report}");
}
