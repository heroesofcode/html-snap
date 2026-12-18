# Website example

A small landing page (`site/index.html` + `site/style.css`) tested on desktop and mobile with html-snap.

```
examples/website/
├── Cargo.toml          # html-snap as a dev-dependency
├── site/               # the page under test
│   ├── index.html
│   └── style.css
└── tests/
    ├── home.rs         # the snapshot test
    └── snapshots/site/index.html/
        ├── page.snap   # text snapshot
        ├── desktop.png
        └── mobile.png
```

```rust
use html_snap::assert_snapshot;

#[test]
fn home() {
    assert_snapshot("site/index.html");
}
```

## Run it

```sh
cd examples/website
cargo test
```

The test passes. Now change something in `site/style.css`, for example `--brown: #6b3e26;` to `--brown: #7a4630;`, and run `cargo test` again: the test fails, and `desktop.diff.png` and `mobile.diff.png` show what changed, in red.

Then run `cargo html-snap review` to accept or reject the change.

`cargo html-snap test` does the same check without the Rust test.
