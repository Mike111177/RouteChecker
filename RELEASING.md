# Releasing RouteChecker

A release is a version tag on `main`. Pushing the tag makes GitHub Actions
build every platform into a draft release, which you check and publish.

## Versions

Versions follow [semantic versioning](https://semver.org): `MAJOR.MINOR.PATCH`.
While the app is at 0.x:

- **Minor** (0.2.0 → 0.3.0) for new features or visible changes.
- **Patch** (0.2.0 → 0.2.1) for fixes only.

The version lives in five files, which must always agree:

| File | Field |
|---|---|
| `package.json` | `version` |
| `package-lock.json` | the root package's `version` (twice) |
| `src-tauri/tauri.conf.json` | `version` (the one users see) |
| `src-tauri/Cargo.toml` | `version` under `[package]` |
| `src-tauri/Cargo.lock` | the `route-checker` entry |

## Steps

1. **Merge the changes going into the release** into `main`, each through a pull
   request with CI passing.

2. **Bump the version** on a new branch, for example for 0.3.0:

   ```sh
   git switch main && git pull
   git switch -c release-0.3.0
   npm version 0.3.0 --no-git-tag-version   # package.json and package-lock.json
   ```

   Then change `version` in `src-tauri/tauri.conf.json` and
   `src-tauri/Cargo.toml` by hand, and update the lock file:

   ```sh
   cd src-tauri && cargo update -p route-checker --offline && cd ..
   git diff --stat   # exactly the five files, one or two lines each
   ```

3. **Open a pull request** titled `Release 0.3.0` that says what's new, wait for
   CI to pass, and merge it.

4. **Tag the merged `main` and push the tag:**

   ```sh
   git switch main && git pull
   git tag -a v0.3.0 -m "RouteChecker 0.3.0"
   git push origin v0.3.0
   ```

   The tag must be `v` plus the version in `tauri.conf.json`. The release
   workflow checks this first and stops if they differ.

5. **Wait for the release workflow** (Actions → Release, about 10 minutes). It
   builds Windows, macOS (Apple Silicon and Intel) and Linux into a **draft**
   release named `RouteChecker 0.3.0`.

6. **Check the draft** has all ten files:

   - Windows: `_x64-setup.exe`, `_x64_en-US.msi`, `_x64_portable.exe`
   - macOS: `_aarch64.dmg`, `_x64.dmg`, and an `.app.tar.gz` for each
   - Linux: `_amd64.deb`, `-1.x86_64.rpm`, `_amd64.AppImage`

7. **Write the release notes and publish.** Start with what's new, then the
   downloads and how to get past the unsigned-app warnings (copy these sections
   from the previous release). Then publish, marking it as the latest:

   ```sh
   gh release edit v0.3.0 --notes-file notes.md --draft=false --latest
   ```

## If something goes wrong

- **A platform fails to build:** the other platforms still finish. Fix the
  problem in a pull request, delete the draft release and the tag
  (`git push origin :v0.3.0` and `git tag -d v0.3.0`), and tag again from the
  fixed `main`.
- **The tag doesn't match the version:** the workflow stops before building.
  Delete the tag, and fix the version or the tag.
- **To test the builds without releasing:** run the Release workflow by hand
  (Actions → Release → Run workflow). It builds every platform and keeps the
  files with the run, without making a release.

## Notes for Windows

- PowerShell 5's `Set-Content -Encoding utf8` and `Out-File -Encoding utf8` add a
  byte order mark, which breaks `tauri.conf.json`. Edit version files with an
  editor or Node, and check that `git diff` shows only the version lines.
- PowerShell 5 splits arguments with double quotes in them when passing them to
  programs like `git`. Put commit messages in a file and use `git commit -F`.

## The app icon

`app-icon.svg` is the source of every icon. After changing it, regenerate the
platform icons and delete the mobile ones, as the app is desktop only:

```sh
npm run tauri icon app-icon.svg
rm -r src-tauri/icons/android src-tauri/icons/ios
```
