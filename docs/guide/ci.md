# CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test
```

When `CI` is set, no snapshot is written: the check only fails. A changed screenshot still writes its `.diff.png`, so you can see what broke: upload it as an artifact.

```yaml
- name: Check HTML snapshots and screenshots
  run: cargo html-snap test --screenshots

- name: Upload diff images
  if: failure()
  uses: actions/upload-artifact@v4
  with:
    name: html-snap-diffs
    path: tests/snapshots/**/*.diff.png
```

Screenshots depend on the system and its fonts: a `desktop.png` taken on macOS will not match one taken on Linux. Take the stored screenshots on the same kind of machine as CI, for example in the CI job itself or a Linux container. `ubuntu-latest` on GitHub Actions comes with Chrome.
