# Website example

A small landing page (`site/index.html` + `site/style.css`) tested on desktop and mobile with html-snap.

```
examples/website/
├── Cargo.toml          # html-snap as a dev-dependency
├── site/               # the page under test
│   ├── index.html
│   └── style.css
└── tests/
    ├── home.rs         # the snapshot tests
    └── snapshots/site/index.html/
        ├── page.snap   # text snapshot, for `cargo html-snap test`
        ├── desktop.png
        └── mobile.png
```

```rust
use html_snap::{assert_page_snapshot, Device};

#[test]
fn home_desktop() {
    assert_page_snapshot("site/index.html", Device::Desktop);
}

#[test]
fn home_mobile() {
    assert_page_snapshot("site/index.html", Device::Mobile);
}
```

## Run it

```sh
cd examples/website
cargo test
```

Both tests pass. Now change something in `site/style.css`, for example `--brown: #6b3e26;` to `--brown: #7a4630;`, and run `cargo test` again: both tests fail, and next to each screenshot you get `*.png.new` (the new one) and `*.diff.png` (what changed, in red).

The same check without the Rust tests and without a browser, against `tests/snapshots/site/index.html/page.snap`:

```sh
cargo html-snap test
```

Undo the change and run `cargo html-snap reject`, or keep it and run `cargo html-snap accept`.

The stored screenshots were taken on macOS. On another system, fonts render differently, so run `HTML_SNAP_UPDATE=always cargo test` once to take your own.
