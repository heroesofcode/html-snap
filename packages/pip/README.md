# Python wheels

`html-snap` on PyPI has no Python code: each wheel has the executable of one system, the same of the GitHub release. `build.py` makes them, in `dist/`.

The [Executables](../../.github/workflows/executables.yml) workflow makes and tries them, and the [Release](../../.github/workflows/release-plz.yml) one publishes them on each release, once it is set up.

## First time

1. On PyPI, add a [pending publisher](https://pypi.org/manage/account/publishing/): project `html-snap`, GitHub, owner `heroesofcode`, repository `html-snap`, workflow `release-plz.yml`, no environment. The first release creates the project.
2. Let the workflow publish: `gh variable set PUBLISH_PYPI --body true`
