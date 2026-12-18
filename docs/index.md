---
layout: home

hero:
  name: html-snap
  text: Snapshot tests for HTML pages
  tagline: If the page changes, the test fails. Text snapshots for any project, with screenshots of what changed, and desktop and mobile screenshot tests in Rust.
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
    details: The page in a normalized form, with its local CSS and JavaScript. Formatting is ignored; any change to markup, text, styles or scripts fails with a diff. From the CLI or from Rust tests.
    link: /guide/text-snapshots
  - icon: 📸
    title: Desktop and mobile screenshots
    details: The page opens in headless Chrome and the whole page is compared pixel by pixel, at 1280x800 and as a phone at 390x844.
    link: /guide/screenshots
  - icon: 🔍
    title: Review changes
    details: Changed snapshots are saved next to the stored ones, with an image showing before, after and the changed pixels side by side. Accept or reject them one by one.
    link: /guide/review
  - icon: ✅
    title: Ready for CI
    details: Exits with code 1 when a page is new or changed and writes no snapshot when CI is set, only the diff images. Works in Rust projects and any other.
    link: /guide/ci
---

<div class="see-what-broke">
  <p class="eyebrow">When a screenshot test fails</p>
  <h2 class="title">See what broke, <span class="accent">at a glance</span></h2>
  <p class="lead">
    No more opening three files and comparing them by eye. html-snap writes one image with the
    page before and after, the changed pixels in red, and a box around what changed.
  </p>

  <div class="shot">
    <img src="/diff-example.png" alt="Reference, failure and difference side by side: the See plans button became See all our plans and pushed How it works to the right">
  </div>

  <div class="legend">
    <div class="item">
      <span class="tag ref">Reference</span>
      <p>The stored screenshot, before the change.</p>
    </div>
    <div class="item">
      <span class="tag fail">Failure</span>
      <p>The new screenshot, after the change.</p>
    </div>
    <div class="item">
      <span class="tag diff">Difference</span>
      <p>The page faded, with the changed pixels in red and the region boxed.</p>
    </div>
  </div>

  <div class="terminal">
    <div class="bar"><span></span><span></span><span></span><em>cargo test</em></div>
    <pre><code><span class="err">html-snap: visual snapshot mismatch:</span> tests/snapshots/site/index.html/desktop.png
6060 pixels differ (0.289%, allowed 0.000%)
<span class="hl">Changed region: x 473..806, y 387..438 (334x52 px)</span>
Diff image: tests/snapshots/site/index.html/desktop.diff.png
Run `cargo html-snap review` to accept or reject it.</code></pre>
  </div>

  <p class="more"><a href="/html-snap/guide/review">How to review changes →</a></p>
</div>

<style>
.see-what-broke {
  max-width: 1152px;
  margin: 72px auto 24px;
  text-align: center;
}
.see-what-broke .eyebrow {
  margin: 0;
  font-size: 13px;
  font-weight: 600;
  letter-spacing: 0.08em;
  text-transform: uppercase;
  color: var(--vp-c-brand-1);
}
.see-what-broke .title {
  margin: 8px 0 0;
  padding: 0;
  border: none;
  font-size: 36px;
  line-height: 1.2;
  font-weight: 700;
}
.see-what-broke .accent {
  background: linear-gradient(120deg, #ff3b30, #ff9500);
  -webkit-background-clip: text;
  background-clip: text;
  color: transparent;
}
.see-what-broke .lead {
  max-width: 640px;
  margin: 16px auto 0;
  font-size: 17px;
  color: var(--vp-c-text-2);
}
.see-what-broke .shot {
  margin: 36px 0 0;
  padding: 10px;
  border-radius: 16px;
  background: var(--vp-c-bg-soft);
  border: 1px solid var(--vp-c-divider);
  box-shadow: 0 24px 60px -20px rgba(0, 0, 0, 0.25);
}
.see-what-broke .shot img {
  display: block;
  width: 100%;
  border-radius: 8px;
}
.see-what-broke .legend {
  display: grid;
  grid-template-columns: repeat(3, 1fr);
  gap: 16px;
  margin-top: 24px;
  text-align: left;
}
.see-what-broke .item {
  padding: 16px 20px;
  border-radius: 12px;
  background: var(--vp-c-bg-soft);
}
.see-what-broke .item p {
  margin: 8px 0 0;
  font-size: 14px;
  line-height: 1.5;
  color: var(--vp-c-text-2);
}
.see-what-broke .tag {
  display: inline-block;
  padding: 2px 10px;
  border-radius: 999px;
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
}
.see-what-broke .tag.ref { background: rgba(52, 199, 89, 0.15); color: #1f9d48; }
.see-what-broke .tag.fail { background: rgba(255, 149, 0, 0.15); color: #c96f00; }
.see-what-broke .tag.diff { background: rgba(255, 59, 48, 0.15); color: #e0261b; }
.see-what-broke .terminal {
  max-width: 760px;
  margin: 32px auto 0;
  border-radius: 12px;
  overflow: hidden;
  text-align: left;
  background: #1e1e24;
  box-shadow: 0 16px 40px -20px rgba(0, 0, 0, 0.4);
}
.see-what-broke .bar {
  display: flex;
  align-items: center;
  gap: 6px;
  padding: 10px 14px;
  background: #2a2a32;
}
.see-what-broke .bar span {
  width: 11px;
  height: 11px;
  border-radius: 50%;
  background: #ff5f57;
}
.see-what-broke .bar span:nth-child(2) { background: #febc2e; }
.see-what-broke .bar span:nth-child(3) { background: #28c840; }
.see-what-broke .bar em {
  margin-left: 8px;
  font-style: normal;
  font-size: 12px;
  color: #8a8a96;
}
.see-what-broke pre {
  margin: 0;
  padding: 16px 18px;
  overflow-x: auto;
  background: transparent;
}
.see-what-broke code {
  font-size: 13px;
  line-height: 1.7;
  color: #d4d4dc;
  background: transparent;
  padding: 0;
}
.see-what-broke .err { color: #ff6b62; }
.see-what-broke .hl { color: #6cb6ff; font-weight: 600; }
.see-what-broke .more { margin-top: 28px; }
.see-what-broke .more a { font-weight: 600; }
@media (max-width: 768px) {
  .see-what-broke { margin-top: 48px; }
  .see-what-broke .title { font-size: 28px; }
  .see-what-broke .legend { grid-template-columns: 1fr; }
}
</style>
