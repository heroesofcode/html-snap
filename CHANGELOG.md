# Changelog

All notable changes to this project are documented here.

## [0.10.0](https://github.com/heroesofcode/html-snap/compare/v0.9.0...v0.10.0) - 2026-12-30

html-snap 0.10.0 does more with [`date`](https://heroesofcode.github.io/html-snap/guide/scenarios#the-same-every-day), the setting that stops the clock of your pages: a scenario can have its own, and it now applies to the screenshots of `.html` files too. If you have a `date` and use `--visual` on `.html` files, save the baselines again once.

### Added

- **`date` in a scenario:** checks a screen that only shows on some days, such as a Christmas banner or an expired offer. Before, there was only the `date` at the top of `html-snap.toml`, the same for all the scenarios:
  ```toml
  date = "2026-06-10T12:00:00Z"

  [[scenario]]
  name = "home-christmas"
  page = "/index.html"
  date = "2026-12-25T12:00:00Z"
  steps = [{ wait-for = ".christmas" }]
  ```
  It is used instead of the one at the top, and scenarios without a `date` still use that one. The steps of a `[session.<name>]` also keep the one at the top, because scenarios share the login. An invalid `date` fails with the name of its scenario. ([#75](https://github.com/heroesofcode/html-snap/pull/75))

### Changed

- **`date` in the screenshots of `.html` files:** the `date` at the top of `html-snap.toml` now also applies to the files checked without a scenario, in the command and in `assert_snapshot`. Before, their screenshots used the real time, so a page that shows today's date failed every day with `--visual`. If you already have a `date` and baselines of these files, check them and save them again once:
  ```sh
  cargo html-snap test --visual --accept
  ```
  Their text snapshots do not change: they are of the file, before any JavaScript. Without a `date`, the screenshots still use the real time. ([#75](https://github.com/heroesofcode/html-snap/pull/75))

**Full Changelog**: https://github.com/heroesofcode/html-snap/compare/v0.9.0...v0.10.0

## [0.9.0](https://github.com/heroesofcode/html-snap/compare/v0.8.0...v0.9.0) - 2026-12-28

html-snap 0.9.0 catches changes that only show in the pixels, with `--visual`, and puts everything a run found in one HTML file, with `--report`. [Scenarios](https://heroesofcode.github.io/html-snap/guide/scenarios) can now check the page in the middle of the steps, log in once for all of them, and answer API requests from files. If you match on `Step` or build a `PageCheck` in Rust, there are two breaking changes.

### Added

- **`--visual`:** compares the screenshots on every run, and fails if a pixel changed, even when the text snapshot is the same. It works with HTML files, URLs and scenarios, and writes a `*.diff.png` of what changed:
  ```sh
  cargo html-snap test --visual --accept  # save the baselines
  cargo html-snap test --visual           # check text and pixels
  ```
  Before, only the text snapshot decided, so a change of color or spacing passed; without `--visual`, it is still so. It needs a Chromium-based browser, and a screenshot that cannot be taken fails the check. Screenshots depend on the system and its fonts: save and check them on the same system, with the same browser version. ([#66](https://github.com/heroesofcode/html-snap/pull/66))
- **`--report <file>`:** writes one HTML file with every text diff and image of the run, by page, scenario, checkpoint and device:
  ```sh
  cargo html-snap test --report html-snap-report.html
  ```
  The images are inside the file, so you can send it to someone or [upload it on CI](https://heroesofcode.github.io/html-snap/guide/ci), where it also has the screenshots of new pages. Each run replaces the last report, but an HTML file that is not a report is never overwritten. Without `--visual`, a change of pixels alone is not in the report. It shows the content of your pages to anyone who can open it. ([#70](https://github.com/heroesofcode/html-snap/pull/70))
- **`checkpoint` step:** checks the page at that point of the scenario, such as an open menu or a validation error, and then goes on. Before, only the end of the scenario was checked, and each state needed a scenario of its own:
  ```toml
  steps = [
    { click = "@open-menu" },
    { checkpoint = "menu-open" },
    { click = "@submit" },
    { checkpoint = "validation", selector = "@form-error" },
  ]
  ```
  Each one has its own text snapshot and screenshots, in `checkpoints/<name>/` inside the folder of the scenario, so its name must be unique there. `selector` crops the screenshot to one element; the text snapshot is still of the whole page. The end of the scenario is checked as before. ([#68](https://github.com/heroesofcode/html-snap/pull/68))
- **`[session.<name>]`:** write the login once, and start the scenarios that need it already signed in. Before, each scenario had to repeat the steps of the login:
  ```toml
  [session.member]
  page = "/login/"
  steps = [
    { fill = "label=Email", with = "member@example.test" },
    { fill = "label=Password", with = "test-password" },
    { click = "text=Sign in" },
    { wait-for = "@account-menu" },
  ]

  [[scenario]]
  name = "orders"
  page = "/orders/"
  session = "member"
  steps = []
  ```
  The login runs once for each device, the first time it is needed, and each scenario gets its own copy of the cookies, `localStorage` and `sessionStorage`. They stay in memory, only for that run. What changes on the server, such as the database or a logout that ends the session there, is still shared between scenarios. A session cannot have checkpoints, and must end on the same origin as the scenario. ([#69](https://github.com/heroesofcode/html-snap/pull/69))
- **`fixtures`:** answers requests of the browser with files of the project, so a page that loads data from an API is always the same, and an error is easy to show:
  ```toml
  fixtures = [{ path = "/api/orders?view=recent", file = "tests/fixtures/orders.json" }]

  [[scenario]]
  name = "orders-unavailable"
  page = "/orders/"
  fixtures = [
    { path = "/api/orders?view=recent", file = "tests/fixtures/orders-error.json", status = 503 },
  ]
  steps = [{ wait-for = "text=Orders unavailable" }]
  ```
  The list at the top is for URLs, sessions and scenarios, and a scenario can replace an answer for itself. The method, the path and the query must match exactly; other requests go on as usual. `method`, `content-type` and `headers` can also be set. Only requests made by the browser are answered, not those made by the server of the site. ([#69](https://github.com/heroesofcode/html-snap/pull/69))

### Changed

- **Breaking, `Step::Checkpoint`:** for those who use html-snap as a Rust library, `Step` has a new variant. A `match` on it needs an arm for it, or `_`:
  ```rust
  match step {
      Step::Checkpoint { name, selector } => { /* ... */ }
      _ => { /* ... */ }
  }
  ```
  `html-snap.toml` needs no change. ([#68](https://github.com/heroesofcode/html-snap/pull/68))
- **Breaking, `PageCheck::changes`:** `PageCheck` has a new field, used by the report. It is hidden from the documentation and may change in any version. Code that only reads the `PageCheck` returned by `check_page` needs no change; code that builds one with `PageCheck { .. }` no longer compiles without it. ([#70](https://github.com/heroesofcode/html-snap/pull/70))

**Full Changelog**: https://github.com/heroesofcode/html-snap/compare/v0.8.0...v0.9.0

## [0.8.0](https://github.com/heroesofcode/html-snap/compare/v0.7.0...v0.8.0) - 2026-12-21

html-snap 0.8.0 makes [scenarios](https://heroesofcode.github.io/html-snap/guide/scenarios) easier to write and to keep: find elements by their `data-testid`, text or label instead of a CSS selector, move the mouse over a menu and press keys, and run the scenarios from `cargo test`. If you match on `Step` in Rust, there is one breaking change.

### Added

- **`@name` for the `data-testid`:** in a step, `@name` is the element with `data-testid="name"`. A selector such as `[onclick='addSection()']` or a class breaks when the code or the CSS changes, even if the page looks the same; the attribute is only there for the tests, as in Testing Library, Playwright and Cypress, so projects that already have it can use the same names:
  ```html
  <button onclick="addSection()" data-testid="add-section">Add</button>
  ```
  ```toml
  steps = [{ click = "@add-section" }]
  ```
  Before, the same element had to be written as `[data-testid=add-section]`. CSS selectors work as before, and both can be mixed in one scenario. ([#51](https://github.com/heroesofcode/html-snap/pull/51))
- **`text=` and `label=`:** find the element by what the person sees, with no attribute to add to the page:
  ```toml
  steps = [
    { fill = "label=Email", with = "ana@example.com" },
    { click = "text=Sign in" },
    { wait-for = "text=Wrong password" },
  ]
  ```
  `text=Sign in` is the innermost element whose text is exactly "Sign in", spaces at the ends and repeated ones aside. `label=Email` is the field of the `<label>` with that text, by `for` or around it, or the element with `aria-label="Email"`. Of several, the first visible one is used, so the copy of a button in a closed mobile menu, hidden with `display: none` or `visibility: hidden`, is left aside; a copy hidden in another way, such as by `overflow: hidden`, still counts, and then `@` or a CSS selector is the way. The text changes with the language of the site, and `@` does not. ([#55](https://github.com/heroesofcode/html-snap/pull/55))
- **`hover` step:** `{ hover = "#menu" }` moves the mouse over an element, for a menu that opens with `:hover` or `mouseenter`. Its `:hover` stays, also in the screenshots, until a `click` elsewhere or another `hover`, and clicking an item of its menu keeps the menu open:
  ```toml
  steps = [{ hover = "text=Products" }, { click = "text=Pricing" }]
  ```
  Only CSS `:hover` is kept: a menu that closes on `mouseleave` closes as in the browser if the page moves under the mouse. ([#53](https://github.com/heroesofcode/html-snap/pull/53))
- **`press` step:** `{ press = "Enter" }` presses a key in the element that has the focus, the field of the last `fill` or the page: `Enter` sends a form, `Escape` closes a dialog. Other keys are `Tab`, `ArrowDown`, `Backspace` and the names of [`KeyboardEvent.key`](https://developer.mozilla.org/en-US/docs/Web/API/UI_Events/Keyboard_event_key_values). Before, a form could only be sent by clicking its button. ([#53](https://github.com/heroesofcode/html-snap/pull/53))
- **`assert_scenarios()` in Rust tests:** checks every scenario of `html-snap.toml` from `cargo test`, as `cargo html-snap test` does, on desktop and mobile:
  ```rust
  use html_snap::assert_scenarios;

  #[test]
  fn scenarios() {
      assert_scenarios();
  }
  ```
  The snapshots are in `snapshots/` next to the test file, so `tests/scenarios.rs` shares `tests/snapshots` with the command. Before, scenarios only ran with the command. It fails if there is no scenario, and with `url` in `html-snap.toml` the site must be running. The library now depends on `toml`. ([#54](https://github.com/heroesofcode/html-snap/pull/54))

### Changed

- **Breaking, `Step::Hover` and `Step::Press`:** for those who use html-snap as a Rust library, `Step` has two new variants. A `match` on it needs an arm for them, or `_`:
  ```rust
  match step {
      Step::Hover { selector } => { /* ... */ }
      Step::Press { key } => { /* ... */ }
      _ => { /* ... */ }
  }
  ```
  `html-snap.toml` needs no change. ([#53](https://github.com/heroesofcode/html-snap/pull/53))

**Full Changelog**: https://github.com/heroesofcode/html-snap/compare/v0.7.0...v0.8.0

## [0.7.0](https://github.com/heroesofcode/html-snap/compare/v0.6.0...v0.7.0) - 2026-12-20

html-snap 0.7.0 fixes screenshots that came out wider than the device, and adds `full-page = false` to [scenarios](https://heroesofcode.github.io/html-snap/guide/scenarios#only-the-screen), for dialogs that showed up in the middle of the page. If you build a `Scenario` in Rust, there is one breaking change.

### Added

- **`full-page = false` in a scenario:** the screenshots are only of what is on the screen when the steps end, as the person sees it. Before, they were always of the whole page, and a dialog or anything else with `position: fixed` showed up in the middle of it:
  ```toml
  [[scenario]]
  name = "help"
  page = "/site/index.html"
  full-page = false
  steps = [{ click = "#open-help" }]
  ```
  If a dialog covers the screen and scrolls, it is captured whole, down to its end, up to 16,384 pixels of the image. Without this setting, scenarios still capture the whole page. The text snapshot is the same either way, so a scenario you already have does not take new screenshots by itself: use `--accept`. ([#45](https://github.com/heroesofcode/html-snap/pull/45))

### Changed

- **Breaking, `Scenario::full_page`:** for those who use html-snap as a Rust library, `Scenario` has a new public field. Add `full_page: true` where you build one to keep the screenshots of the whole page:
  ```rust
  Scenario {
      name: "help".into(),
      url: "http://localhost:8000/".into(),
      steps,
      full_page: true,
  }
  ```
  `html-snap.toml` needs no change. ([#45](https://github.com/heroesofcode/html-snap/pull/45))

### Fixed

- **Screenshots wider than the device:** an area that scrolls sideways, such as a wide table, was opened to its full width and made the whole screenshot wider than the screen. Now it is captured as it is on the screen, so the part you have to scroll sideways to see is not in the image. Areas that scroll down are still captured in full. ([#45](https://github.com/heroesofcode/html-snap/pull/45))

**Full Changelog**: https://github.com/heroesofcode/html-snap/compare/v0.6.0...v0.7.0

## [0.6.0](https://github.com/heroesofcode/html-snap/compare/v0.5.0...v0.6.0) - 2026-12-19

html-snap 0.6.0 runs [scenarios](https://heroesofcode.github.io/html-snap/guide/scenarios) on the `.html` files of your project, with no server to start. It also adds two settings, `date` and `offline`, for pages that show today's date or load data from an API.

### Added

- **Scenarios in files:** without `url` in `html-snap.toml`, the `page` of a scenario is a file, from the root of the project. Before, scenarios only worked on a site that was already being served. html-snap now serves the project to the browser while it runs, only to your computer and without hidden files such as `.env`:
  ```toml
  [[scenario]]
  name = "login-error"
  page = "/site/login.html"
  steps = [
    { click = "button" },
    { wait-for = ".error" },
  ]
  ```
  `html-snap test` checks the `.html` files and the scenarios together, and `--scenario login-error` checks only that one. If the file does not exist, the error says which scenario is wrong. Scenarios need a Chromium-based browser. ([#43](https://github.com/heroesofcode/html-snap/pull/43))
- **`date` setting:** stops the clock of the pages at a fixed time and puts them in UTC, so a page with today's date has the same snapshot every day, on any computer:
  ```toml
  date = "2026-06-10T12:00:00Z"
  ```
  Timers still run, but code that waits for the clock to move, such as `debounce` of lodash, never finishes waiting. Web workers still see the real time. ([#43](https://github.com/heroesofcode/html-snap/pull/43))
- **`offline` setting:** with `offline = true`, a page only reaches its own site. Requests to APIs, fonts and scripts of other sites fail, and so do WebSockets, also inside web workers. An API at another port counts as another site. ([#43](https://github.com/heroesofcode/html-snap/pull/43))
- **`UrlChecker::fixed_date` and `UrlChecker::offline`:** the same two settings, for those who use html-snap as a Rust library. ([#43](https://github.com/heroesofcode/html-snap/pull/43))

`date` and `offline` apply to scenarios and to pages served at a URL, such as Django and React apps. They do not change how `.html` files are checked without a scenario.

### Changed

- **`--ignore` without a URL:** `--ignore`, and `ignore` in `html-snap.toml`, now also work on scenarios in files. ([#43](https://github.com/heroesofcode/html-snap/pull/43))

**Full Changelog**: https://github.com/heroesofcode/html-snap/compare/v0.5.0...v0.6.0

## [0.5.0](https://github.com/heroesofcode/html-snap/compare/v0.4.0...v0.5.0) - 2026-12-18

### Features

- install with pip ([#40](https://github.com/heroesofcode/html-snap/pull/40))
- check a page after a click or a form ([#41](https://github.com/heroesofcode/html-snap/pull/41))
- install with npm ([#39](https://github.com/heroesofcode/html-snap/pull/39))
- add the html-snap command and executables in each release ([#38](https://github.com/heroesofcode/html-snap/pull/38))
- check a whole site by following its links ([#32](https://github.com/heroesofcode/html-snap/pull/32))
- check pages served at a URL, as rendered by the browser ([#30](https://github.com/heroesofcode/html-snap/pull/30))

## [0.4.0](https://github.com/heroesofcode/html-snap/compare/v0.3.0...v0.4.0) - 2026-12-18

### Features

- [**breaking**] check pages and take screenshots with a single command ([#29](https://github.com/heroesofcode/html-snap/pull/29))
- find the default or any Chromium-based browser for screenshots ([#27](https://github.com/heroesofcode/html-snap/pull/27))

## [0.3.0](https://github.com/heroesofcode/html-snap/compare/v0.2.0...v0.3.0) - 2026-12-18

### Features

- add assert_html_snapshot, the text snapshot test for Rust with screenshots of what changed ([#25](https://github.com/heroesofcode/html-snap/pull/25))
- take screenshots of new and changed pages in cargo html-snap test ([#24](https://github.com/heroesofcode/html-snap/pull/24))

## [0.2.0](https://github.com/heroesofcode/html-snap/compare/v0.1.0...v0.2.0) - 2026-12-18

### Documentation

- remove the development section from the README ([#19](https://github.com/heroesofcode/html-snap/pull/19))

### Features

- show reference, failure and difference side by side in the diff image ([#18](https://github.com/heroesofcode/html-snap/pull/18))

## [0.1.0](https://github.com/heroesofcode/html-snap/releases/tag/v0.1.0) - 2026-12-17

### Bug Fixes

- visual diff on size change, file_url on Windows, add license ([#2](https://github.com/heroesofcode/html-snap/pull/2))

### Dependency Updates

- *(deps)* update Rust crate base64 to 0.23 ([#8](https://github.com/heroesofcode/html-snap/pull/8))

### Documentation

- install from crates.io ([#17](https://github.com/heroesofcode/html-snap/pull/17))
- reorganize readme and space out code blocks ([#7](https://github.com/heroesofcode/html-snap/pull/7))
- add website example with desktop and mobile snapshots ([#5](https://github.com/heroesofcode/html-snap/pull/5))

### Features

- add cargo html-snap test with text snapshots and png export ([#6](https://github.com/heroesofcode/html-snap/pull/6))
- add assert_page_snapshot for desktop and mobile ([#3](https://github.com/heroesofcode/html-snap/pull/3))
- first commit

### Refactor

- [**breaking**] keep only assert_page_snapshot and compare screenshots only ([#4](https://github.com/heroesofcode/html-snap/pull/4))
# Changelog

