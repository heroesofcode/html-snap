# Review changes

When a snapshot changes, the check fails and writes the new version next to the stored one:

| File | What it is |
|---|---|
| `page.snap.new` | the new text snapshot |
| `desktop.png.new` | the new screenshot |
| `desktop.diff.png` | the changed pixels, in red |

Accept or reject them:

```sh
cargo html-snap review     # one by one, showing what changed
cargo html-snap accept     # accept all
cargo html-snap reject     # reject all
cargo html-snap pending    # list them
```

To accept everything in one go, run `cargo html-snap test --accept`, or run the Rust tests with `HTML_SNAP_UPDATE=always`.
