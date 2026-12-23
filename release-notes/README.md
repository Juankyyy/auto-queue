# Release notes

Before a release, prepare `vX.Y.Z.md` in UTF-8 and obtain approval for its
version, title and complete English notes. The file must be present on `main`
before the release workflow runs. Use a theme by default, even for patches:

```markdown
<!-- title: vX.Y.Z - The Example Update -->

Brief introduction for users.

## ✨ A descriptive heading for the main change

Explain the main change.

## ✨ What's new

- Other user-facing improvements.
```

If the maintainer explicitly requests a release without a theme, use
`<!-- title: vX.Y.Z -->` instead and omit the main themed section. Adapt the
sections to the changes; for example, a short fix can use `## 🐛 Fixes`.

Run the **Release** workflow from `main` with the exact version **without**
the `v`. It checks the latest stable release, builds the Windows Rust app,
commits `version.txt`, pushes the `vX.Y.Z` tag and publishes the verified
executable and license archive with these notes. It does not publish on a
normal push. If publication fails after the tag is pushed, inspect the remote
tag and draft release before recovering manually; do not rerun the same version
without resolving the partial release.
