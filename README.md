# html-snap

Visual snapshot tests for HTML pages. Give the path of an HTML file and a device: if anything on screen changes (text, color, font, spacing, size), the test fails.

## Usage

There are two ways to use it: the `cargo html-snap` command, with no test code and no browser, or `assert_page_snapshot` in Rust tests, which compares screenshots.

### Without tests: `cargo html-snap test`

```sh
cargo install --git https://github.com/heroesofcode/html-snap --features cli   # installs `cargo html-snap`

cargo html-snap test site/index.html     # one page
cargo html-snap test site                # every .html file in site/
cargo html-snap test                     # every .html file in the project
```

Like [insta](https://insta.rs), each page is checked against a text snapshot, `tests/snapshots/<page>/page.snap`. It holds the page normalized (one tag per line, attributes sorted, whitespace collapsed, comments dropped), followed by the local CSS and JavaScript files the page uses. No browser is needed. Formatting changes are ignored, while any change to the markup, the text, the styles or the scripts fails, with a diff:

```diff
         <div class="actions">
-          <a class="button" href="#plans">See plans</a>
+          <a class="button" href="#plans">View plans</a>
...
 --- css site/style.css ---
   :root {
-  --brown: #6b3e26;
+  --brown: #7a4630;
```

The command exits with code 1 if a page is new or changed, so it works as a CI step. It also works for projects that are not Rust.

| Option | |
|---|---|
| `--accept` | Save new and changed snapshots and pass |
| `--review` | Review new and changed snapshots right after |
| `--snapshots <dir>` | Where snapshots are stored. Default: `tests/snapshots` |
| `--root <dir>` | Project root. Default: the current folder |

`target`, `node_modules` and hidden folders are skipped. Remote stylesheets and scripts, and images, are not included.

### Screenshots for a README or to share: `cargo html-snap png`

```sh
cargo html-snap png site/index.html               # index-desktop.png and index-mobile.png
cargo html-snap png site/index.html -d mobile -o docs/
```

This only saves the image; nothing is compared. It needs Chrome or Chromium (see [Requirements](#requirements)).

### In Rust tests: `assert_page_snapshot`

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

Chrome or Chromium, for `assert_page_snapshot` and `cargo html-snap png` (`cargo html-snap test` does not need it). If it is not found, set `CHROME` to the binary, for example:

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```

## Snapshots

The first run saves the snapshot and fails, so you can check it. Snapshots go to `snapshots/` next to the test file (`tests/snapshots/` for `cargo html-snap test`), in a folder named after the HTML path:

```
tests/snapshots/site/index.html/
├── page.snap       # cargo html-snap test
├── desktop.png     # assert_page_snapshot
└── mobile.png
```

When a snapshot changes, the check fails and writes, next to the stored one:

- `page.snap.new`: the new text snapshot;
- `desktop.png.new`: the new screenshot, and `desktop.diff.png`, the changed pixels in red.

Accept or reject the changes:

```sh
cargo html-snap review                   # one by one
cargo html-snap accept                   # all
cargo html-snap reject                   # all
```

Or accept everything with `cargo html-snap test --accept`, or by running the tests with `HTML_SNAP_UPDATE=always`. On CI (`CI` set), nothing is written and the test only fails.

Commit the `.snap` and `.png` files. Screenshots depend on the system and its fonts, so take and compare them on the same kind of machine.

## Development

```sh
mise test            # unit tests
mise test-browser    # screenshot tests (need Chrome)
mise lint
```

## License

MIT, see [LICENSE](LICENSE).
