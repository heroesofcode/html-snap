//! A small HTTP server for the tests that check pages served at a URL.

use std::io::BufRead;
use std::io::BufReader;
use std::io::Write;
use std::net::TcpListener;
use std::net::TcpStream;
use std::sync::Arc;

/// Status, such as `200 OK`, content type and body.
pub type Answer = (&'static str, &'static str, String);

/// Answers each path with `handler`, in its own thread. Returns the address.
pub fn serve(handler: impl Fn(&str) -> Answer + Send + Sync + 'static) -> String {
	serve_request(move |path, _| (handler(path), ""))
}

type Response = (Answer, &'static str);

/// Like `serve`, with request headers and optional extra response headers.
pub fn serve_request(
	handler: impl Fn(&str, &[String]) -> Response + Send + Sync + 'static,
) -> String {
	let listener = TcpListener::bind("127.0.0.1:0").unwrap();
	let origin = format!("http://{}", listener.local_addr().unwrap());
	let handler = Arc::new(handler);

	std::thread::spawn(move || {
		for stream in listener.incoming().flatten() {
			let handler = Arc::clone(&handler);
			std::thread::spawn(move || answer(stream, &*handler));
		}
	});

	origin
}

fn answer(mut stream: TcpStream, handler: &dyn Fn(&str, &[String]) -> Response) {
	let mut lines = BufReader::new(stream.try_clone().unwrap()).lines();
	let Some(Ok(request)) = lines.next() else {
		return;
	};

	let headers: Vec<_> = lines
		.map_while(std::result::Result::ok)
		.take_while(|l| !l.is_empty())
		.collect();

	let ((status, mime, body), extra) = handler(request.split(' ').nth(1).unwrap_or("/"), &headers);

	let _ = write!(
		stream,
		"HTTP/1.1 {status}\r\nContent-Type: {mime}\r\n{extra}Content-Length: {}\r\nConnection: close\r\n\r\n{body}",
		body.len()
	);
}
