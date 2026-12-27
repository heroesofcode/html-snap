# html-snap

[![crates.io](https://img.shields.io/crates/v/html-snap.svg?color=orange)](https://crates.io/crates/html-snap)
[![npm](https://img.shields.io/npm/v/html-snap.svg?color=CB3837)](https://www.npmjs.com/package/html-snap)
[![PyPI](https://img.shields.io/pypi/v/html-snap.svg?color=3775A9)](https://pypi.org/project/html-snap/)
[![docs.rs](https://img.shields.io/docsrs/html-snap)](https://docs.rs/html-snap)
[![site](https://img.shields.io/badge/site-html--snap-7C3AED)](https://heroesofcode.github.io/html-snap/)

Snapshot tests for HTML pages, written in Rust 🦀. If a page changes, the test fails and shows you what changed:

![Reference, failure and difference side by side: the "See plans" button became "See all our plans" and pushed "How it works" to the right](https://raw.githubusercontent.com/heroesofcode/html-snap/main/docs/public/diff-example.png)

## Quick start

It works in any project with HTML files, not only Rust ones:

```sh
cargo install html-snap --features cli

cargo html-snap test       # check every .html file
cargo html-snap review     # accept or reject what changed
```

No Rust? Use `npx html-snap test` or `pip install html-snap`, or [download the executable](https://heroesofcode.github.io/html-snap/guide/getting-started#install) and run `html-snap test`.

The first run fails because every page is new. Accept the snapshots and commit them with your code. From then on, the check fails only when a page changes.

Each page gets a text snapshot of its HTML, CSS and JavaScript, and desktop and mobile screenshots. No browser installed? You still get the text snapshot, and the check works the same.

## Django, React and other apps

Start your server and give the URL of the page, which is compared as rendered by the browser:

```sh
cargo html-snap test --url http://localhost:8000/login/    # one page
cargo html-snap test --url http://localhost:8000 --crawl   # the whole site, following its links
```

See the [guide](https://heroesofcode.github.io/html-snap/guide/urls).

## After a click or a form

To check the error of a form or an open menu, write a [scenario](https://heroesofcode.github.io/html-snap/guide/scenarios) in `html-snap.toml`. It works with files and with a URL:

```toml
[[scenario]]
name = "login-error"
page = "/site/login.html"
steps = [{ click = "button" }, { wait-for = ".error" }]
```

## In Rust tests

```sh
cargo add --dev html-snap
```

```rust
use html_snap::assert_snapshot;

#[test]
fn home() {
    assert_snapshot("site/index.html");
}
```

`cargo test` then checks that page as `cargo html-snap test` does, and `assert_scenarios()` [the scenarios](https://heroesofcode.github.io/html-snap/guide/scenarios#in-rust-tests). See [`examples`](examples) for a complete project.

## Guide

- [Text snapshots](https://heroesofcode.github.io/html-snap/guide/text-snapshots): what is compared, and all the options
- [Django, React and other apps](https://heroesofcode.github.io/html-snap/guide/urls): check pages served at a URL
- [Screenshots](https://heroesofcode.github.io/html-snap/guide/screenshots): devices and supported browsers
- [Review changes](https://heroesofcode.github.io/html-snap/guide/review): accept, reject and read the diff image
- [CI](https://heroesofcode.github.io/html-snap/guide/ci): run it on GitHub Actions

## License

MIT, see [LICENSE](LICENSE).
