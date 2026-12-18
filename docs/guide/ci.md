# CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test
```

When `CI` is set, no snapshot is written: the check only fails. The diff images of the pages that changed are still written, so you can see what changed: upload them as an artifact.

```yaml
- name: Upload diff images
  if: failure()
  uses: actions/upload-artifact@v4
  with:
    name: html-snap-diffs
    path: tests/snapshots/**/*.diff.png
```

`ubuntu-latest` on GitHub Actions comes with Chrome. The diff images are clearest when the stored screenshots are taken on the same kind of machine as CI.
