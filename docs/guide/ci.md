# CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install --git https://github.com/heroesofcode/html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test
```

When `CI` is set, nothing is written: the check only fails.
