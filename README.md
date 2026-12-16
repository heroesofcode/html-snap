# html-snap

Snapshot testing for HTML:

- **DOM snapshots**: HTML is parsed, normalized and pretty-printed, then compared to a `.html.snap` file.
- **Visual snapshots**: a PNG (usually a browser screenshot) is compared pixel by pixel, with tolerance, and a diff image is written on failure.

## Usage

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
