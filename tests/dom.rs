use html_snap::Settings;
use html_snap::assert_html_snapshot;

#[test]
fn simple_fragment() {
	assert_html_snapshot!(
		r#"<nav class="menu main"><a href="/">Home</a><a href="/about">About</a></nav>"#
	);
}

#[test]
fn full_document_with_redactions() {
	let html = r#"<!doctype html>
<html lang="en">
  <head>
    <title>Dashboard</title>
    <script nonce="r4nd0m">console.log("hi")</script>
  </head>
  <body>
    <!-- generated at build time -->
    <header data-v-7ba5bd90 class="css-1x2y3z header">Welcome back</header>
    <p>Last login: <time>2026-12-16 10:42</time></p>
    <div class="ad-banner">Buy now!</div>
  </body>
</html>"#;

	let settings = Settings::new()
		.ignore_attribute("nonce")
		.ignore_attribute("data-v-*")
		.redact_attribute_values(r"css-[a-z0-9]+", "css-[hash]")
		.redact("time")
		.remove(".ad-banner");

	assert_html_snapshot!("dashboard", html, &settings);
}
