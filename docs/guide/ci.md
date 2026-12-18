# CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test
```

When `CI` is set, no snapshot is written: the check only fails. With `--screenshots`, a changed screenshot still writes its `.diff.png`, so you can see what changed: upload it as an artifact.

```yaml
- name: Check HTML snapshots
  run: cargo html-snap test --screenshots

- name: Upload diff images
  if: always()
  uses: actions/upload-artifact@v4
  with:
    name: html-snap-diffs
    path: tests/snapshots/**/*.diff.png
```

Screenshots do not fail the check, so a `desktop.png` taken on macOS can be checked on Linux: only `page.snap` decides. The diff images are most useful when the stored screenshots are taken on the same kind of machine as CI. `ubuntu-latest` on GitHub Actions comes with Chrome.
