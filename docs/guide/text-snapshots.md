# Text snapshots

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

## In Rust tests

```rust
use html_snap::assert_snapshot;

#[test]
fn home() {
    assert_snapshot("site/index.html");
}
```

`cargo test` then does what `cargo html-snap test` does for one page, screenshots of what changed included. The path is relative to the crate root, and the snapshots go to `snapshots/` next to the test file. Add html-snap with `cargo add --dev html-snap`.

## On Windows

Line endings do not matter: a `page.snap` checked out with CRLF by Git for Windows still matches. To keep LF in the files anyway, add this to `.gitattributes`:

```
*.snap text eol=lf
```

## Options

| Option | |
|---|---|
| `--url <url>` | Check a page [served at a URL](/guide/urls) instead of files |
| `--crawl` | Check [the whole site](/guide/urls#the-whole-site), following its links |
| `--max-pages <n>` | Most pages to check with `--crawl`. Default: 100 |
| `--scenario <name>` | Check only this [scenario](/guide/scenarios) |
| `--ignore <selector>` | Leave elements out of the snapshots of a site |
| `--accept` | Save new and changed snapshots and pass |
| `--visual` | Compare screenshots on every run and fail on pixel changes. Requires a Chromium-based browser |
| `--review` | Review new and changed snapshots right after |
| `--report <file>` | Write an [HTML report](/guide/review#html-report) of the run, with every diff and image |
| `-d`, `--device <desktop\|mobile>` | Devices to take screenshots on. Default: both |
| `--snapshots <dir>` | Where snapshots are stored. Default: `tests/snapshots` |
| `--root <dir>` | Project root. Default: the current folder |

`target`, `node_modules` and hidden folders are skipped. Remote stylesheets and scripts, and images, are not included.

## Screenshots of what changed

When a page is new or changed, `cargo html-snap test` also takes its screenshots, `desktop.png` and `mobile.png`, next to `page.snap`. When the page changed, they are compared with the stored ones and the [diff image](/guide/review#see-what-broke) shows what changed on screen:

```
FAIL  site/index.html
html-snap: snapshot mismatch: tests/snapshots/site/index.html/page.snap
...
html-snap: visual snapshot mismatch: tests/snapshots/site/index.html/desktop.png
6060 pixels differ (0.289%, allowed 0.000%)
Changed region: x 473..806, y 387..438 (334x52 px)
Diff image: tests/snapshots/site/index.html/desktop.diff.png
```

- By default, `page.snap` decides whether the check passes. With [`--visual`](/guide/screenshots#flag-visual-changes), screenshots also need to match.
- For HTML files, a matching text snapshot skips the browser by default.
- Screenshots need a Chromium-based browser. Without one, a warning is shown and only the text snapshots are checked.
- `--accept` saves the screenshots of every page.
