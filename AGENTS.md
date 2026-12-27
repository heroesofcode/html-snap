# Repository Guidelines

## Project Structure

Start with `src/lib.rs` for the public Rust API. The binaries in `src/bin/` share command handling in `src/cli/`. Project configuration and local server code live in `src/project/`. For browser behavior, see `src/browser.rs` and the JavaScript helpers in `src/`.

Integration tests live in `tests/`, with HTML inputs in `tests/fixtures/` and expected output in `tests/snapshots/`. The standalone project in `examples/website/` has its own tests and snapshots. VitePress documentation lives in `docs/`, with images in `docs/public/`. Distribution scripts live in `packages/npm/` and `packages/pip/`.

## Build and Development

Run `mise install` from the repository root to install the tools configured in `mise.toml`.

- `mise run build` builds with all Cargo features enabled.
- `mise run cli test tests/fixtures` runs the local CLI against the text snapshot fixtures.
- `mise run fmt` checks formatting. Apply fixes with `cargo fmt --all`.
- `mise run lint` runs Clippy across all targets and features.
- `mise run docs` starts the documentation server. Use `mise run docs-build` to verify the production build.

## Coding Style

Follow Rust 2024 conventions and `.rustfmt.toml`. Indent with hard tabs displayed at two spaces. Use one import per item and group standard library, external crate, and local imports separately. Use `snake_case` for modules and functions and `UpperCamelCase` for types.

## Testing

Run `mise run test` for the default Rust test suite with all features enabled. Add focused `#[test]` cases named for observable behavior, such as `checks_the_scenarios_of_the_project`. Mark tests requiring Chromium with `#[ignore = "needs a browser"]`.

With a Chromium-based browser installed, run `mise run test-screenshot` for cross-platform browser checks without pixel comparisons. Use `mise run test-browser` for all ignored tests, including pixel comparisons against macOS baselines. Review snapshot changes with `mise run review` before committing. Check for platform differences before replacing expected images.

## Commits and Pull Requests

Follow the short, imperative commit subjects in Git history, such as `feat: add keyboard navigation` or `ci: update browser checks`. Use `chore(deps):` for dependency updates.

Complete the pull request template’s summary and check the applicable change types. List the checks you ran and explain any intentional snapshot changes. Include before-and-after images when they help reviewers assess visual changes.
