# html-snap

Visual snapshot tests for HTML pages. Give the path of an HTML file and a device: if anything on screen changes (text, color, font, spacing, size), the test fails.

## Usage

```toml
[dev-dependencies]
html-snap = { git = "https://github.com/heroesofcode/html-snap" }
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

| Device | Screen |
|---|---|
| `Device::Desktop` | 1280x800 |
| `Device::Mobile` | 390x844 at 2x, mobile user agent and touch |

The path is relative to the crate root (where `Cargo.toml` is). The page is opened in headless Chrome, JavaScript runs, and a screenshot of the whole page is taken, below the fold included.

For mobile, the page needs `<meta name="viewport" content="width=device-width, initial-scale=1">`, as on a real phone.

A complete example, a landing page tested on desktop and mobile, is in [`examples/website`](examples/website).

## Requirements

Chrome or Chromium. If it is not found, set `CHROME` to the binary, for example:

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```

## Snapshots

The first run saves the screenshot and fails, so you can check it. Screenshots go to `snapshots/` next to the test file, in a folder named after the HTML path:

```
tests/snapshots/site/index.html/
├── desktop.png
└── mobile.png
```

When a screenshot changes, the test fails and writes, next to the stored one:

- `desktop.png.new`: the new screenshot;
- `desktop.diff.png`: the changed pixels in red.

Accept or reject the changes:

```sh
cargo install --git https://github.com/heroesofcode/html-snap --features cli   # installs `cargo html-snap`
cargo html-snap review                   # one by one
cargo html-snap accept                   # all
cargo html-snap reject                   # all
```

Or run the tests with `HTML_SNAP_UPDATE=always` to accept everything. On CI (`CI` set), nothing is written and the test only fails.

Commit the `.png` files. Screenshots depend on the system and its fonts, so take and compare them on the same kind of machine.

## Development

```sh
mise test            # unit tests
mise test-browser    # screenshot tests (need Chrome)
mise lint
```

## License

MIT, see [LICENSE](LICENSE).
