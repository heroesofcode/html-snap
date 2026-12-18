//! Runs the scenarios of a small site with `html-snap test`. Needs a
//! Chromium-based browser and the `cli` feature. Run with `mise test-screenshot`.
#![cfg(feature = "cli")]

mod server;

use std::path::Path;
use std::process::Command;

/// A form answered by the server, and one drawn by JavaScript the way React
/// does it: it only knows what `input` events told it.
fn site() -> String {
	server::serve(|path| {
		let body = match path {
			"/" => "<a href='/login'>Login</a>",
			"/login" => {
				"<form action='/login'><input id=user name=user><select id=role name=role>\
				 <option value=a>A</option><option value=b>B</option></select><button>Go</button></form>"
			}
			"/login?user=ana&role=b" => "<p class=error>Wrong password</p>",
			"/app" => {
				"<input id=name><button id=save>Save</button><p class=error hidden>Name is required</p>\
				 <p class=done hidden></p><script>\
				 let name = ''; const $ = s => document.querySelector(s);\
				 $('#name').addEventListener('input', e => name = e.target.value);\
				 $('#save').onclick = async () => {\
				 if (!name) { $('.error').hidden = false; return; }\
				 await fetch('/api'); $('.done').textContent = 'Saved ' + name; $('.done').hidden = false; };\
				 </script>"
			}
			// The menu takes longer to slide in than the page to settle.
			"/menu" => {
				"<meta name=viewport content='width=device-width'>\
				 <style>#menu { position: absolute; left: 0; transition: left 1.5s linear } \
				 #menu.open { left: 900px } #item { width: 10px; height: 10px; padding: 0 } \
				 @media (max-width: 600px) { #wide { display: none } }</style>\
				 <button id=open onclick=\"menu.className = 'open'\">Open</button>\
				 <button id=away onclick=\"if (innerWidth < 600) location = 'http://127.0.0.1:1/'\">Away</button>\
				 <button id=wide onclick=\"out.textContent = 'Wide'\">Wide</button><p id=out></p>\
				 <div id=menu><button id=item onclick=\"out.textContent = 'Chosen'\"></button></div>"
			}
			"/fields" => {
				"<select id=role><option value=a>A</option></select><input id=age type=number>\
				 <input id=terms type=checkbox><textarea id=note></textarea><input id=color type=color>\
				 <input id=time type=time><input id=at type=datetime-local><input id=volume type=range>"
			}
			"/mobile-away" => {
				"<meta name=viewport content='width=device-width'><p>Here</p>\
				 <script>if (innerWidth < 600) location = 'http://127.0.0.1:1/'</script>"
			}
			"/api" => {
				std::thread::sleep(std::time::Duration::from_millis(900));
				"{}"
			}
			_ => return ("404 Not Found", "text/html", "Not found".to_string()),
		};

		("200 OK", "text/html", body.to_string())
	})
}

const SCENARIOS: &str = r##"
[[scenario]]
name = "login-error"
page = "/login"
steps = [
  { fill = "#user", with = "ana" },
  { fill = "#role", with = "b" },
  { click = "button" },
  { wait-for = ".error" },
]

[[scenario]]
name = "Name required"
page = "/app"
steps = [{ click = "#save" }]

[[scenario]]
name = "saved"
page = "/app"
steps = [{ fill = "#name", with = "Ana \"A\"" }, { click = "#save" }]
"##;

/// Whether the check passed, and what it printed.
fn run(root: &Path, args: &[&str]) -> (bool, String) {
	let out = Command::new(env!("CARGO_BIN_EXE_html-snap"))
		.arg("--root")
		.arg(root)
		.arg("test")
		.args(args)
		.env("HTML_SNAP_UPDATE", "no")
		.output()
		.unwrap();

	(
		out.status.success(),
		String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
	)
}

#[test]
#[ignore = "needs a browser"]
fn checks_the_page_after_the_steps() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let config = |more: &str| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!("url = '{}'\ncrawl = false\n{SCENARIOS}{more}", site()),
		)
		.unwrap();
	};
	config("");

	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");
	assert!(text.contains("4 passed, 0 failed"), "{text}");

	let snapshots = root.join("tests/snapshots");
	let read = |name: &str| {
		let dir = html_snap::scenario_snapshot_dir(name, &snapshots);
		assert!(dir.join("desktop.png").exists() && dir.join("mobile.png").exists());

		std::fs::read_to_string(dir.join("page.snap")).unwrap()
	};

	let login = read("login-error");
	assert!(
		login.contains("redirected: /login?user=ana&role=b"),
		"{login}"
	);
	assert!(login.contains("Wrong password"), "{login}");

	let required = read("Name required");
	assert!(
		required.contains("<p class=\"error\">Name is required</p>"),
		"{required}"
	);

	let saved = read("saved");
	assert!(saved.contains("Saved Ana \"A\""), "{saved}");
	assert!(saved.contains("<p class=\"error\" hidden=\"\">"), "{saved}");

	// The same again, at another address; and a step that cannot be done.
	config(
		"[[scenario]]\nname = 'broken'\npage = '/app'\n\
		 steps = [{ click = '#save' }, { wait-for = '.done' }]\n",
	);
	let (ok, text) = run(root, &["-d", "desktop"]);
	assert!(!ok, "{text}");
	assert!(text.contains("4 passed, 1 failed"), "{text}");
	assert!(
		text.contains("step 2 (wait-for .done)") && text.contains("the element is hidden"),
		"{text}"
	);

	let (ok, text) = run(root, &["--scenario", "login-error"]);
	assert!(ok && text.contains("1 passed, 0 failed"), "{text}");

	let (ok, text) = run(root, &["--scenario", "nope"]);
	assert!(!ok && text.contains("no scenario \"nope\""), "{text}");
}

