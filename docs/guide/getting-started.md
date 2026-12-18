# Getting started

html-snap takes snapshots of HTML pages. If a page changes, the check fails and shows what changed.

## Two kinds of snapshots

| | Text snapshot | Screenshot |
|---|---|---|
| Run with | `cargo html-snap test` | `cargo test` with `assert_page_snapshot`; or `cargo html-snap test --screenshots`, to see what changed without failing |
| Stored as | `page.snap` | `desktop.png`, `mobile.png` |
| Catches | changes to the markup, text, CSS and JS | anything that changes on screen |
| Needs a browser | no | yes (Chrome or Chromium) |
| Needs Rust test code | no, works for any project | no with `--screenshots`; yes with `assert_page_snapshot` |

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

This installs the `cargo html-snap` command. Then check every page in the project:

```sh
cargo html-snap test
```

## Requirements

Chrome or Chromium is needed for screenshots (`assert_page_snapshot`, `cargo html-snap test --screenshots` and `cargo html-snap png`). Text snapshots (`cargo html-snap test`) do not need it.

If Chrome is not found, set `CHROME` to its binary:

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```
