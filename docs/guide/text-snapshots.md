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

## Options

| Option | |
|---|---|
| `--accept` | Save new and changed snapshots and pass |
| `--review` | Review new and changed snapshots right after |
| `--snapshots <dir>` | Where snapshots are stored. Default: `tests/snapshots` |
| `--root <dir>` | Project root. Default: the current folder |

`target`, `node_modules` and hidden folders are skipped. Remote stylesheets and scripts, and images, are not included.
