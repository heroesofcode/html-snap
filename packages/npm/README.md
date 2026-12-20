# npm packages

`html-snap` on npm has no code of its own: it runs the executable of the system, which comes in a package such as `html-snap-linux-x64`. The executables are the ones of the GitHub release.

- `html-snap/`: the main package
- `build.mjs`: makes all the packages, in `dist/`
- `publish.mjs`: publishes them

The [Executables](../../.github/workflows/executables.yml) workflow makes and tries them, and the [Release](../../.github/workflows/release-plz.yml) one publishes them on each release, once it is set up.

## First time

npm only lets GitHub Actions publish a package that exists, so the first version is published by hand, after its GitHub release has the executables:

```sh
gh release download v<version> --dir files
node packages/npm/build.mjs files
npm login
node packages/npm/publish.mjs
```

Then, on npmjs.com, in the settings of each of the 6 packages, add a trusted publisher: GitHub Actions, repository `heroesofcode/html-snap`, workflow `release-plz.yml`. In "Allowed actions", also allow `npm publish`: by default only `npm stage publish` is, which waits for someone to approve each version.

Last, let the workflow publish the next versions:

```sh
gh variable set PUBLISH_NPM --body true
```
