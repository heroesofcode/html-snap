---
name: open-pr
description: Generates a PR summary from local git changes and opens the pull request on GitHub automatically. Use when the user asks to open, create, or submit a PR.
---

# Open Pull Request

Generates a PR description from local changes and creates the pull request on GitHub using `gh`.

## Workflow

1. **Gather change context**
   - Run `git status` to get the current branch name.
   - Run `git log origin/main..HEAD --oneline` to see commits on the branch.
   - Run `git diff origin/main..HEAD` to understand what changed.

2. **Ensure changes are on a feature branch**
   - If the current branch is `main` (or the default branch):
     - Inspect the unstaged/staged changes (via `git diff` and `git status`) to infer a branch name in kebab-case that matches the type of change (e.g. `docs/update-readme`, `feat/add-login`, `fix/crash-on-startup`).
     - Run `git checkout -b <inferred-branch-name>` to create and switch to the new branch.
     - Stage all changed files with `git add -A` and commit them with an appropriate conventional-commit message.
     - Continue with the rest of the workflow from the new branch.
   - If there are no commits ahead of `main` **and** no staged/unstaged changes, inform the user and stop.

3. **Infer the PR title**
   - Use the most recent commit message as the PR title (it is already in conventional commit format).

4. **Infer type of change**
   From the diff and file list, choose one or more types that fit:
   - **Enhancement** – improvements to existing behavior
   - **Bug fix** – fixes to incorrect behavior
   - **Security fix** – security-related changes
   - **Breaking change** – API or behavior changes that break compatibility
   - **New feature** – new functionality
   - **New release** – version/release bumps or release notes
   - **Documentation** – docs, comments, README only
   - **Refactor** – restructuring without changing behavior

5. **Write the summary as topic bullets**
   - Use only bullet points, one short line per change.
   - e.g. "add ...", "fix ...", "update ...", "remove ...".

6. **Write the changelog**
   The release notes are made from this section of each merged PR (`.github/changelog.mjs`), so write it for those who use html-snap, in the style of https://github.com/heroesofcode/html-snap/releases/tag/v0.6.0.
   - Only these headings, each only if it has items: `### Added`, `### Changed`, `### Deprecated`, `### Removed`, `### Fixed`, `### Security`.
   - Each item is a `- ` bullet that starts with a bold name, then what it does, why, how it was before, an example when it helps and its limits. Indent code blocks and other lines of the item by 2 spaces.
   - Start the name of a breaking change with "Breaking," and say what to do about it.
   - Do not add the link to the PR: it is added by itself.
   - Leave out what users do not notice (CI, tests, refactors). If nothing is left, omit the whole section.
   - If a later commit on the PR changes what users see, update the section with `gh pr edit` before merging.

7. **Push and create the PR**
   - Push the branch to the remote: `git push -u origin <branch>`.
   - Create the PR with `gh pr create` using `--title`, `--head`, `--base main` and `--body` with the generated description.
   - Return the PR URL to the user and say you are watching it.

8. **Watch the pipeline and Cursor Bugbot, then merge**
   Keep watching until the PR is merged or you need the user; do not stop after opening it.
   - Wait for every check: `gh pr checks <n> --watch --interval 30`, run in the background (`run_in_background`), so you are called back when it ends.
   - Cursor Bugbot is installed on the repository when the PR gets a check whose name contains "Bugbot" (`gh pr checks <n>`) or a review or comment by `cursor[bot]`. It can start a few minutes after the other checks, so when it has not shown up yet, check again for up to about 10 minutes before taking it as not installed. When it is there, wait for its check to finish too.
   - Read what Bugbot reported: the PR's reviews and inline comments (`gh api repos/{owner}/{repo}/pulls/<n>/reviews`, `gh api repos/{owner}/{repo}/pulls/<n>/comments`) and the issue comments (`gh pr view <n> --comments`) by `cursor[bot]`, from the latest commit.
   - If a check fails, read its log (`gh run view <run-id> --log-failed`) and fix it. If Bugbot reports a bug, check it against the code: fix the real ones, and for a false positive reply on its comment with why it is not a bug. Run the project's checks locally (`mise run fmt && mise run lint && mise run test`; also `mise run test-browser` when the change touches `src/browser.rs` or visual snapshots and Chrome is available), commit with a conventional-commit message, push, and go back to the start of this step (Bugbot reviews the new commit).
   - When every check passed and Bugbot has nothing open on the latest commit: `gh pr merge <n> --squash --delete-branch --match-head-commit <head sha>`. Then `git checkout main && git pull` and delete the local branch if it is still there.
   - Stop and ask the user when the same failure comes back after two fixes, when a fix would change behavior the user did not ask for, or when Bugbot points at something that needs the user's decision.
   - Tell the user the outcome: merged (with what was fixed along the way), or why it is still open.

## Output Template (PR body)

Use this exact structure. Do NOT include a "Suggested Commit" section.

```markdown
## ✨ Summary

- <topic 1>
- <topic 2>
- ...

## 📝 Changelog

### Added

- **<name>:** <what it does, why, an example and its limits>

## 🔧 Type of Change

- [ ] ✨ Enhancement
- [ ] 🐞 Bug fix
- [ ] 🔐 Security fix
- [ ] 💥 Breaking change
- [ ] 🚀 New feature
- [ ] 📦 New release
- [ ] 📚 Documentation
- [ ] ♻️ Refactor
```

## Notes

- Do NOT include a "Suggested Commit" section in the PR body.
- Never push directly to `main`. If the current branch is `main`, automatically create a feature branch, commit the changes, and continue.
- If there are no commits ahead of `main` and no local changes exist, inform the user and stop.
- If the branch is already up-to-date on the remote, skip the push step.
- If a PR already exists for the branch, inform the user of the existing PR URL instead of creating a new one.
- If the user asks for a PR that should NOT be merged (e.g. to review it first), open it, report what the checks and Bugbot say, and do not merge.