#[test]
#[ignore = "needs a browser"]
fn clicks_a_moving_element() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("html-snap.toml"),
		format!(
			"url = '{}'\n[[scenario]]\nname = 'menu'\npage = '/menu'\n\
			 steps = [{{ click = '#open' }}, {{ click = '#item' }}]\n",
			site()
		),
	)
	.unwrap();

	let (ok, text) = run(root, &["--accept", "--scenario", "menu", "-d", "desktop"]);
	assert!(ok, "{text}");

	let dir = html_snap::scenario_snapshot_dir("menu", &root.join("tests/snapshots"));
	let snap = std::fs::read_to_string(dir.join("page.snap")).unwrap();
	assert!(snap.contains("Chosen"), "{snap}");
}

#[test]
#[ignore = "needs a browser"]
fn fails_if_a_step_cannot_be_done_on_mobile() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("html-snap.toml"),
		format!(
			"url = '{}'\n[[scenario]]\nname = 'wide'\npage = '/menu'\nsteps = [{{ click = '#wide' }}]\n",
			site()
		),
	)
	.unwrap();

	let (ok, text) = run(root, &["--accept", "--scenario", "wide"]);
	assert!(!ok, "{text}");
	assert!(
		text.contains("step 1 (click #wide)") && text.contains("(on mobile)"),
		"{text}"
	);
	// Nothing saved, or the next run would pass.
	assert!(!root.join("tests/snapshots").exists());

	let (ok, text) = run(root, &["--accept", "--scenario", "wide", "-d", "desktop"]);
	assert!(ok, "{text}");

	// Also when the snapshot, which is of the desktop, did not change. What was
	// pending from a change since reverted is removed.
	let dir = html_snap::scenario_snapshot_dir("wide", &root.join("tests/snapshots"));
	let pending = ["page.snap.new", "desktop.png.new"].map(|name| dir.join(name));
	pending
		.iter()
		.for_each(|p| std::fs::write(p, "old").unwrap());
	let (ok, text) = run(root, &["--scenario", "wide"]);
	assert!(!ok && text.contains("(on mobile)"), "{text}");
	assert!(pending.iter().all(|p| !p.exists()));
}

#[test]
#[ignore = "needs a browser"]
fn fails_if_the_next_page_does_not_open_on_mobile() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("html-snap.toml"),
		format!(
			"url = '{}'\n[[scenario]]\nname = 'away'\npage = '/menu'\nsteps = [{{ click = '#away' }}]\n",
			site()
		),
	)
	.unwrap();

	let (ok, text) = run(root, &["--accept", "--scenario", "away"]);
	assert!(
		!ok && text.contains("the next page did not open") && text.contains("(on mobile)"),
		"{text}"
	);
	assert!(!root.join("tests/snapshots").exists());
}

#[test]
#[ignore = "needs a browser"]
fn fails_if_a_field_does_not_take_the_value() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let site = site();
	let fill = |steps: &str| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!("url = '{site}'\n[[scenario]]\nname = 'fill'\npage = '/fields'\nsteps = [{steps}]\n"),
		)
		.unwrap();

		run(root, &["--accept", "--scenario", "fill", "-d", "desktop"])
	};

	for (step, problem) in [
		(
			"{ fill = '#role', with = 'z' }",
			"does not accept this value",
		),
		(
			"{ fill = '#age', with = 'ten' }",
			"does not accept this value",
		),
		(
			"{ fill = '#volume', with = '500' }",
			"does not accept this value",
		),
		// Not a number in HTML, though it is the 50 of the range in JavaScript.
		(
			"{ fill = '#volume', with = '0x32' }",
			"does not accept this value",
		),
		(
			"{ fill = '#color', with = 'nope' }",
			"does not accept this value",
		),
		("{ fill = '#terms', with = 'on' }", "use click to choose it"),
	] {
		let (ok, text) = fill(step);
		assert!(!ok && text.contains(problem), "{step}: {text}");
	}

	// Kept by the field in another form.
	let (ok, text) = fill(
		r##"{ fill = "#note", with = "a\r\nb" }, { fill = "#color", with = "#FF0000" },
		{ fill = "#time", with = "10:30:00" }, { fill = "#at", with = "2026-01-02T10:30:00" },
		{ fill = "#volume", with = "70" }"##,
	);
	assert!(ok, "{text}");
}

#[test]
#[ignore = "needs a browser"]
fn takes_no_screenshot_of_the_error_page_of_the_browser() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let url = format!("{}/mobile-away", site().trim_end_matches('/'));
	std::fs::write(
		root.join("html-snap.toml"),
		format!("url = '{url}'\ncrawl = false\n"),
	)
	.unwrap();

	let (_, text) = run(root, &["--accept"]);
	assert!(text.contains("the next page did not open"), "{text}");

	let dir = html_snap::url_snapshot_dir(&url, &root.join("tests/snapshots")).unwrap();
	assert!(dir.join("desktop.png").exists(), "{text}");
	assert!(!dir.join("mobile.png").exists(), "{text}");
}
