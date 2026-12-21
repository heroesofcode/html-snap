# Getting started

html-snap takes snapshots of HTML pages. If a page changes, the check fails and shows what changed.

## Install

With Rust:

```sh
cargo install html-snap --features cli
```

With Node.js:

```sh
npm install -D html-snap
npx html-snap test
```

With Python:

```sh
pip install html-snap
html-snap test
```

Or download it from the [latest release](https://github.com/heroesofcode/html-snap/releases/latest):

| System | File |
|---|---|
| macOS, Apple silicon | `html-snap-aarch64-apple-darwin.tar.gz` |
| macOS, Intel | `html-snap-x86_64-apple-darwin.tar.gz` |
| Linux, x64 | `html-snap-x86_64-unknown-linux-musl.tar.gz` |
| Linux, ARM | `html-snap-aarch64-unknown-linux-musl.tar.gz` |
| Windows | `html-snap-x86_64-pc-windows-msvc.zip` |

On macOS and Linux, for example:

```sh
curl -fsSL https://github.com/heroesofcode/html-snap/releases/latest/download/html-snap-x86_64-unknown-linux-musl.tar.gz | tar -xz html-snap
sudo mv html-snap /usr/local/bin
```

Without Rust, run `html-snap` wherever this guide says `cargo html-snap`: `html-snap test`, `html-snap review`. With npm, `npx html-snap test`.

## Check your pages

```sh
cargo html-snap test       # check every .html file
cargo html-snap review     # accept or reject what changed
```

The first run fails because every page is new. Accept the snapshots and commit them with your code. From then on, the check fails only when a page changes.

Each page gets its own folder, named after its path:

```
tests/snapshots/site/index.html/
├── page.snap       # text snapshot
├── desktop.png     # screenshot on desktop
└── mobile.png      # screenshot on mobile
```

The text snapshot decides whether the check passes. The screenshots are there to show what changed.

Is your page made by Django, React or another framework? [Check it by its URL](/guide/urls).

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

`cargo test` then does the same as `cargo html-snap test`, for that page. For the [scenarios](/guide/scenarios#in-rust-tests), use `assert_scenarios()`.

## Browser

Screenshots need Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium. html-snap [finds one for you](/guide/screenshots#browsers). Without a browser, you still get the text snapshot, and the check works the same.
