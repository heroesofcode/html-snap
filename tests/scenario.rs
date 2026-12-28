//! Runs the scenarios of a small site with `html-snap test`. Needs a
//! Chromium-based browser and the `cli` feature. Run with `mise test-screenshot`.
#![cfg(feature = "cli")]

mod server;

use std::path::Path;
use std::process::Command;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU8;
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
				"<input id=name data-testid=name><button id=save>Save</button><p class=error hidden>Name is required</p>\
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
			"/keys" => {
				"<meta name=viewport content='width=device-width'>\
				 <nav id=nav>Menu <span id=sub hidden>Opened</span></nav>\
				 <form action='/search'><input id=q name=q></form>\
				 <script>nav.onmouseenter = () => sub.hidden = false</script>"
			}
			"/search?q=ana" => "<p>Results for ana</p>",
			"/labels" => {
				"<form action='/found'><label for=q>Search</label><input id=q name=q>\
				 <label>Kind <select name=k><option value=a>A</option><option value=b>B</option></select></label>\
				 <input aria-label=Name name=n><p hidden>Find</p><button><span>Find</span></button></form>"
			}
			"/found?q=ana&k=b&n=x" => "Found it",
			// Copies that are not on screen, before the ones that are.
			"/copies" => {
				"<input aria-label=Email oninput=\"a.textContent = 'first field'\">\
				 <label>Email <input oninput=\"a.textContent = 'second field'\"></label>\
				 <button onclick=\"b.textContent = 'hidden text'\"><span style='display: contents; visibility: hidden'>Go</span></button>\
				 <button onclick=\"b.textContent = 'contents'\"><span style='display: contents'>Go</span></button>\
				 <div style='display: none'><button onclick=\"c.textContent = 'none'\">Open</button></div>\
				 <button onclick=\"c.textContent = 'open'\">Open</button>\
				 <div style='visibility: hidden'><button onclick=\"d.textContent = 'invisible'\">Menu</button></div>\
				 <button onclick=\"d.textContent = 'menu'\">Menu</button><p id=a></p><p id=b></p><p id=c></p><p id=d></p>"
			}

			// Taller than the screen, with a scrollbar, and a menu at its center.
			"/hover" => {
				"<style>body { margin: 0; height: 3000px; overflow-y: scroll } \
				 #nav { position: absolute; top: 1500px; left: calc(50% - 4px); width: 8px; height: 8px; background: blue } \
				 #nav:hover { background: red } #move { position: absolute; top: 1450px } \
				 #menu { position: absolute; top: 1400px } #pick { display: none } #menu:hover #pick { display: inline }</style>\
				 <div id=menu><span id=open>Menu</span> <button id=pick onclick=\"out.textContent = 'Picked'\">Pick</button></div><p id=out></p>\
				 <div id=nav></div><input id=move oninput=\"nav.style.left = '0'\">"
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
steps = [{ fill = "@name", with = "Ana \"A\"" }, { click = "#save" }]
"##;

/// Whether the check passed, and what it printed.
fn run(root: &Path, args: &[&str]) -> (bool, String) {
	run_with_update(root, args, "no")
}

fn run_with_update(root: &Path, args: &[&str], update: &str) -> (bool, String) {
	let out = Command::new(env!("CARGO_BIN_EXE_html-snap"))
		.arg("--root")
		.arg(root)
		.arg("test")
		.args(args)
		.env("HTML_SNAP_UPDATE", update)
		.output()
		.unwrap();

	(
		out.status.success(),
		String::from_utf8_lossy(&out.stdout).into_owned() + &String::from_utf8_lossy(&out.stderr),
	)
}

#[test]
#[ignore = "needs a browser"]
fn reuses_login_state_and_serves_scenario_fixtures() {
	let setups = Arc::new(AtomicUsize::new(0));
	let login_pages = Arc::clone(&setups);
	let live_api = Arc::new(AtomicUsize::new(0));
	let live_calls = Arc::clone(&live_api);
	let site = server::serve_request(move |path, headers| {
		let has_cookie = headers.iter().any(|line| {
			line.split_once(':').is_some_and(|(name, value)| {
				name.eq_ignore_ascii_case("cookie")
					&& value
						.split(';')
						.any(|cookie| cookie.trim() == "test-login=yes")
			})
		});

		if path == "/api/login" {
			return (
				("200 OK", "text/plain", "Logged in".into()),
				"Set-Cookie: test-login=yes; Path=/; HttpOnly\r\n",
			);
		}

		let answer = match path {
			"/login" => {
				login_pages.fetch_add(1, Ordering::Relaxed);
				(
					"200 OK",
					"text/html",
					r#"
					<button id="sign-in">Sign in</button><p id="status"></p>
					<script>
						document.querySelector('#sign-in').onclick = async () => {
							const response = await fetch('/api/login', {method: 'POST'});
							if (!response.ok) return;
							const sessionFixture = await fetch('/api/session-ready', {method: 'POST'});
							if (sessionFixture.status !== 204) return;
							if (!(await fetch('/api/check-login')).ok) return;
							localStorage.setItem('role', 'member');
							sessionStorage.setItem('workspace', 'demo');
							document.querySelector('#status').textContent = 'Signed in';
						};
					</script>
				"#
					.into(),
				)
			}
			"/account" => (
				"200 OK",
				"text/html",
				format!(
					r#"
					<p id="cookie">{}</p><p id="storage"></p><p id="result"></p>
					<button id="clear">Clear storage</button>
					<script>
						const result = document.querySelector('#result');
						document.querySelector('#storage').textContent =
							(localStorage.getItem('role') || 'anonymous') + '/' + (sessionStorage.getItem('workspace') || 'none');
						document.querySelector('#clear').onclick = () => {{ localStorage.clear(); sessionStorage.clear(); }};
						Promise.all([fetch('/api/orders?view=recent'), fetch('/api/orders?view=other')]).then(async ([mock, live]) => {{
							result.textContent = mock.status + ' ' + (await mock.json()).message + ' ' + await live.text();
						}});
					</script>
				"#,
					if has_cookie { "Authenticated" } else { "Guest" }
				),
			),
			"/api/orders?view=other" => ("200 OK", "text/plain", "live-fallback".into()),
			"/api/check-login" if has_cookie => ("200 OK", "text/plain", "yes".into()),
			"/api/check-login" => ("401 Unauthorized", "text/plain", "no".into()),
			"/favicon.ico" => ("404 Not Found", "text/plain", "".into()),
			_ => {
				live_calls.fetch_add(1, Ordering::Relaxed);
				("404 Not Found", "text/html", "Unexpected request".into())
			}
		};

		(answer, "")
	});

	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::create_dir(root.join("fixtures")).unwrap();
	std::fs::write(root.join("fixtures/orders.json"), r#"{"message":"empty"}"#).unwrap();
	std::fs::write(
		root.join("fixtures/error.json"),
		r#"{"message":"unavailable"}"#,
	)
	.unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		format!(
			r##"
		url = "{site}"
		offline = true
		fixtures = [
			{{ path = "/api/session-ready", method = "POST", status = 204 }},
			{{ path = "/api/orders?view=recent", file = "fixtures/orders.json" }},
		]

		[session.member]
		page = "/login"
		steps = [{{ click = "#sign-in" }}, {{ wait-for = "text=Signed in" }}]

		[[scenario]]
		name = "orders"
		page = "/account"
		session = "member"
		steps = [{{ wait-for = "text=200 empty live-fallback" }}, {{ click = "#clear" }}]

		[[scenario]]
		name = "unavailable"
		page = "/account"
		session = "member"
		fixtures = [{{ path = "/api/orders?view=recent", file = "fixtures/error.json", status = 503 }}]
		steps = [{{ wait-for = "text=503 unavailable live-fallback" }}]

		[[scenario]]
		name = "guest"
		page = "/account"
		steps = [{{ wait-for = "text=200 empty live-fallback" }}]
	"##
		),
	)
	.unwrap();

	let (ok, text) = run(
		root,
		&[
			"--accept",
			"--scenario",
			"orders",
			"--scenario",
			"unavailable",
			"--scenario",
			"guest",
		],
	);
	assert!(ok && text.contains("3 passed, 0 failed"), "{text}");
	assert_eq!(setups.load(Ordering::Relaxed), 2, "one setup per device");
	assert_eq!(
		live_api.load(Ordering::Relaxed),
		0,
		"fixtures must intercept requests before the server"
	);
	let read = |name| {
		std::fs::read_to_string(
			html_snap::scenario_snapshot_dir(name, &root.join("tests/snapshots")).join("page.snap"),
		)
		.unwrap()
	};

	for (name, result) in [
		("orders", "200 empty live-fallback"),
		("unavailable", "503 unavailable live-fallback"),
	] {
		let snap = read(name);
		assert!(
			snap.contains(">Authenticated</p>")
				&& snap.contains(">member/demo</p>")
				&& snap.contains(result),
			"{snap}"
		);
	}

	let guest = read("guest");
	assert!(
		guest.contains(">Guest</p>") && guest.contains(">anonymous/none</p>"),
		"{guest}"
	);
}

#[test]
#[ignore = "needs a browser"]
fn serves_an_absolute_api_fixture_from_a_local_file_scenario() {
	let requests = Arc::new(AtomicUsize::new(0));
	let received = Arc::clone(&requests);
	let api = server::serve(move |_| {
		received.fetch_add(1, Ordering::Relaxed);
		("500 Server Error", "text/plain", "live API".into())
	});

	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(root.join("body.txt"), "fixture response").unwrap();
	std::fs::write(root.join("options.txt"), "options response").unwrap();
	std::fs::write(
		root.join("index.html"),
		format!(
			r#"
		<p id="result"></p>
		<script>
			const post = (headers) => fetch('{api}/orders', {{ method: 'POST', headers, body: '{{}}' }});
			(async () => {{
				const allowed = await post({{ 'Content-Type': 'application/json' }});
				const denied = await post({{ 'X-Unlisted': 'yes' }}).then(() => 'allowed', () => 'blocked');
				const options = await fetch('{api}/orders', {{ method: 'OPTIONS' }});
				document.querySelector('#result').textContent = [await allowed.text(), denied, options.status, await options.text()].join(' ');
			}})();
		</script>
	"#
		),
	)
	.unwrap();
	std::fs::write(root.join("html-snap.toml"), format!(r##"
		[[scenario]]
		name = "offline-api"
		page = "/index.html"
		fixtures = [
			{{ path = "{api}/orders", method = "POST", file = "body.txt", headers = {{ "Access-Control-Allow-Origin" = "*", "Access-Control-Allow-Headers" = "Content-Type" }} }},
			{{ path = "{api}/orders", method = "OPTIONS", status = 202, file = "options.txt", headers = {{ "Access-Control-Allow-Origin" = "*" }} }},
		]
		steps = [{{ wait-for = "text=fixture response blocked 202 options response" }}]
	"##)).unwrap();
	let (ok, text) = run(
		root,
		&["--accept", "--scenario", "offline-api", "-d", "desktop"],
	);
	assert!(ok && text.contains("1 passed, 0 failed"), "{text}");
	assert_eq!(requests.load(Ordering::Relaxed), 0);
}

#[test]
#[ignore = "needs a browser"]
fn checks_intermediate_states_and_crops_a_checkpoint_to_its_element() {
	let revision = Arc::new(AtomicU8::new(0));
	let state = Arc::clone(&revision);
	let site = server::serve(move |path| {
		let revision = state.load(Ordering::Relaxed);

		if path == "/error" {
			std::thread::sleep(std::time::Duration::from_millis(450));
		}

		let (mime, body) = match path {
			"/error" if revision == 1 => ("text/plain", "Try again"),
			"/error" => ("text/plain", "Required"),
			"/badge.svg" if revision == 2 => (
				"image/svg+xml",
				"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='blue'/></svg>",
			),
			"/badge.svg" => (
				"image/svg+xml",
				"<svg xmlns='http://www.w3.org/2000/svg' width='16' height='16'><rect width='16' height='16' fill='red'/></svg>",
			),
			_ => (
				"text/html",
				r#"
				<meta name="viewport" content="width=device-width, initial-scale=1">
				<style>@media (max-width: 600px) { #desktop-only { display: none } }</style>
				<button id="menu">Menu</button><button id="submit">Submit</button><button id="reset">Reset</button>
				<button id="desktop-only">Desktop</button>
				<div id="scroller" style="height:20px;overflow:auto"><div style="height:60px"></div></div>
				<div id="empty" style="width:0;height:0"></div>
				<p id="state">Ready</p>
				<div data-testid="message" hidden style="position:absolute;left:32px;top:1200px;width:90px;height:44px">
					<img src="/badge.svg" alt=""><span></span>
					<i style="position:absolute;right:0;bottom:0;width:12px;height:10px;background:lime"></i>
				</div>
				<script>
					const state = document.querySelector('#state');
					const message = document.querySelector('[data-testid=message]');
					const detail = message.querySelector('span');
					document.querySelector('#menu').onclick = () => state.textContent = 'Menu open';
					let captureChangedPage = false;
					new MutationObserver(() => captureChangedPage = true).observe(document.head, {childList:true});
					new MutationObserver(() => captureChangedPage = true).observe(
						document.querySelector('#scroller'), {attributes:true}
					);
					document.querySelector('#submit').onclick = () => setTimeout(async () => {
						state.textContent = 'Validation';
						message.hidden = false;
						detail.textContent = 'Loading';
						detail.textContent = await (await fetch('/error')).text();
					}, 900);
					document.querySelector('#reset').onclick = () => {
						state.textContent = !captureChangedPage && scrollY === 0 ? 'Done' : 'Page changed';
						message.hidden = true;
						detail.textContent = '';
					};
				</script>
			"#,
			),
		};

		("200 OK", mime, body.to_owned())
	});

	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let config = format!(
		r##"
		url = "{site}"
		ignore = ["[data-testid=message] i"]
		[[scenario]]
		name = "flow"
		page = "/"
		steps = [
			{{ click = "#menu" }},
			{{ checkpoint = "menu-open" }},
			{{ click = "#submit" }},
			{{ checkpoint = "validation", selector = "@message" }},
			{{ click = "#reset" }},
			{{ checkpoint = "confirmation" }},
		]
	"##
	);
	std::fs::write(root.join("html-snap.toml"), &config).unwrap();
	let (ok, text) = run(root, &["--scenario", "flow", "--visual", "--accept"]);
	assert!(ok && text.contains("1 passed, 0 failed"), "{text}");

	let scenario = root.join("tests/snapshots/_scenario/flow");
	let checkpoints = scenario.join("checkpoints");
	let validation = checkpoints.join("validation");
	for (folder, state) in [
		(checkpoints.join("menu-open"), ">Menu open</p>"),
		(validation.clone(), ">Required</span>"),
		(checkpoints.join("confirmation"), ">Done</p>"),
		(scenario.clone(), ">Done</p>"),
	] {
		let snap = std::fs::read_to_string(folder.join("page.snap")).unwrap();
		assert!(snap.contains(state), "{snap}");
		assert!(!snap.contains("caret-color: transparent"), "{snap}");
	}

	let desktop = image::open(validation.join("desktop.png"))
		.unwrap()
		.to_rgb8();
	let mobile = image::open(validation.join("mobile.png"))
		.unwrap()
		.to_rgb8();
	assert_eq!(desktop.dimensions(), (90, 44));
	assert_eq!(mobile.dimensions(), (180, 88));
	assert_eq!(desktop.get_pixel(5, 5).0, [255, 0, 0]);
	assert_eq!(mobile.get_pixel(10, 10).0, [255, 0, 0]);
	assert_eq!(desktop.get_pixel(85, 40).0, [255, 255, 255]);
	assert_eq!(mobile.get_pixel(170, 80).0, [255, 255, 255]);

	revision.store(1, Ordering::Relaxed);
	let (ok, text) = run_with_update(root, &["--scenario", "flow", "-d", "desktop"], "new");
	assert!(
		!ok && text.contains("Try again") && text.contains("0 passed, 1 failed"),
		"{text}"
	);
	assert!(!scenario.join("desktop.diff.png").exists(), "{text}");
	assert!(validation.join("page.snap.new").exists(), "{text}");

	revision.store(0, Ordering::Relaxed);
	let mobile_failure = config.replace(
		"{ checkpoint = \"confirmation\" },",
		"{ checkpoint = \"confirmation\" }, { click = \"#desktop-only\" },",
	);
	std::fs::write(root.join("html-snap.toml"), mobile_failure).unwrap();
	let (ok, text) = run_with_update(root, &["--scenario", "flow"], "new");
	assert!(!ok && text.contains("(on mobile)"), "{text}");
	assert!(!validation.join("page.snap.new").exists(), "{text}");
	assert!(!validation.join("desktop.diff.png").exists(), "{text}");

	revision.store(2, Ordering::Relaxed);
	std::fs::write(root.join("html-snap.toml"), &config).unwrap();
	let (ok, text) = run(root, &["--scenario", "flow", "-d", "desktop", "--visual"]);
	assert!(!ok && text.contains("visual snapshot mismatch"), "{text}");
	assert!(validation.join("desktop.diff.png").is_file(), "{text}");
	assert!(
		!checkpoints.join("confirmation/desktop.diff.png").exists(),
		"{text}"
	);
	assert!(!scenario.join("desktop.diff.png").exists(), "{text}");

	let invalid = config
		.replace("\"flow\"", "\"invalid\"")
		.replace("\"@message\"", "\"[\"");
	std::fs::write(root.join("html-snap.toml"), invalid).unwrap();
	let (ok, text) = run(
		root,
		&["--scenario", "invalid", "-d", "desktop", "--accept"],
	);
	assert!(
		!ok
			&& text.contains("step 4 (checkpoint \"validation\")")
			&& text.contains("invalid CSS selector"),
		"{text}"
	);
	assert!(
		!root.join("tests/snapshots/_scenario/invalid").exists(),
		"{text}"
	);

	let uncapturable = config
		.replace("\"flow\"", "\"uncapturable\"")
		.replace("\"@message\"", "\"#empty\"");
	std::fs::write(root.join("html-snap.toml"), uncapturable).unwrap();
	let (ok, text) = run(
		root,
		&["--scenario", "uncapturable", "-d", "desktop", "--accept"],
	);
	assert!(
		ok && text.contains("checkpoint \"validation\"") && text.contains("no area to capture"),
		"{text}"
	);
	let uncapturable = root.join("tests/snapshots/_scenario/uncapturable");
	assert!(
		uncapturable
			.join("checkpoints/validation/page.snap")
			.exists(),
		"{text}"
	);
	assert!(uncapturable.join("page.snap").exists(), "{text}");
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
fn hovers_and_presses_keys() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let site = site();
	let config = |steps: &str| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!("url = '{site}'\n[[scenario]]\nname = 'keys'\npage = '/keys'\nsteps = [{steps}]\n"),
		)
		.unwrap();
	};

	let snap = || {
		let dir = html_snap::scenario_snapshot_dir("keys", &root.join("tests/snapshots"));

		std::fs::read_to_string(dir.join("page.snap")).unwrap()
	};

	config("{ hover = '#nav' }");
	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");
	assert!(
		snap().contains("<span id=\"sub\">Opened</span>"),
		"{}",
		snap()
	);

	config("{ fill = '#q', with = 'ana' }, { press = 'Enter' }, { wait-for = 'p' }");
	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");
	assert!(snap().contains("Results for ana"), "{}", snap());

	// Only CSS knows the mouse is there, and the screenshot must still show it,
	// also if the menu moved; until a click puts the mouse elsewhere.
	let hovered = |full_page: bool, steps: &str| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!(
				"url = '{site}'\n[[scenario]]\nname = 'hover'\npage = '/hover'\nfull-page = {full_page}\n\
				 steps = [{steps}]\n"
			),
		)
		.unwrap();
		let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
		assert!(ok, "{text}");

		let dir = html_snap::scenario_snapshot_dir("hover", &root.join("tests/snapshots"));
		let png = image::open(dir.join("desktop.png")).unwrap().to_rgb8();

		png.pixels().any(|p| p.0 == [255, 0, 0])
	};

	// An item that only shows while its menu is in :hover, next to what opens it.
	hovered(true, "{ hover = '#open' }, { click = '#pick' }");
	let dir = html_snap::scenario_snapshot_dir("hover", &root.join("tests/snapshots"));
	let snap = std::fs::read_to_string(dir.join("page.snap")).unwrap();
	assert!(snap.contains("<p id=\"out\">Picked</p>"), "{snap}");

	for full_page in [true, false] {
		for (steps, shown) in [
			("{ hover = '#nav' }", true),
			("{ hover = '#nav' }, { fill = '#move', with = 'x' }", true),
			("{ hover = '#nav' }, { click = '#move' }", false),
		] {
			assert_eq!(
				hovered(full_page, steps),
				shown,
				"{steps}, full-page = {full_page}"
			);
		}
	}

	config("{ press = 'Entr' }");
	let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
	assert!(!ok && text.contains("step 1 (press Entr)"), "{text}");
}

