# Getting started

html-snap takes snapshots of HTML pages. If a page changes, the check fails and shows what changed.

## Install

```sh
cargo install html-snap --features cli
```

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

`cargo test` then does the same as `cargo html-snap test`, for that page.

## Browser

Screenshots need Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium. html-snap [finds one for you](/guide/screenshots#browsers). Without a browser, you still get the text snapshot, and the check works the same.
