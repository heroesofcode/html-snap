# Scenarios

Some screens only appear after someone does something: the error of a form, an open menu. A scenario does it in the browser and checks the page it ends at. Write them in `html-snap.toml`, with the address of [your site](/guide/urls#the-whole-site):

```toml
url = "http://localhost:8000"

[[scenario]]
name = "login-error"
page = "/login/"
steps = [
  { fill = "#id_username", with = "ana" },
  { fill = "#id_password", with = "wrong" },
  { click = "button[type=submit]" },
  { wait-for = ".errorlist" },
]
```

```sh
cargo html-snap test                          # the site and the scenarios
cargo html-snap test --scenario login-error   # only this one
```

Each scenario has its own snapshots, in `tests/snapshots/_scenario/<name>/`, with the [same screenshots and review](/guide/review) as a page.

## Steps

| | |
|---|---|
| `{ fill = "#email", with = "ana@example.com" }` | Write in a field, or choose the `value` of a `<select>`. For a checkbox or a radio button, use `click` |
| `{ click = "button" }` | Click an element |
| `{ wait-for = ".error" }` | Wait for an element to appear |

- Elements are found with CSS selectors. The first one that matches is used, once it is visible. If it is not after 10 seconds, the scenario fails and says which step it was.
- After each step, html-snap waits until the page has no request in progress and stops changing. `wait-for` is for what comes later than that, and to be sure that the right screen is checked.
- What was typed in a field is in the screenshots, but not in the text snapshot.
- A scenario starts with no cookies, and is done once for each device: if a step cannot be done on mobile, because the button is inside a closed menu for example, it fails. Use `-d desktop` to leave mobile out. The forms are really sent: use a test database.
