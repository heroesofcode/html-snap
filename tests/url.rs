//! Checks pages served at a URL by a small server in the test. The pixels are
//! not compared. Needs a Chromium-based browser. Run with `mise test-screenshot`.

use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::path::Path;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::AtomicU32;
use std::sync::atomic::Ordering;
use std::time::Duration;

use html_snap::Device;
use html_snap::Screenshot;
use html_snap::UpdateMode;
use html_snap::UrlChecker;

/// Like a built single-page app: empty HTML, drawn by a module after a slow
/// request.
const APP: &str = r#"<!doctype html><html><head><title>App</title>
<style>@import "/imported.css";</style>
<link rel="stylesheet" href="/assets/index-HASH.css"></head>
<body><div id="root">Loading</div><script type="module" src="/assets/index-HASH.js"></script></body></html>"#;
const APP_JS: &str = r#"const r = await fetch('/api');
const user = await r.json();
document.getElementById('root').innerHTML = `<h1>${user.name}</h1><time>${performance.now()}</time>`;
const s = document.head.appendChild(document.createElement('style'));
s.sheet.insertRule('h1 { margin: 3px }');"#;

/// Serves the app, whose API answers with `name`. Every request gets new tokens
/// and file names. Returns its address.
fn serve(name: Arc<Mutex<&'static str>>) -> String {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());

	std::thread::spawn(move || {
		let count = Arc::new(AtomicU32::new(0));

		for stream in listener.incoming().flatten() {
			let name = Arc::clone(&name);
			let count = Arc::clone(&count);
			std::thread::spawn(move || answer(stream, &name, &count));
		}
	});

	origin
}

fn answer(mut stream: TcpStream, name: &Mutex<&'static str>, count: &AtomicU32) {
	let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
	let Some(Ok(request)) = lines.next() else {
		return;
	};

	while lines.next().is_some_and(|l| l.is_ok_and(|l| !l.is_empty())) {}

	let path = request.split(' ').nth(1).unwrap_or("/");
	let n = count.fetch_add(1, Ordering::SeqCst);
	let (status, mime, body) = match path {
		"/app" => (
			"200 OK",
			"text/html",
			APP.replace("HASH", &format!("a{n:07x}")),
		),
		"/api" => {
			std::thread::sleep(Duration::from_millis(900));
			let name = *name.lock().unwrap();

			(
				"200 OK",
				"application/json",
				format!("{{\"name\":\"{name}\"}}"),
			)
		}
		"/form" => (
			"200 OK",
			"text/html",
			format!("<form><input type=hidden name=csrfmiddlewaretoken value=t{n}></form>"),
		),
		p if p.ends_with(".js") => ("200 OK", "text/javascript", APP_JS.to_string()),
		p if p.ends_with(".css") => (
			"200 OK",
			"text/css",
			"h1{color:red}@media print{h1{color:blue}}".to_string(),
		),
		_ => (
			"404 Not Found",
			"text/html",
			"<h1>Not found</h1>".to_string(),
		),
	};

	let _ = write!(
		stream,
		"HTTP/1.1 {status}\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
		body.len()
	);
}

fn read(path: &Path) -> String {
	std::fs::read_to_string(path).unwrap()
}

#[test]
#[ignore = "needs a browser"]
fn checks_rendered_pages() {
	let name = Arc::new(Mutex::new("Ana"));
	let origin = serve(Arc::clone(&name));
	let dir = tempfile::tempdir().unwrap();
	let snaps = dir.path();
	let checker = UrlChecker::new(&["time".to_string()]).unwrap();
	let check = |path: &str, devices: &[Device], mode| {
		checker.check(&format!("{origin}{path}"), snaps, devices, mode)
	};

	// Accepted with its screenshots, after the slow request.
	let both = [Device::Desktop, Device::Mobile];
	let saved = check("/app", &both, UpdateMode::Always);
	assert!(saved.passed(), "{saved:?}");
	assert!(snaps.join("_url/app/desktop.png").exists());
	assert!(snaps.join("_url/app/mobile.png").exists());

	let snap = read(&snaps.join("_url/app/page.snap"));
	for part in [
		"source: /app\nstatus: 200\n",
		"<h1>Ana</h1>",
		"<time>[ignored]</time>",
		"src=\"/assets/index-[hash].js\"",
		"--- css /assets/index-[hash].css ---\n  h1 { color: red; }\n",
		"--- css /imported.css ---\n  h1 { color: red; }\n",
		"--- css (added by JavaScript) ---\n  h1 { margin: 3px; }\n",
	] {
		assert!(snap.contains(part), "{part}\n{snap}");
	}

	// New file names and times are not a change; what is on screen is.
	let same = check("/app", &both, UpdateMode::No);
	assert!(same.passed() && same.screenshots.is_empty(), "{same:?}");

	*name.lock().unwrap() = "Bia";
	let changed = check("/app", &[Device::Desktop], UpdateMode::New);
	assert!(
		changed
			.text
			.as_ref()
			.is_err_and(|msg| msg.contains("<h1>Bia</h1>")),
		"{changed:?}"
	);
	assert!(matches!(
		changed.screenshots[..],
		[(Device::Desktop, Screenshot::Changed(_))]
	));

	// Reverted: what was pending goes.
	*name.lock().unwrap() = "Ana";
	assert!(check("/app", &both, UpdateMode::New).passed());
	assert!(!snaps.join("_url/app/desktop.png.new").exists());

	// A CSRF token is not a change; an error page is a page.
	for path in ["/form", "/missing"] {
		assert!(check(path, &[], UpdateMode::Always).passed(), "{path}");
		assert!(check(path, &[], UpdateMode::No).passed(), "{path}");
	}
	assert!(read(&snaps.join("_url/missing/page.snap")).contains("status: 404\n"));
}

#[test]
#[ignore = "needs a browser"]
fn fails_without_a_server() {
	// Bound and closed: nothing listens there.
	let addr = TcpListener::bind("127.0.0.1:0")
		.unwrap()
		.local_addr()
		.unwrap();
	let dir = tempfile::tempdir().unwrap();
	let check = UrlChecker::new(&[]).unwrap().check(
		&format!("http://{addr}/"),
		dir.path(),
		&[Device::Desktop],
		UpdateMode::Always,
	);

	assert!(
		check.text.unwrap_err().contains("could not open"),
		"not a saved page"
	);
	assert!(!dir.path().join("_url").exists());
}
