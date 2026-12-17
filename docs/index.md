---
layout: home

hero:
  name: html-snap
  text: Snapshot tests for HTML pages
  tagline: If the page changes, the test fails. Text snapshots for any project, and desktop and mobile screenshots from Rust tests.
  image:
    src: /logo.svg
    alt: html-snap
  actions:
    - theme: brand
      text: Get started
      link: /guide/getting-started
    - theme: alt
      text: View on GitHub
      link: https://github.com/heroesofcode/html-snap

features:
  - icon: 📝
    title: Text snapshots
    details: The page in a normalized form, with its local CSS and JavaScript. Formatting is ignored; any change to markup, text, styles or scripts fails with a diff.
    link: /guide/text-snapshots
  - icon: 📸
    title: Desktop and mobile screenshots
    details: The page opens in headless Chrome and the whole page is compared pixel by pixel, at 1280x800 and as a phone at 390x844.
    link: /guide/screenshots
  - icon: 🔍
    title: Review changes
    details: Changed snapshots are saved next to the stored ones, with the changed pixels in red. Accept or reject them one by one.
    link: /guide/review
  - icon: ✅
    title: Ready for CI
    details: Exits with code 1 when a page is new or changed and writes nothing when CI is set. Works in Rust projects and any other.
    link: /guide/ci
---