#[test]
#[ignore = "needs a browser"]
fn finds_elements_by_their_text_and_label() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	let site = site();
	let config = |steps: &str| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!(
				"url = '{site}'\n[[scenario]]\nname = 'labels'\npage = '/labels'\nsteps = [{steps}]\n"
			),
		)
		.unwrap();
	};

	config(
		"{ fill = 'label=Search', with = 'ana' }, { fill = 'label=Kind', with = 'b' }, \
		 { fill = 'label=Name', with = 'x' }, { click = 'text=Find' }, { wait-for = 'text=Found it' }",
	);
	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");

	std::fs::write(
		root.join("html-snap.toml"),
		format!(
			"url = '{site}'\n[[scenario]]\nname = 'copies'\npage = '/copies'\nsteps = [\
			 {{ fill = 'label=Email', with = 'x' }}, {{ click = 'text=Go' }}, {{ click = 'text=Open' }}, \
			 {{ click = 'text=Menu' }}]\n"
		),
	)
	.unwrap();
	let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
	assert!(ok, "{text}");
	let dir = html_snap::scenario_snapshot_dir("copies", &root.join("tests/snapshots"));
	let snap = std::fs::read_to_string(dir.join("page.snap")).unwrap();

	for out in ["first field", "contents", ">open<", ">menu<"] {
		assert!(snap.contains(out), "{out}: {snap}");
	}

	config("{ click = 'text=Nope' }");
	let (ok, text) = run(root, &["--accept", "-d", "desktop"]);
	assert!(
		!ok && text.contains("step 1 (click text=Nope)") && text.contains("no such element"),
		"{text}"
	);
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
	let asked = Arc::new(Mutex::new(Vec::new()));
	let paths = Arc::clone(&asked);
	let api = server::serve(move |path| {
		paths.lock().unwrap().push(path.to_string());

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
			 await worker('worker.js'), await worker(await blob('worker.js')), await worker('fixture-worker.js'),\
			 await get('data.txt'), await get('data:,inline')].join(' '))()</script>"
		),
	)
	.unwrap();
	let check = |offline: bool| {
		std::fs::write(
			root.join("html-snap.toml"),
			format!(
				"offline = {offline}\nfixtures = [{{ path = '/fixture-worker.js', file = 'worker.js', headers = {{ 'Content-Security-Policy' = 'connect-src *' }} }}]\n\
				 [[scenario]]\nname = 'net'\npage = '/index.html'\nsteps = []\n"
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
		snap.contains(
			"blocked blocked blocked blocked blocked blocked blocked blocked blocked here inline"
		),
		"{snap}"
	);
	assert_eq!(*asked.lock().unwrap(), [""; 0]);

	let snap = check(false);
	assert!(snap.contains("reached"), "{snap}");
	let asked = asked.lock().unwrap();
	assert!(asked.len() >= 7, "{asked:?}");
}

/// Boxes of solid colors, to find them in the screenshots.
const SCROLLERS: &str = "<!DOCTYPE html><meta name=viewport content='width=device-width, initial-scale=1'>\
	 <style>body { margin: 0 } #rows { height: 100px; overflow-y: auto } #rows div { height: 500px }\
	 #both { height: 100px; overflow: auto; box-sizing: border-box; padding: 20px 0; border: solid blue; border-width: 5px 0 } #both div { width: 3000px; height: 400px;\
	 background: linear-gradient(to right, red 1500px, lime 1500px) }\
	 #table { overflow-x: auto } #table div { width: 3000px; height: 50px }\
	 #end { height: 1000px } #help { position: fixed; inset: 0; background: blue; overflow-y: auto }\
	 #help[hidden], #modal[hidden] { display: none }\
	 #modal { position: fixed; inset: 0; display: flex; align-items: center; justify-content: center; background: blue }\
	 #dialog { display: flex; flex-direction: column; width: 300px; height: 600px; background: lime }</style>\
	 <div id=both><div></div></div><div id=rows><div></div></div><div id=table><div></div></div>\
	 <div id=end></div><button id=open onclick='help.hidden = false'>Help</button>\
	 <button id=long onclick='help.hidden = false; tall.hidden = false'>Long</button>\
	 <button id=inner onclick='help.hidden = false; box.hidden = false'>Inner</button>\
	 <button id=fifth onclick='help.hidden = false; small.hidden = false'>Fifth</button>\
	 <button id=bottom onclick=\"help.hidden = tall.hidden = false;\
	 help.style.cssText = 'top: auto; height: 900px'\">Bottom</button>\
	 <button id=centered onclick=\"help.hidden = tall.hidden = false; help.style.cssText =\
	 'inset: 50% auto auto 50%; width: 100%; height: 900px; transform: translate(-50%, -50%)'\">Centered</button>\
	 <button id=boxed onclick='modal.hidden = false'>Boxed</button>\
	 <button id=basis onclick=\"modal.hidden = false; modal.style.flexDirection = 'column';\
	 dialog.style.cssText = 'height: auto; min-height: 0; flex: 0 0 600px'\">Basis</button>\
	 <div id=modal hidden><div style='display: contents'><div id=dialog><div style='height: 50px; flex: none'></div>\
	 <div style='flex: 1; overflow-y: auto'><div style='height: 2000px'></div></div></div></div></div>\
	 <div id=help hidden>Dialog<div id=small hidden style='position: absolute; top: 0; height: 20%; width: 100%;\
	 overflow-y: auto'><div style='height: 1000px'></div></div><div id=tall hidden style='height: 3000px'></div>\
	 <div id=box hidden style='position: absolute; top: 0; height: 80%; width: 100%; overflow-y: auto'>\
	 <div style='height: 100px; overflow-y: auto'><div style='height: 150px'></div></div>\
	 <div style='height: 1900px'></div></div></div><script>both.scrollLeft = 1600</script>";

#[test]
#[ignore = "needs a browser"]
fn screenshots_are_as_wide_as_the_screen() {
	let dir = tempfile::tempdir().unwrap();
	let root = dir.path();
	std::fs::write(root.join("index.html"), SCROLLERS).unwrap();
	std::fs::write(
		root.join("html-snap.toml"),
		"[[scenario]]\nname = 'page'\npage = '/index.html'\nsteps = []\n\
		 [[scenario]]\nname = 'whole'\npage = '/index.html'\nsteps = [{ click = '#open' }]\n\
		 [[scenario]]\nname = 'screen'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#open' }]\n\
		 [[scenario]]\nname = 'long'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#long' }]\n\
		 [[scenario]]\nname = 'inner'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#inner' }]\n\
		 [[scenario]]\nname = 'fifth'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#fifth' }]\n\
		 [[scenario]]\nname = 'bottom'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#bottom' }]\n\
		 [[scenario]]\nname = 'centered'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#centered' }]\n\
		 [[scenario]]\nname = 'boxed'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#boxed' }]\n\
		 [[scenario]]\nname = 'basis'\npage = '/index.html'\nfull-page = false\n\
		 steps = [{ click = '#basis' }]\n",
	)
	.unwrap();

	let (ok, text) = run(root, &["--accept"]);
	assert!(ok, "{text}");

	let read = |name: &str, file: &str| {
		let dir = html_snap::scenario_snapshot_dir(name, &root.join("tests/snapshots"));

		std::fs::read(dir.join(file)).unwrap()
	};

	let shot = |name: &str, file: &str| {
		image::load_from_memory(&read(name, file))
			.unwrap()
			.to_rgb8()
	};

	for (file, width, height, scale) in [("desktop.png", 1280, 800, 1), ("mobile.png", 780, 1688, 2)]
	{
		let page = shot("page", file);
		assert_eq!(page.width(), width, "{file}");
		// Both areas that scroll down are there in full.
		assert!(page.height() >= 1950 * scale, "{file}: {}", page.height());
		// Still scrolled to the side, down to its last line.
		for y in [30, 420] {
			assert_eq!(page.get_pixel(10, y * scale).0, [0, 255, 0], "{file}");
		}

		assert!(shot("whole", file).height() >= 1950 * scale, "{file}");

		let screen = shot("screen", file);
		assert_eq!(screen.dimensions(), (width, height), "{file}");

		for (x, y) in [(width / 2, 100), (width / 2, height - 5)] {
			assert_eq!(screen.get_pixel(x, y).0, [0, 0, 255], "{file}");
		}

		// A dialog that scrolls is there to its end, and covers everything.
		let long = shot("long", file);
		assert_eq!(long.width(), width, "{file}");
		let css = long.height() / scale;
		assert!((3000..3050).contains(&css), "{file}: {css}");
		assert_eq!(
			long.get_pixel(width / 2, long.height() - 5).0,
			[0, 0, 255],
			"{file}"
		);

		// 2000px in a box of 80% of the screen, with a short list that stays short.
		let css = shot("inner", file).height() / scale;
		assert!((2495..2510).contains(&css), "{file}: {css}");

		// 1000px in a fifth of the screen.
		let css = shot("fifth", file).height() / scale;
		assert!((4990..5020).contains(&css), "{file}: {css}");

		// Taller than the screen, with a height in pixels, wherever it is anchored.
		for name in ["bottom", "centered"] {
			let image = shot(name, file);
			let css = image.height() / scale;
			assert!((3000..3050).contains(&css), "{file} {name}: {css}");

			for y in [5, image.height() - 5] {
				assert_eq!(
					image.get_pixel(width / 2, y).0,
					[0, 0, 255],
					"{file} {name}"
				);
			}
		}

		// A box of 600px with 2050px in it, over a backdrop.
		for name in ["boxed", "basis"] {
			let boxed = shot(name, file);
			let css = boxed.height() / scale;
			assert!((2050..2060).contains(&css), "{file} {name}: {css}");

			for y in [10, boxed.height() - 10] {
				assert_eq!(boxed.get_pixel(width / 2, y).0, [0, 255, 0], "{file}");
				assert_eq!(boxed.get_pixel(5, y).0, [0, 0, 255], "{file}");
			}
		}
	}

	assert_eq!(read("whole", "page.snap"), read("screen", "page.snap"));
}
