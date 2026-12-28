# Review changes

When a snapshot changes, the check fails and writes the new version next to the stored one:

| File | What it is |
|---|---|
| `page.snap.new` | the new text snapshot |
| `desktop.png.new` | the new screenshot |
| `desktop.diff.png` | the old screenshot, the new one and the changed pixels in red, side by side, with a box around what changed |

Accept or reject them:

```sh
cargo html-snap review     # one by one, showing what changed
```

To accept everything in one go, run `cargo html-snap test --accept`, or run the Rust tests with `HTML_SNAP_UPDATE=always`.

## See what broke

When a page changes, open `desktop.diff.png` or `mobile.diff.png` to see what changed:

![Reference, failure and difference side by side: the See plans button became See all our plans and pushed How it works to the right](/diff-example.png)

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

## HTML report

To see everything that changed in one place, write a report of the run:

```sh
cargo html-snap test --report html-snap-report.html
```

It has the pages, then the scenarios. Each one shows its text diff and its images by device, and a scenario also by [checkpoint](/guide/scenarios#checkpoints). The images are inside the file, so you can send it to someone or [upload it on CI](/guide/ci).

The path is relative to the root, and each run replaces the last report. An HTML file that is not a report is never overwritten, and reports are left out when html-snap looks for pages. Add the file to `.gitignore`.

Without `--visual`, screenshots are only taken when the text changes, so a change of pixels alone is not in the report.
