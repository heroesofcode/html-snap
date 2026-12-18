//! Runs `cargo html-snap test` on a small site, following its links. Needs a
//! Chromium-based browser and the `cli` feature. Run with `mise test-screenshot`.
#![cfg(feature = "cli")]

mod server;

use std::path::Path;
use std::process::Command;

fn site() -> String {
	server::serve(|path| {
		let body = match path {
			"/" => {
				"<a href='about/'>About</a> <a href='/shop#top'>Shop</a> <a href='/logout'>Out</a>\
				 <a href='https://example.com/'>Other</a> <a href='/menu.pdf'>Menu</a>\
				 <a href='/file' download>File</a> <div class=ad><a href='/ad'>Ad</a></div>"
			}
			"/about/" => "<a href='../'>Home</a> <a href='team'>Team</a>",
			"/about/team" => "Team",
			// Only drawn by JavaScript.
			"/shop" => {
				"<div id=list></div><script>list.innerHTML = [1, 2, 3, 4, 5]\
				 .map(n => `<a href='/item/${n}'>${n}</a>`).join('')</script>"
			}
			p if p.starts_with("/item/") => "Item",
			_ => return ("404 Not Found", "text/html", "Not found".to_string()),
		};

		("200 OK", "text/html", body.to_string())
	})
}

/// Whether the check passed, and what it printed.
fn run(root: &Path, args: &[&str]) -> (bool, String) {
	let out = Command::new(env!("CARGO_BIN_EXE_cargo-html-snap"))
		.args(["html-snap", "--root"])
		.arg(root)
		.args(["test", "-d", "desktop"])
		.args(args)
		.env("HTML_SNAP_UPDATE", "no")
		.output()
		.unwrap();
	let text =
		String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr);

	(out.status.success(), text)
}

/// The paths checked, in order.
fn checked(origin: &str, text: &str) -> Vec<String> {
	text
		.lines()
		.filter_map(|l| l.strip_prefix("ok    ")?.strip_prefix(origin))
		.map(str::to_string)
		.collect()
}

#[test]
#[ignore = "needs a browser"]
fn checks_the_whole_site() {
	let origin = site();
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("html-snap.toml"),
		format!("url = '{origin}'\npages = ['/missing']\nskip = ['/logout']\nignore = ['.ad']\n"),
	)
	.unwrap();

	let all = [
		"/",
		"/missing",
		"/about/",
		"/shop",
		"/about/team",
		"/item/1",
		"/item/2",
		"/item/3",
	];

	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");
	assert_eq!(checked(&origin, &text), all, "{text}");
	assert!(text.contains("2 more like /item/4"), "{text}");
	assert!(
		root
			.join("tests/snapshots/_url/about/team/page.snap")
			.exists()
	);

	// Nothing changed: the same pages pass.
	let (ok, text) = run(root, &[]);
	assert!(ok, "{text}");
	assert_eq!(checked(&origin, &text), all, "{text}");

	// One page alone, still with the `ignore` of the file.
	let (ok, text) = run(root, &["--url", &format!("{origin}/")]);
	assert!(ok, "{text}");
	assert_eq!(checked(&origin, &text), ["/"], "{text}");

	// The same site at another address.
	let other = site();
	let (ok, text) = run(root, &["--crawl", "--url", &other]);
	assert!(ok, "{text}");
	assert_eq!(checked(&other, &text), all, "{text}");
}

#[test]
fn mistakes_are_explained() {
	let dir = tempfile::tempdir().unwrap();

	for (args, expected) in [
		(&["--crawl"][..], "needs the address"),
		(&["--ignore", "time"], "needs the address"),
		(&["--max-pages", "3", "--url", "http://x/"], "--crawl"),
	] {
		let (ok, text) = run(dir.path(), args);
		assert!(!ok && text.contains(expected), "{args:?}: {text}");
	}
}
