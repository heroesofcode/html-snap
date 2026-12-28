# CI

`cargo html-snap test` exits with code 1 if a page is new or changed, so it can run as a CI step, in Rust projects and in other projects alike:

```yaml
- name: Install html-snap
  run: cargo install html-snap --features cli

- name: Check HTML snapshots
  run: cargo html-snap test --report html-snap-report.html
```

When `CI` is set, no snapshot is written: the check only fails. To see what changed, upload the [HTML report](/guide/review#html-report) as an artifact:

```yaml
- name: Upload the report
  if: failure()
  uses: actions/upload-artifact@v4
  with:
    name: html-snap-report
    path: html-snap-report.html
```

Download it from the page of the run and open it in a browser. It is one file with every text diff and image, including the screenshots of new pages. The report shows the content of your pages, so anyone who can download the artifact can see it.

`ubuntu-latest` on GitHub Actions comes with Chrome. The diff images are clearest when the stored screenshots are taken on the same kind of machine as CI.
