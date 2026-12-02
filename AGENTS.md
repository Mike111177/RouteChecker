# Notes for AI coding agents

RouteChecker is a Tauri 2 desktop app: a SvelteKit (Svelte 5) frontend in
`src/` and a Rust backend in `src-tauri/`. See the [README](README.md) for what
it does and how the code is laid out.

## Releasing

Follow [RELEASING.md](RELEASING.md) to cut a release: bump the version in a pull
request, merge it, push a `vX.Y.Z` tag, then check and publish the draft release
the workflow builds.

## Working on changes

- **Branches and pull requests:** don't commit to `main` directly. Each change
  goes on a branch, through a pull request, and is merged once CI passes.
- **Checks before pushing** (the same ones CI runs):

  ```sh
  npm run check
  npm run build
  cargo fmt --manifest-path src-tauri/Cargo.toml --check
  cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
  cargo test --manifest-path src-tauri/Cargo.toml
  ```

- **Never touch the user's own data.** The installed app keeps saved places,
  the times cache and the TomTom key under the identifier
  `com.routechecker.desktop`. To run the app in tests, build a separate copy
  with its own data folders, output folder and credential:

  ```sh
  CARGO_TARGET_DIR=target-test npm run tauri build -- --no-bundle --debug --config '{"identifier":"com.routechecker.test"}'
  ```

  Delete the test copy's data folders (`com.routechecker.test` in the app
  data and local app data folders) afterwards.
- **Don't send keystrokes to the desktop** to drive native dialogs: they can
  land in whatever window has focus. Test through the webview instead, for
  example with the WebView2 debugging port
  (`WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS=--remote-debugging-port=9333`).
- **External services:** the app uses free OpenStreetMap services (Nominatim,
  the OSRM demo server, FOSSGIS routing) with rate limits in
  `src-tauri/src/http.rs`, and optionally TomTom with the user's own key.
  Keep within their usage policies; don't remove the rate limits or the cache.
