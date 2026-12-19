//! Runs the scenarios of a small site with `html-snap test`. Needs a
//! Chromium-based browser and the `cli` feature. Run with `mise test-screenshot`.
#![cfg(feature = "cli")]

mod server;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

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

#[test]
#[ignore = "needs a browser"]
fn checks_files_of_the_project() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let write = |name: &str, text: &str| std::fs::write(root.join(name), text).unwrap();
	std::fs::create_dir(root.join("site")).unwrap();
	write("site/style.css", "p { color: red }");
	write("site/data.json", "{\"a\": \"Loaded\"}");
	write(
		"site/index.html",
		"<!doctype html><link rel=stylesheet href=style.css><button>Go</button><p id=out></p><script>\
		 document.querySelector('button').onclick = async () => {\
		 out.textContent = (await (await fetch('/site/data.json')).json()).a; }</script>",
	);
	let scenario = |page: &str| {
		write(
			"html-snap.toml",
			&format!("[[scenario]]\nname = 'go'\npage = '{page}'\nsteps = [{{ click = 'button' }}]\n"),
		);
	};
	scenario("/site/");

	let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
	assert!(ok && text.contains("2 passed, 0 failed"), "{text}");

	let snapshots = root.join("tests/snapshots");
	assert!(snapshots.join("site/index.html/page.snap").exists());
	let dir = html_snap::scenario_snapshot_dir("go", &snapshots);
	let snap = std::fs::read_to_string(dir.join("page.snap")).unwrap();
	assert!(snap.contains("Loaded"), "{snap}");
	assert!(snap.contains("--- css /site/style.css ---"), "{snap}");

	// The port is another one now.
	let (ok, text) = run(root, &["--scenario", "go"]);
	assert!(ok && text.contains("1 passed, 0 failed"), "{text}");

	scenario("/site");
	let (ok, text) = run(root, &["--scenario", "go"]);
	assert!(!ok && text.contains("-source: /site/"), "{text}");

	scenario("//example.com/site/index.html");
	let (ok, text) = run(root, &[]);
	assert!(!ok && text.contains("must be a path"), "{text}");

	// Only scenarios: there is no `.html` file.
	std::fs::rename(root.join("site/index.html"), root.join("site/home.htm")).unwrap();
	scenario("/site/home.htm");
	let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
	assert!(ok && text.contains("1 passed, 0 failed"), "{text}");

	scenario("/site/nope.html");
	let (ok, text) = run(root, &[]);
	assert!(
		!ok && text.contains("is not a file of the project: /site/nope.html"),
		"{text}"
	);
}

#[test]
#[ignore = "needs a browser"]
fn stops_the_clock() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(
		root.join("index.html"),
		"<p id=out></p><script>\
		 const other = new Date(2020, 0, 2), intl = new Intl.DateTimeFormat('en-US');\
		 class Mine extends Date {}\
		 setTimeout(() => out.textContent = [\
		 new Date().toISOString(), Date.now(), new Mine().getTime(), Date().slice(0, 24),\
		 new Date().getHours(), other.toISOString(), other instanceof Date, Date.UTC(1970, 0, 2),\
		 intl.format(), intl.format(other), intl.formatToParts()[2].value,\
		 window.Temporal ? Temporal.Now.plainDateISO() : '2026-06-10'].join(' '), 50)</script>",
	)
	.unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		"date = '2026-06-10T09:00:00-03:00'\n\
		 [[scenario]]\nname = 'now'\npage = '/index.html'\nsteps = []\n",
	)
	.unwrap();

	let (ok, text) = run(root, &["--accept", "--scenario", "now", "-d", "desktop"]);
	assert!(ok, "{text}");

	let dir = html_snap::scenario_snapshot_dir("now", &root.join("tests/snapshots"));
	let snap = std::fs::read_to_string(dir.join("page.snap")).unwrap();
	assert!(
		snap.contains(
			"2026-06-10T12:00:00.000Z 1781092800000 1781092800000 Wed Jun 10 2026 12:00:00 12 \
			 2020-01-02T00:00:00.000Z true 86400000 6/10/2026 1/2/2020 10 2026-06-10"
		),
		"{snap}"
	);
}

#[test]
#[ignore = "needs a browser"]
fn blocks_other_sites() {
	let asked = Arc::new(AtomicUsize::new(0));
	let count = Arc::clone(&asked);
	let api = server::serve(move |_| {
		count.fetch_add(1, Ordering::SeqCst);

		("200 OK", "text/javascript", "other = 'reached'".to_string())
	});
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let ws = api.replace("http:", "ws:");
	std::fs::write(root.join("data.txt"), "here").unwrap();
	std::fs::write(
		root.join("worker.js"),
		format!(
			"const socket = new Promise(done => {{ const s = new WebSocket('{ws}/d');\
			 s.onopen = () => done('reached'); s.onerror = () => done('blocked'); }});\
			 fetch('{api}/worker', {{ mode: 'no-cors' }}).then(() => 'reached', () => 'blocked')\
			 .then(async got => postMessage(got + ' ' + await socket))"
		),
	)
	.unwrap();
	std::fs::write(
		root.join("index.html"),
		format!(
			"<p id=out></p><script>other = 'blocked'</script><script src='{api}/a.js'></script><script>\
			 const get = url => fetch(url, {{ mode: 'no-cors' }}).then(r => r.text(), () => 'blocked');\
			 const socket = url => new Promise(done => {{ const s = new WebSocket(url);\
			 s.onopen = () => done('reached'); s.onerror = () => done('blocked'); }});\
			 const worker = url => new Promise(done => new Worker(url).onmessage = e => done(e.data));\
			 const blob = async url => URL.createObjectURL(await (await fetch(url)).blob());\
			 (async () => out.textContent = [other, await get('{api}/b'), await socket('{ws}/c'),\
			 await worker('worker.js'), await worker(await blob('worker.js')), await get('data.txt'), await get('data:,inline')].join(' '))()</script>"
		),
	)
	.unwrap();
	let check = |offline: bool| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!(
				"offline = {offline}\n[[scenario]]\nname = 'net'\npage = '/index.html'\nsteps = []\n"
			),
		)
		.unwrap();
		let (ok, text) = run(root, &["--accept", "--scenario", "net", "-d", "desktop"]);
		assert!(ok, "{text}");

		let dir = html_snap::scenario_snapshot_dir("net", &root.join("tests/snapshots"));

		std::fs::read_to_string(dir.join("page.snap")).unwrap()
	};

	let snap = check(true);
	assert!(
		snap.contains("blocked blocked blocked blocked blocked blocked blocked here inline"),
		"{snap}"
	);
	assert_eq!(asked.load(Ordering::SeqCst), 0);

	let snap = check(false);
	assert!(snap.contains("reached"), "{snap}");
	assert!(asked.load(Ordering::SeqCst) >= 7);
}
