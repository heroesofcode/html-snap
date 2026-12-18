# Screenshots

`cargo html-snap test` and `assert_html_snapshot` take screenshots of the pages that are new or changed, to see what changed: see [Screenshots of what changed](/guide/text-snapshots#screenshots-of-what-changed). To make the screenshots the test itself, use `assert_page_snapshot`.

## Screenshot tests in Rust

Add html-snap to your dev-dependencies:

```sh
cargo add --dev html-snap
```

Or in `Cargo.toml`:

```toml
[dev-dependencies]
html-snap = "0.3"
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

This only saves the images, to put in a README or send to someone. Nothing is compared. It needs a Chromium-based browser.

## Browsers

Screenshots are taken with a Chromium-based browser: Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium. It is looked up in this order, on macOS, Linux and Windows:

1. `CHROME`, the path of a browser's binary. When it exists, no other browser is tried.
2. Your default browser, if it is Chromium-based.
3. Chrome, Chromium and Edge in their usual places.
4. The other browsers, and other places:
   - macOS: `/Applications` and `~/Applications`;
   - Linux: `PATH` and Flatpak apps;
   - Windows: `Program Files`, `%LOCALAPPDATA%` and the registry, so a Chrome installed for your user only is found.

If a browser does not start, the next one is used. If none is found, `cargo html-snap test` and `assert_html_snapshot` show a warning with the places searched and check only the text snapshots; `assert_page_snapshot` and `cargo html-snap png` fail.

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```

- Firefox and Safari are not supported: they are skipped when one is your default browser.
- A Flatpak browser only sees the folders it has permission to read. If it cannot open your pages, give it access with `flatpak override --user --filesystem=<folder> <app>`.
- Different browsers and versions can render a page a little differently. With `assert_page_snapshot`, set `CHROME` to use the same one everywhere.
