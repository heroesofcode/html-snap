# Django, React and other apps

When the page is not an `.html` file in your project, start your server and give html-snap the URL:

```sh
cargo html-snap test --url http://localhost:8000/login/
```

The page opens in the browser, its JavaScript runs, and the page **as rendered** is compared. It works with any framework, and you write no Rust. Repeat `--url` to check more pages, or check [the whole site](#the-whole-site).

Accepting and reviewing changes is [the same as with files](/guide/review). Snapshots are saved by path, so the port does not matter: `/login/` is `tests/snapshots/_url/login/`. Paths with a query, capitals or other characters get a short suffix, as in `_url/blog_page_2~<hash>/`.

This needs a [Chromium-based browser](/guide/screenshots#browsers) and the server running, also on CI.

## The whole site

With `--crawl`, the links of the page are followed, and those of the pages they lead to:

```sh
cargo html-snap test --url http://localhost:8000 --crawl
```

Or write it once in `html-snap.toml`, at the root of the project, and run just `cargo html-snap test`:

```toml
url = "http://localhost:8000"
pages = ["/no-such-page", "/payment/done"]
skip = ["/admin", "/product/*/delete"]
ignore = ["time"]
```

| | |
|---|---|
| `url` | Where the site is. With it, `cargo html-snap test` checks the site instead of `.html` files |
| `pages` | Pages to check that no link leads to: an error page, or one opened by a button |
| `skip` | Links not to follow, with everything under them. `*` is any one part of the path. Write routes with a hash in full: `/#/logout` |
| `ignore` | Elements to leave out of the snapshots, [as `--ignore`](#what-changes-every-time) |
| `date`, `offline` | Stop the clock and block other sites: [the same every day](/guide/scenarios#the-same-every-day) |
| `max-pages` | Most pages to check. Default: 100 |
| `crawl` | `false` to check only `url` and `pages` |

- Only links to the same site are followed. Nothing is clicked and no form is sent, but opening a link can have an effect on some sites: use a test database, and `skip`.
- Of pages that differ by a number, an id or a query, like `/product/1` and `/product/2`, 3 are checked. The ones with a snapshot always are, before any new page. What was left out is shown at the end.
- If the server is at another address, on CI for example, use `--crawl --url <address>`: the rest of the file still applies.

## Django

```sh
pip install html-snap
python manage.py runserver
html-snap test --url http://localhost:8000/login/
```

Use a database with fixed data, so that the pages are always the same.

## React

Check the built app, as your users get it. With Vite:

```sh
npm install -D html-snap
npm run build && npm run preview
npx html-snap test --url http://localhost:4173/
```

html-snap waits until the page has no request in progress and stops changing for half a second, so data loaded from an API is in the snapshot. Routes with a hash, like `/#/login`, are pages of their own.

## After a click or a form

To check the error of a form or an open menu, write a [scenario](/guide/scenarios).

## What changes every time

These are replaced by a placeholder, so they never fail the check:

- CSRF tokens and nonces;
- hashes in file names: `index-BsX3kLmP.js` is `index-[hash].js`;
- the address of the server.

For dates, [stop the clock](/guide/scenarios#the-same-every-day). For anything else, use `--ignore` with a CSS selector. The element stays in the snapshot without its content and attributes, and is hidden in the screenshots:

```sh
cargo html-snap test --url http://localhost:8000/ --ignore "#visits" --ignore ".random-banner"
```

## What is compared

- The HTML after JavaScript ran, on the desktop screen.
- The CSS from the same server, and the rules added by JavaScript.
- The HTTP status and redirects. An error page, like a 404, is checked like any other.

JavaScript files are not compared, only what they draw. Content inside a shadow DOM is only in the screenshots.

Each page opens with no cookies, so a page that needs a login shows what a visitor gets.
