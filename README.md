# html-snap

Snapshot testing for HTML:

- **DOM snapshots**: HTML is parsed, normalized and pretty-printed, then compared to a `.html.snap` file.
- **Visual snapshots**: a PNG (usually a browser screenshot) is compared pixel by pixel (by default any changed pixel fails; tolerance is configurable), and a diff image is written on failure.

## Quick start

Pass the path of an HTML file and a device. It renders the page in headless Chrome and checks two snapshots: the DOM after JavaScript ran and a screenshot of the whole page. Any change fails the test: markup, text, color, font, spacing or size.

```rust
use html_snap::{assert_page_snapshot, Device};

#[test]
fn home_desktop() {
    assert_page_snapshot("site/index.html", Device::Desktop); // 1280x800
}

#[test]
fn home_mobile() {
    assert_page_snapshot("site/index.html", Device::Mobile);  // 390x844 @2x, mobile UA, touch
}
```

The path is relative to the crate root. Snapshots go to `snapshots/` next to the test file, in a folder that mirrors the HTML path:

```
tests/snapshots/site/index.html/
├── desktop.html.snap
├── desktop.png
├── mobile.html.snap
└── mobile.png
```

The screenshot covers the whole page, below the fold included, and also content that scrolls inside `body` or a `div`: those elements are expanded for the capture (the layout around them may shift) and restored afterwards. Content the page hides with `overflow: hidden` stays hidden. Animations, transitions, the text caret and scrollbars are disabled before capturing. Chrome is started once for the tests running at the same time and closed when they finish.

Needs Chrome or Chromium. Set `CHROME` to the binary if it is not found (for example Brave: `CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"`).

For mobile, the page needs `<meta name="viewport" content="width=device-width, initial-scale=1">`. Without it, the page is laid out 980px wide, the same as on a real phone.

## Usage

The rest of the API is for finer control.

```rust
use html_snap::{assert_html_snapshot, Settings};

#[test]
fn renders_card() {
    assert_html_snapshot!("<div class='card'><h1>Hello</h1></div>");
}

#[test]
fn dashboard() {
    let settings = Settings::new()
        .ignore_attribute("nonce")
        .ignore_attribute("data-v-*")              // prefix match
        .redact_attribute_values(r"css-[a-z0-9]+", "css-[hash]")
        .redact("time")                            // CSS selector: content -> [redacted]
        .remove(".ad-banner");                     // CSS selector: dropped
    assert_html_snapshot!("dashboard", render_dashboard(), &settings);
}
```

### With a real browser (feature `browser`)

Needs Chrome/Chromium (set `CHROME` to the binary if it is not found).

```rust
use html_snap::browser::Browser;
use html_snap::{assert_html_snapshot, assert_visual_snapshot, VisualSettings};

let browser = Browser::launch()?;
let page = browser.open("http://localhost:3000")?;
page.wait_for("#app[data-ready]")?;

assert_html_snapshot!("home_dom", page.html()?);
assert_visual_snapshot!("home", page.screenshot()?, &VisualSettings::new().max_diff_ratio(0.001));
```

Animations, transitions and the text caret are disabled, and web fonts are awaited, before anything is captured.

Other sources: `source::read_file`, `source::file_url`, and `source::fetch` (feature `http`, static HTML without JS).

## Snapshots and review

Snapshots live in `snapshots/` next to the test file:

| file                     | meaning                                   |
|--------------------------|-------------------------------------------|
| `mod__name.html.snap`    | DOM snapshot (commit it)                  |
| `mod__name.png`          | visual snapshot (commit it)               |
| `*.html.snap.new`, `*.png.new` | pending, waiting for review          |
| `mod__name.diff.png`     | changed pixels in red; if the size changed, pixels present in only one image in orange (area outside both is transparent) |

`HTML_SNAP_UPDATE` controls what happens on a mismatch: `new` (default, writes `.new` files), `always` (overwrites, test passes), `no` (default when `CI` is set).

```sh
cargo install --path . --features cli    # installs `cargo html-snap`
cargo html-snap pending                  # list
cargo html-snap review                   # accept / reject / skip one by one
cargo html-snap accept                   # accept all
cargo html-snap reject                   # reject all
```

## Normalization

- one element per line, indented;
- attributes sorted by name, `class` tokens sorted;
- whitespace in text collapsed, except in `pre`, `textarea`, `script` and `style`;
- comments dropped (`Settings::keep_comments(true)` to keep them).

Because whitespace is collapsed, a change that only matters through inline whitespace will not show up in a DOM snapshot. The visual snapshot catches it.

## Development

```sh
mise test            # unit + DOM tests
mise test-browser    # browser tests (need Chrome)
mise lint
```

## License

MIT, see [LICENSE](LICENSE).
