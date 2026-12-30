# Scenarios

Some screens only appear after someone does something: the error of a form, an open menu. A scenario does it in the browser and checks the page it ends at. Write them in `html-snap.toml`, at the root of the project:

```toml
[[scenario]]
name = "login-error"
page = "/site/login.html"
steps = [
  { fill = "#username", with = "ana" },
  { fill = "#password", with = "wrong" },
  { click = "button[type=submit]" },
  { wait-for = ".error" },
]
```

```sh
cargo html-snap test                          # the pages and the scenarios
cargo html-snap test --scenario login-error   # only this one
```

Each scenario has its own snapshots, in `tests/snapshots/_scenario/<name>/`, with the [same screenshots and review](/guide/review) as a page.

`page` is a file, from the root of the project. html-snap serves the project to the browser while it runs, so there is no server to start. Hidden files, such as `.env`, are not served.

A scenario needs a [Chromium-based browser](/guide/screenshots#browsers), also on CI.

## Django, React and other apps

Set `url` to the address of [your site](/guide/urls#the-whole-site), and `page` is a path of it:

```toml
url = "http://localhost:8000"

[[scenario]]
name = "login-error"
page = "/login/"
steps = [{ click = "button[type=submit]" }]
```

## In Rust tests

```rust
use html_snap::assert_scenarios;

#[test]
fn scenarios() {
    assert_scenarios();
}
```

`cargo test` then checks every scenario of `html-snap.toml`, as `cargo html-snap test` does, on desktop and mobile. The snapshots are in `snapshots/` next to the test file: for `tests/scenarios.rs`, the same `tests/snapshots` as the command. With `url`, start the site before the tests.

## Steps

| | |
|---|---|
| `{ fill = "#email", with = "ana@example.com" }` | Write in a field, or choose the `value` of a `<select>`. For a checkbox or a radio button, use `click` |
| `{ click = "button" }` | Click an element |
| `{ hover = "#menu" }` | Move the mouse over an element, for a menu that opens with `:hover` or `mouseenter`. Its `:hover` stays, also in the screenshots, until a `click` elsewhere or another `hover`: clicking an item of its menu keeps the menu open. A menu closed by `mouseleave` closes as in the browser, if the page moves under the mouse |
| `{ press = "Enter" }` | Press a key in the element that has the focus: the field of the last `fill`, or the page. `Enter` sends a form, `Escape` closes a dialog. Other keys: `Tab`, `ArrowDown`, `Backspace` and the names of [`KeyboardEvent.key`](https://developer.mozilla.org/en-US/docs/Web/API/UI_Events/Keyboard_event_key_values) |
| `{ wait-for = ".error" }` | Wait for an element to appear |
| `{ checkpoint = "error", selector = ".error" }` | Check the page at this step, with an optional screenshot target |

- Elements are found with CSS selectors, or [by their `data-testid`, text or label](#names-for-the-elements). The first one that matches is used, once it is visible. If it is not after 10 seconds, the scenario fails and says which step it was.
- After each step, html-snap waits until the page has no request in progress and stops changing. `wait-for` is for what comes later than that, and to be sure that the right screen is checked.
- What was typed in a field is in the screenshots, but not in the text snapshot.
- A scenario starts with no cookies by default and runs once per device. If a step cannot be done on mobile, the scenario fails. Use `-d desktop` to leave mobile out. Forms are sent to the running app, so use a test database.

## Reuse a login session

Define login steps once in a named `[session.<name>]` table. Scenarios that set `session` start with the resulting browser state.

```toml
url = "http://localhost:8000"

[session.member]
page = "/login/"
steps = [
  { fill = "label=Email", with = "member@example.test" },
  { fill = "label=Password", with = "test-password" },
  { click = "text=Sign in" },
  { wait-for = "@account-menu" },
]

[[scenario]]
name = "account"
page = "/account/"
session = "member"
steps = []

[[scenario]]
name = "orders"
page = "/orders/"
session = "member"
steps = []
```

The setup runs on first use for each device. Each scenario gets its own copy of the site's cookies, including HttpOnly cookies, and its `localStorage` and `sessionStorage`. The state stays in memory for the current invocation. Running one scenario by name also runs its setup when needed.

Setups use the same steps as scenarios, except checkpoints, and must end on the scenario's origin. Browser state is isolated per scenario. Changes to the app's database or a logout that revokes server-side credentials can still affect other scenarios. Use test accounts for setup.

## Serve API fixtures

Use `fixtures` to answer browser requests from files in the project. A top-level list applies to rendered URLs, session setups and scenarios. A scenario can override a response for its own run.

```toml
url = "http://localhost:8000"
fixtures = [{ path = "/api/orders?view=recent", file = "tests/fixtures/orders.json" }]

[[scenario]]
name = "orders-unavailable"
page = "/orders/"
fixtures = [
  { path = "/api/orders?view=recent", file = "tests/fixtures/orders-error.json", status = 503 },
]
steps = [{ wait-for = "text=Orders unavailable" }]
```

| Field | Behavior |
|---|---|
| `path` | A path on the tested site or an absolute HTTP(S) URL. The path and query string must match exactly |
| `method` | The HTTP method. Defaults to `GET` |
| `file` | The response body, relative to the project root. Omit it for an empty response |
| `status` | The HTTP status. Defaults to `200` |
| `content-type` | The response media type. Defaults to the type inferred from the filename |
| `headers` | Additional response headers, such as `{ "Access-Control-Allow-Origin" = "*" }` |

For a cross-origin request that requires a CORS preflight, html-snap matches the fixture using the method named in `Access-Control-Request-Method`. It responds with the fixture's CORS headers and allows that method by default. Set `Access-Control-Allow-Origin` and, when needed, `Access-Control-Allow-Headers` on the fixture. An `OPTIONS` fixture can serve an application's own `OPTIONS` request with its configured status and body.

The browser sends unmatched requests as usual. [`Offline mode`](#the-same-every-day) still blocks requests to other origins, including requests from workers loaded from fixtures. Fixtures intercept requests made by the browser. Requests made by the app's server use its own API configuration.

## Checkpoints

Add checkpoints to compare intermediate states in a single run. The scenario continues from each checkpoint and still compares its final state.

```toml
[[scenario]]
name = "checkout"
page = "/checkout/"
steps = [
  { click = "@open-menu" },
  { checkpoint = "menu-open" },
  { click = "@checkout" },
  { click = "@submit" },
  { checkpoint = "validation", selector = "@form-error" },
  { fill = "label=Email", with = "ana@example.com" },
  { click = "@submit" },
  { checkpoint = "confirmation", selector = ".confirmation" },
]
```

Each checkpoint name must be unique within its scenario. For example, `validation` stores its own `page.snap` and screenshots in `tests/snapshots/_scenario/checkout/checkpoints/validation/`.

- The text snapshot records the whole rendered page on desktop. With `selector`, each screenshot is cropped to the visible element's bounding box. The selector accepts CSS, `@testid`, `text=` and `label=`, just like other steps. The scenario fails at the checkpoint if the target cannot be found.
- Without a selector, a checkpoint captures the whole page or the current viewport when `full-page = false`. A selector takes precedence over `full-page`. Checkpoint images capture the page as drawn, including active animations and the visible portion of nested scroll areas. Elements in `ignore` are masked in the resulting image.
- Use [`--visual`](/guide/screenshots#flag-visual-changes) to compare pixels at every checkpoint even when its text matches. Use `--accept` to save baselines, or `review` to accept pending snapshots individually.

## Names for the elements

A selector such as `[onclick='addSection()']` breaks when the code changes, even if the page looks the same. Give the element a `data-testid` and write it after `@`:

```html
<button onclick="addSection()" data-testid="add-section">Add</button>
```

```toml
steps = [{ click = "@add-section" }]
```

`@add-section` is `[data-testid="add-section"]`. The attribute is only there for the tests, as in Testing Library, Playwright and Cypress, so a change of class or `id` for the CSS does not break the scenario.

Or find the element by what the person sees, with no attribute to add:

```toml
steps = [
  { fill = "label=Email", with = "ana@example.com" },
  { click = "text=Sign in" },
  { wait-for = "text=Wrong password" },
]
```

| | |
|---|---|
| `text=Sign in` | The innermost element whose text is exactly "Sign in", spaces at the ends and repeated ones aside |
| `label=Email` | The field of the `<label>` whose text is "Email", by `for` or around it, or the element with `aria-label="Email"` |

Of several elements, the first visible one is used: a copy of a button hidden with `display: none` or `visibility: hidden`, such as the one of a closed mobile menu, is left aside. A copy hidden in another way, such as cut off by `overflow: hidden` or moved off the screen, still counts: then use `@` or a CSS selector. The text changes with the language of the site, and `@` does not.

## Only the screen

The screenshots are of the whole page. A dialog or anything else with `position: fixed` then shows up in the middle of it. With `full-page = false`, they are only of what is on the screen when the steps end, as the person sees it. If a dialog covers the screen and scrolls, it is captured whole, down to its end:

```toml
[[scenario]]
name = "help"
page = "/site/index.html"
full-page = false
steps = [{ click = "#open-help" }]
```

The text snapshot is the same either way. To take the screenshots of a scenario you already have again, use `--accept`.

## The same every day

A page that shows today's date or loads data from an API changes without you changing it. At the top of `html-snap.toml`, before the first `[[scenario]]`:

```toml
date = "2026-06-10T12:00:00Z"
offline = true
ignore = ["#version"]
```

| | |
|---|---|
| `date` | The time it always is in the pages, which are put in UTC |
| `offline` | `true` to block the requests to any other site: APIs, fonts, scripts. An API at another port is another site |
| `ignore` | Elements to leave out of the snapshots, [as `--ignore`](/guide/urls#what-changes-every-time) |

- They apply to scenarios and to pages [served at a URL](/guide/urls). For the `.html` files checked without a scenario, only `date` applies, in their screenshots: their text snapshot is of the file, before any JavaScript.
- A scenario can have its own `date`, for a screen that only shows on some days:

  ```toml
  [[scenario]]
  name = "home-christmas"
  page = "/index.html"
  date = "2026-12-25T12:00:00Z"
  steps = [{ wait-for = ".christmas" }]
  ```

  The steps of its [session](#reuse-a-login-session) keep the `date` at the top.
- With `date` the clock is stopped, but timers still run. Code that waits for the clock to move, such as `debounce` of lodash, never finishes waiting. Web workers see the real time.
