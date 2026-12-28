//! Serves the files of the project to the browser while the scenarios run: with
//! `file://`, each file is a site of its own and cannot read the others.

use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::net::Ipv4Addr;
use std::net::TcpListener;
use std::net::TcpStream;
use std::path::Path;
use std::path::PathBuf;

use anyhow::Context;
use anyhow::Result;
use percent_encoding::percent_decode_str;

/// Serves `root` on a free port, only to this computer, until the process ends.
/// Returns the address.
pub(crate) fn serve(root: &Path) -> Result<String> {
	let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
		.context("could not start the server of the scenarios")?;
	let origin = format!("http://{}", listener.local_addr()?);
	let root = root.to_path_buf();

	std::thread::spawn(move || {
		for stream in listener.incoming().flatten() {
			let root = root.clone();
			std::thread::spawn(move || answer(&stream, &root));
		}
	});

	Ok(origin)
}

/// The file at `path`, the path of a URL: `/blog/` is `blog/index.html`. `None`
/// if there is none, or if it is hidden, such as `.env`.
pub(crate) fn find_file(root: &Path, path: &str) -> Option<PathBuf> {
	let path = percent_decode_str(path).decode_utf8().ok()?;
	let mut file = root.to_path_buf();

	for part in path.split('/').filter(|p| !p.is_empty()) {
		if part.starts_with('.') || part.contains(['\\', ':', '\0']) {
			return None;
		}

		file.push(part);
	}

	if path.ends_with('/') {
		file.push("index.html");
	}

	file.is_file().then_some(file)
}

fn answer(mut stream: &TcpStream, root: &Path) -> std::io::Result<()> {
	let mut lines = BufReader::new(stream).lines();
	let Some(request) = lines.next().transpose()? else {
		return Ok(());
	};

	for line in lines {
		if line?.is_empty() {
			break;
		}
	}

	let mut words = request.split(' ');
	let method = words.next().unwrap_or_default();
	let target = words.next().unwrap_or_default();
	let path = target.split('?').next().unwrap_or_default();

	let (status, header, body) = if !matches!(method, "GET" | "HEAD") {
		("405 Method Not Allowed", String::new(), Vec::new())
	} else if let Some(file) = find_file(root, path) {
		let mime = mime(&file).map(|mime| format!("Content-Type: {mime}\r\n"));

		("200 OK", mime.unwrap_or_default(), std::fs::read(&file)?)
	} else if find_file(root, &format!("{path}/")).is_some() {
		// Relative links of `/blog` would be looked up outside the folder.
		let name = path.rsplit('/').next().unwrap_or_default();

		(
			"301 Moved Permanently",
			format!("Location: {name}/\r\n"),
			Vec::new(),
		)
	} else {
		(
			"404 Not Found",
			"Content-Type: text/plain\r\n".to_string(),
			b"Not found".to_vec(),
		)
	};

	write!(
		stream,
		"HTTP/1.1 {status}\r\n{header}Content-Length: {}\r\nConnection: close\r\n\r\n",
		body.len()
	)?;

	if method != "HEAD" {
		stream.write_all(&body)?;
	}

	Ok(())
}

/// The types the browser does not find out by itself. Without a charset, the one
/// in the page is used.
pub(super) fn mime(file: &Path) -> Option<&'static str> {
	let ext = file.extension()?.to_str()?.to_ascii_lowercase();

	Some(match ext.as_str() {
		"html" | "htm" => "text/html",
		"css" => "text/css",
		"js" | "mjs" => "text/javascript",
		"json" | "map" => "application/json",
		"svg" => "image/svg+xml",
		"wasm" => "application/wasm",
		"webmanifest" => "application/manifest+json",
		"xml" => "text/xml",
		"txt" | "md" | "csv" => "text/plain",
		_ => return None,
	})
}

#[cfg(test)]
mod tests {
	use std::io::Read;

	use super::*;

	fn site() -> tempfile::TempDir {
		let dir = tempfile::tempdir().unwrap();
		let root = dir.path();
		std::fs::create_dir_all(root.join("site/my blog")).unwrap();
		std::fs::write(root.join("site/my blog/index.html"), "<p>Blog").unwrap();
		std::fs::write(root.join("site/style.css"), "p {}").unwrap();
		std::fs::write(root.join(".env"), "SECRET").unwrap();

		dir
	}

	#[test]
	fn finds_files_of_the_project() {
		let dir = site();
		let root = dir.path();
		let blog = root.join("site/my blog/index.html");

		assert_eq!(
			find_file(root, "/site/my%20blog/index.html"),
			Some(blog.clone())
		);
		assert_eq!(find_file(root, "/site/my%20blog/"), Some(blog));

		for path in [
			"/site/my%20blog",
			"/nope.html",
			"/.env",
			"/%2eenv",
			"/site/../.env",
			"/site/%2e%2e/site/style.css",
			"/site/..%2f.env",
			"/site%5cstyle.css",
			"/",
		] {
			assert_eq!(find_file(root, path), None, "{path}");
		}
	}

	#[test]
	fn answers_requests() {
		let dir = site();
		let origin = serve(dir.path()).unwrap();
		let ask = |request: &str| {
			let mut stream = TcpStream::connect(origin.trim_start_matches("http://")).unwrap();
			write!(stream, "{request} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
			let mut answer = String::new();
			stream.read_to_string(&mut answer).unwrap();

			answer
		};

		let css = ask("GET /site/style.css?v=1");
		assert!(css.starts_with("HTTP/1.1 200 OK\r\n"), "{css}");
		assert!(css.contains("Content-Type: text/css\r\n"), "{css}");
		assert!(css.ends_with("\r\n\r\np {}"), "{css}");

		let folder = ask("GET /site/my%20blog");
		assert!(folder.contains("Location: my%20blog/\r\n"), "{folder}");
		assert!(ask("GET /.env").starts_with("HTTP/1.1 404 "));
		assert!(ask("POST /site/style.css").starts_with("HTTP/1.1 405 "));
	}
}
