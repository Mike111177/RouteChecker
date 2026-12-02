# RouteChecker

A desktop app for comparing where to live by how much time you would spend
travelling. Add the places you go and how often, add a few possible homes,
and it shows the weekly travel from each one.

Built with Tauri 2, SvelteKit (Svelte 5) and Leaflet, using free OpenStreetMap
services, so it needs no API keys.

## Features

- **Travel times** by car, bike or on foot from a start to each of your places,
  with the routes drawn on the map.
- **Weekly travel score**: set how often you go to each place (per week, month or
  year) and get the total time a week, there and back.
- **Compare starts**: keep several possible starts, see each one's weekly travel
  on the map and in a colour-coded table.
- **Heatmap** of weekly travel across the area around your places, to find the
  spots with the least.
- **CSV export** of the comparison for spreadsheets.
- **Export and import** all your starts and places as a file, to back them up or
  move them to another computer. Importing replaces what you have, after a warning.
- Nicknames, saved places, and times cached on disk so the free servers are
  asked about each trip only once.

## Run

Needs Node, Rust and the [Tauri prerequisites](https://v2.tauri.app/start/prerequisites/).

```sh
npm install
npm run tauri dev      # development
npm run tauri build    # installers, in src-tauri/target/release/bundle
npm run check          # type check the frontend
cargo test --manifest-path src-tauri/Cargo.toml
```

## Layout

The project follows the [standard Tauri structure](https://v2.tauri.app/start/project-structure/).

```
src/                      SvelteKit frontend (static, ssr = false)
  routes/+page.svelte     the app's page
  lib/components/         map, place search, compare table, heatmap legend, splitter
  lib/api.ts              typed wrappers around the Rust commands
  lib/score.ts            weekly travel score
  lib/heatmap.ts          heatmap area, grid, colours and image
  lib/csv.ts              CSV export
  lib/storage.ts          saved places (tauri-plugin-store)
src-tauri/
  tauri.conf.json         Tauri configuration
  capabilities/           permissions granted to the window
  src/main.rs             desktop entry point
  src/lib.rs              app setup and mobile entry point
  src/commands.rs         commands exposed to the frontend
  src/geocoding.rs        place search (Nominatim)
  src/routing.rs          travel times and route lines (OSRM)
  src/commutes.rs         many-to-many times, cached on disk
  src/http.rs             shared HTTP client and rate limiting
```

## Services

Maps, search and routing use public OpenStreetMap services:
[OpenStreetMap tiles](https://operations.osmfoundation.org/policies/tiles/),
[Nominatim](https://operations.osmfoundation.org/policies/nominatim/),
the [OSRM demo server](https://project-osrm.org/) for driving and
[FOSSGIS routing](https://routing.openstreetmap.de/about.html) for cycling and walking.
The places you add are sent to them. Times are typical ones, without live traffic.

These services are free for light use. The app keeps to one request per second
per service, and one per 10 seconds for cycling and walking tables, and caches
every time it fetches for 90 days (`commutes.json` in the app's cache folder).
If you distribute a build, set your own `USER_AGENT` in `src-tauri/src/http.rs`,
and for heavy use run your own servers or use a paid provider.

### Traffic (optional)

Add a free [TomTom](https://developer.tomtom.com/) API key under **Traffic** in
the sidebar to include typical traffic in driving times, for a Tuesday at a
departure time you choose. It is used only for driving times from your starts to
your places and their route lines: the heatmap, cycling and walking stay without
traffic. The key is kept in the system credential store, and the app stops at
19,000 requests a month, under TomTom's free 20,000, then shows times without
traffic until the next month. Check TomTom's terms for how its results may be
used and stored.

## Testing without touching your saved places

Build with a separate identifier and output folder. The test build gets its
own data and cache folders, and does not overwrite the app you use:

```sh
CARGO_TARGET_DIR=target-test npm run tauri build -- --no-bundle --debug --config '{"identifier":"com.routechecker.test"}'
```

## Releasing

See [RELEASING.md](RELEASING.md). Notes for AI coding agents are in
[AGENTS.md](AGENTS.md).

## License

[MIT](LICENSE). Map data © OpenStreetMap contributors, available under the
[Open Database License](https://www.openstreetmap.org/copyright).
