# html-snap

[![crates.io](https://img.shields.io/crates/v/html-snap.svg)](https://crates.io/crates/html-snap)
[![docs.rs](https://img.shields.io/docsrs/html-snap)](https://docs.rs/html-snap)
[![site](https://img.shields.io/badge/site-html--snap-orange)](https://heroesofcode.github.io/html-snap/)

Snapshot tests for HTML pages, written in Rust 🦀. If the page changes, the test fails. It can also take desktop and mobile screenshots.

- [How it works](#how-it-works)
- [Install](#install)
- [Check pages: `cargo html-snap test`](#check-pages-cargo-html-snap-test)
- [Take screenshots: `cargo html-snap png`](#take-screenshots-cargo-html-snap-png)
- [Tests in Rust: `assert_html_snapshot`, `assert_page_snapshot`](#tests-in-rust)
- [Review changes](#review-changes) · [see what broke](#see-what-broke)
- [CI](#ci)
- [Requirements](#requirements)

## How it works

There are two kinds of snapshots:

| | Text snapshot | Screenshot |
|---|---|---|
| Run with | `cargo html-snap test`, or `cargo test` with `assert_html_snapshot` | taken with the text snapshot when a page is new or changed, to see what changed; or `cargo test` with `assert_page_snapshot`, as the test itself |
| Stored as | `page.snap` | `desktop.png`, `mobile.png` |
| Catches | changes to the markup, text, CSS and JS | anything that changes on screen |
| Needs a browser | no | yes (Chromium-based) |
| Needs Rust test code | no with `cargo html-snap test`, so it works for any project | no, except with `assert_page_snapshot` |

Each page gets its own folder, named after its path:

```
tests/snapshots/site/index.html/
├── page.snap       # text snapshot
├── desktop.png     # screenshot on desktop
└── mobile.png      # screenshot on mobile
```

The first run saves the snapshot and fails, so you can check it. Commit the snapshot files with your code.

## Install

```sh
cargo install html-snap --features cli
```

This installs the `cargo html-snap` command.

## Check pages: `cargo html-snap test`

```sh
cargo html-snap test                     # every .html file in the project
cargo html-snap test site                # every .html file in site/
cargo html-snap test site/index.html     # one page
```

Each page is compared with `tests/snapshots/<page>/page.snap`. The snapshot holds the page in a normalized form, followed by the local CSS and JavaScript files the page uses:

- formatting changes are ignored: indentation, line breaks, attribute order, comments;
- any change to the markup, the text, the styles or the scripts fails, with a diff.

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

| Option | |
|---|---|
| `--accept` | Save new and changed snapshots and pass |
| `--review` | Review new and changed snapshots right after |
| `-d`, `--device <desktop\|mobile>` | Devices to take screenshots on. Default: both |
| `--snapshots <dir>` | Where snapshots are stored. Default: `tests/snapshots` |
| `--root <dir>` | Project root. Default: the current folder |

`target`, `node_modules` and hidden folders are skipped. Remote stylesheets and scripts, and images, are not included.

### Screenshots of what changed

When a page is new or changed, `cargo html-snap test` also takes its screenshots, `desktop.png` and `mobile.png`, next to `page.snap`. When the page changed, they are compared with the stored ones and the [diff image](#see-what-broke) shows what changed on screen:

```
FAIL  site/index.html
html-snap: snapshot mismatch: tests/snapshots/site/index.html/page.snap
...
html-snap: visual snapshot mismatch: tests/snapshots/site/index.html/desktop.png
6060 pixels differ (0.289%, allowed 0.000%)
Changed region: x 473..806, y 387..438 (334x52 px)
Diff image: tests/snapshots/site/index.html/desktop.diff.png
```

- Only `page.snap` decides whether the check passes. Screenshots depend on the system and its fonts, so one taken on macOS never quite matches one taken on Linux; the text snapshot does.
- A page that did not change does not open the browser.
- Screenshots need a Chromium-based browser. Without one, a warning is shown and only the text snapshots are checked.
- `--accept` saves the screenshots of every page.

## Take screenshots: `cargo html-snap png`

```sh
cargo html-snap png site/index.html                 # index-desktop.png and index-mobile.png
cargo html-snap png site/index.html -d mobile -o docs/
```

This only saves the images, to put in a README or send to someone. Nothing is compared. It needs a Chromium-based browser.

## Tests in Rust

Add html-snap to your dev-dependencies:

```sh
cargo add --dev html-snap
```

Or in `Cargo.toml`:

```toml
[dev-dependencies]
html-snap = "0.3"
```

### Text snapshot tests: `assert_html_snapshot`

```rust
use html_snap::assert_html_snapshot;

#[test]
fn home() {
    assert_html_snapshot("site/index.html");
}
```

Then run `cargo test`. It does what `cargo html-snap test` does for one page: the page is compared with its text snapshot, `page.snap`, and the test fails if the page is new or changed. When it is, screenshots on desktop and mobile are taken too, and a changed one gets a [diff image](#see-what-broke), so you see what changed on screen.

The screenshots never fail the test, so it passes or fails the same on macOS, Linux and Windows. Without a Chromium-based browser, a warning is printed and only the text snapshot is checked. A page that did not change does not open the browser.

### Screenshot tests: `assert_page_snapshot`

Here the screenshot is the test: write one for each device.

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

Then run `cargo test`. The page opens in headless Chrome, JavaScript runs, and a screenshot of the whole page, below the fold included, is compared pixel by pixel with the stored one. The screenshots go to `snapshots/` next to the test file.

| Device | Screen |
|---|---|
| `Device::Desktop` | 1280x800 |
| `Device::Mobile` | 390x844 at 2x, mobile user agent and touch |

- The HTML path is relative to the crate root, where `Cargo.toml` is.
- For mobile, the page needs `<meta name="viewport" content="width=device-width, initial-scale=1">`, as on a real phone.
- Screenshots depend on the system and its fonts. Take and compare them on the same kind of machine.

A complete example, a landing page tested on desktop and mobile, is in [`examples`](examples).

## Review changes

When a snapshot changes, the check fails and writes the new version next to the stored one:

| File | What it is |
|---|---|
| `page.snap.new` | the new text snapshot |
| `desktop.png.new` | the new screenshot |
| `desktop.diff.png` | the old screenshot, the new one and the changed pixels in red, side by side, with a box around what changed |

Accept or reject them:

```sh
cargo html-snap review     # one by one, showing what changed
cargo html-snap accept     # accept all
cargo html-snap reject     # reject all
cargo html-snap pending    # list them
```

To accept everything in one go, run `cargo html-snap test --accept`, or run the Rust tests with `HTML_SNAP_UPDATE=always`.

### See what broke

When a page changes, open `desktop.diff.png` or `mobile.diff.png` to see what changed:

![Reference, failure and difference side by side: the "See plans" button became "See all our plans" and pushed "How it works" to the right](https://raw.githubusercontent.com/heroesofcode/html-snap/main/docs/public/diff-example.png)

- **Reference**: the stored screenshot, before the change.
- **Failure**: the new screenshot, after the change.
- **Difference**: the page faded, with the changed pixels in red.

The blue box marks the changed region in all three. The test message gives the same region, so you know where to look even without opening the image:

```
html-snap: visual snapshot mismatch: tests/snapshots/site/index.html/desktop.png
6060 pixels differ (0.289%, allowed 0.000%)
Changed region: x 473..806, y 387..438 (334x52 px)
```

If the page got taller or shorter, each title shows its screenshot's size, and the part that exists in only one of them is orange in the difference.

## CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test
```

When `CI` is set, no snapshot is written: the check only fails. The diff images of the pages that changed are still written, so you can see what changed: upload them as an artifact.

```yaml
- name: Upload diff images
  if: failure()
  uses: actions/upload-artifact@v4
  with:
    name: html-snap-diffs
    path: tests/snapshots/**/*.diff.png
```

`ubuntu-latest` on GitHub Actions comes with Chrome. The diff images are clearest when the stored screenshots are taken on the same kind of machine as CI.

## Requirements

A Chromium-based browser (Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium) is needed for `assert_page_snapshot` and `cargo html-snap png`. `cargo html-snap test` uses it for the screenshots of what changed, and without it checks only the text snapshots.

Your default browser is used if it is Chromium-based, then any other one found: see [Browsers](https://heroesofcode.github.io/html-snap/guide/screenshots#browsers). To choose one, set `CHROME` to its binary:

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```

## License

MIT, see [LICENSE](LICENSE).
