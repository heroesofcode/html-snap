# Getting started

html-snap takes snapshots of HTML pages. If a page changes, the check fails and shows what changed.

## Two kinds of snapshots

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

This installs the `cargo html-snap` command. Then check every page in the project:

```sh
cargo html-snap test
```

## Requirements

A Chromium-based browser (Chrome, Edge, Brave, Arc, Vivaldi, Opera or Chromium) is needed for screenshots (`assert_page_snapshot` and `cargo html-snap png`). `cargo html-snap test` uses it for the screenshots of what changed, and without it checks only the text snapshots.

Your default browser is used if it is Chromium-based, then any other one found: see [Browsers](/guide/screenshots#browsers). To choose one, set `CHROME` to its binary:

```sh
CHROME="/Applications/Brave Browser.app/Contents/MacOS/Brave Browser" cargo test
```
