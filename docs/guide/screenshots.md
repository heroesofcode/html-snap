# Screenshots

`cargo html-snap test` and `assert_snapshot` take screenshots of every page that is new or changed, next to its text snapshot. There is nothing else to run.

The page opens in a headless browser, JavaScript runs, and the whole page is captured, below the fold included:

| File | Screen |
|---|---|
| `desktop.png` | 1280x800 |
| `mobile.png` | 390x844 at 2x, mobile user agent and touch |

When a page changed, the [diff image](/guide/review#see-what-broke) shows what changed on screen.

- By default, the [text snapshot](/guide/text-snapshots) decides whether the check passes.
- An area that scrolls down inside the page is captured in full. One that scrolls sideways, such as a wide table, is captured as it is on the screen.
- In a scenario, [`full-page = false`](/guide/scenarios#only-the-screen) captures only the screen, or the whole dialog that covers it.
- For mobile, the page needs `<meta name="viewport" content="width=device-width, initial-scale=1">`, as on a real phone.

## Flag visual changes

Use `--visual` to compare screenshots on every run, including when the text snapshot matches. A pixel change fails the check and writes a `*.diff.png`. This works with HTML files, URLs and scenarios.

```sh
cargo html-snap test --visual --accept  # save the baselines
cargo html-snap test --visual           # check text and pixels
```

`--visual` requires a Chromium-based browser. Use the same OS, browser version and fonts when saving and checking baselines. Select a single device with `-d desktop` or `-d mobile`.

A page that shows today's date would fail every day: set [`date`](/guide/scenarios#the-same-every-day) in `html-snap.toml` to stop its clock.

## Example

A landing page on desktop and mobile, from [`examples/website`](https://github.com/heroesofcode/html-snap/tree/main/examples/website):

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

## Browsers

Screenshots are taken with a Chromium-based browser: Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium. It is looked up in this order, on macOS, Linux and Windows:

1. `CHROME`, the path of a browser's binary. When it exists, no other browser is tried.
2. Your default browser, if it is Chromium-based.
3. Chrome, Chromium and Edge in their usual places.
4. The other browsers, and other places:
   - macOS: `/Applications` and `~/Applications`;
   - Linux: `PATH` and Flatpak apps;
   - Windows: `Program Files`, `%LOCALAPPDATA%` and the registry, so a Chrome installed for your user only is found.

If a browser does not start, the next one is used. If none is found, a warning lists the places searched and local HTML files fall back to text snapshots by default. With `--visual`, missing screenshots fail the check.

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```

- Firefox and Safari are not supported: they are skipped when one is your default browser.
- A Flatpak browser only sees the folders it has permission to read. If it cannot open your pages, give it access with `flatpak override --user --filesystem=<folder> <app>`.
- Different browsers and versions can render a page a little differently. Set `CHROME` to use the same one everywhere.
