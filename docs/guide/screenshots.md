# Screenshots

## Screenshot tests from the CLI

No Rust test code needed, so it works in any project:

```sh
cargo html-snap test --screenshots              # text snapshot, desktop.png and mobile.png
cargo html-snap test --screenshots -d mobile    # text snapshot and mobile.png
```

Each page is checked as in `cargo html-snap test`, and a screenshot of the whole page on each device is compared pixel by pixel with `tests/snapshots/<page>/desktop.png` and `mobile.png`, next to `page.snap`. Without `--screenshots`, no browser is used.

The screenshots are there to see what changed, not to decide: only `page.snap` fails the check. A changed screenshot is reported as `diff`, with its [diff image](/guide/review#see-what-broke), and the check still passes if the text snapshot matches. Screenshots depend on the system and its fonts, so one taken on macOS never quite matches one taken on Linux; the text snapshot does.

```
ok    site/index.html
diff  site/index.html (desktop)
html-snap: visual snapshot mismatch: tests/snapshots/site/index.html/desktop.png
...
Diff image: tests/snapshots/site/index.html/desktop.diff.png

1 passed, 0 failed, 1 screenshots changed (they do not fail)
```

| Option | |
|---|---|
| `--screenshots` | Also compare screenshots, to see what changed. They do not fail the check. Needs Chrome or Chromium |
| `-d`, `--device <desktop\|mobile>` | Devices to compare. Default: both |

The other options of `cargo html-snap test` work the same.

## Screenshot tests in Rust

Add html-snap to your dev-dependencies:

```sh
cargo add --dev html-snap
```

Or in `Cargo.toml`:

```toml
[dev-dependencies]
html-snap = "0.2"
```

Write a test for each device:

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

## Example

A landing page tested on desktop and mobile, from [`examples/website`](https://github.com/heroesofcode/html-snap/tree/main/examples/website):

<div class="screenshots">
  <figure>
    <img src="/example-desktop.png" alt="Landing page on desktop">
    <figcaption>desktop.png</figcaption>
  </figure>
  <figure>
    <img src="/example-mobile.png" alt="Landing page on mobile">
    <figcaption>mobile.png</figcaption>
  </figure>
</div>

<style>
.screenshots { display: flex; gap: 16px; align-items: flex-start; }
.screenshots figure { margin: 0; }
.screenshots figure:first-child { flex: 3; }
.screenshots figure:last-child { flex: 1; }
.screenshots img { border: 1px solid var(--vp-c-divider); border-radius: 8px; }
.screenshots figcaption { text-align: center; font-size: 14px; color: var(--vp-c-text-2); }
</style>

## Save screenshots only

```sh
cargo html-snap png site/index.html                 # index-desktop.png and index-mobile.png
cargo html-snap png site/index.html -d mobile -o docs/
```

This only saves the images, to put in a README or send to someone. Nothing is compared. It needs Chrome or Chromium.
