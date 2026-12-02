<script lang="ts">
  import { onMount, tick } from "svelte";
  import {
    cacheSize,
    clearCache,
    commuteMatrix,
    reverseGeocode,
    routeGeometry,
  } from "$lib/api";
  import CompareTable from "$lib/components/CompareTable.svelte";
  import HeatLegend from "$lib/components/HeatLegend.svelte";
  import Map from "$lib/components/Map.svelte";
  import SearchBox from "$lib/components/SearchBox.svelte";
  import Splitter from "$lib/components/Splitter.svelte";
  import { nextColor, routeColor } from "$lib/colors";
  import {
    formatDistance,
    formatDelta,
    formatDuration,
    formatShort,
    labelOf,
    letterOf,
    localUnits,
    WEEKS_PER,
    weeklySeconds,
  } from "$lib/format";
  import {
    cellAt,
    cellScores,
    gridFor,
    heatArea,
    heatImage,
    visitsPerWeek,
    type Grid,
  } from "$lib/heatmap";
  import { isReady, weeklyScore, type Score } from "$lib/score";
  import { compareRows, saveCsv } from "$lib/csv";
  import { loadSaved, save } from "$lib/storage";
  import TrafficSettings from "$lib/components/TrafficSettings.svelte";
  import LocationsTransfer from "$lib/components/LocationsTransfer.svelte";
  import type { Locations } from "$lib/locations-file";
  import {
    DAYS,
    DEFAULT_DAY,
    departureLabel,
    formatDeparture,
    trafficFor,
    type Departure,
    type TomTomStatus,
  } from "$lib/traffic";
  import { tomtomStatus } from "$lib/api";
  import type {
    Commute,
    Destination,
    Line,
    Mode,
    Period,
    Place,
    Start,
    Times,
  } from "$lib/types";

  const modeNames: Record<Mode, string> = { car: "Driving", bike: "Cycling", foot: "Walking" };
  const units = localUnits();
  // Beyond this, the router used a road well away from the chosen point.
  const SNAP_WARNING_M = 500;

  // Saved
  let starts = $state<Start[]>([]);
  let activeStartId = $state<string | null>(null);
  let destinations = $state<Destination[]>([]);
  // Driving only. The backend still supports cycling and walking.
  const mode: Mode = "car";

  // What the map shows, remembered between sessions.
  let showRoutes = $state(localStorage.getItem("showRoutes") !== "false");
  let showTable = $state(localStorage.getItem("showTable") === "true");
  $effect(() => localStorage.setItem("showRoutes", String(showRoutes)));
  $effect(() => localStorage.setItem("showTable", String(showTable)));
  /** The comparison table needs at least two starts to compare. */
  const tableShown = $derived(showTable && starts.length > 1);

  let loaded = $state(false);
  // "view" only pans and zooms, so nothing is added or moved by accident.
  type ClickAction = "view" | "start" | "destination";
  const savedAction = localStorage.getItem("clickAction");
  let clickAction = $state<ClickAction>(
    savedAction === "start" || savedAction === "destination" ? savedAction : "view",
  );
  $effect(() => localStorage.setItem("clickAction", clickAction));
  let selectedId = $state<string | null>(null);
  let renamingId = $state<string | null>(null);
  let nicknameDraft = $state("");
  let notice = $state("");
  let map: Map;

  // ---- Pane sizes, remembered in the webview's storage ----------------------

  const SIDEBAR = { min: 280, max: 720, initial: 360 };
  const TABLE = { min: 90, initial: 260 };
  let windowHeight = $state(800);
  const tableMax = $derived(Math.max(TABLE.min, windowHeight - 160));
  const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
  const storedSize = (key: string, fallback: number) => {
    const value = Number(localStorage.getItem(key));
    return Number.isFinite(value) && value > 0 ? value : fallback;
  };
  // The starts panel: no taller than its list needs, and always leaving the
  // places list at least PLACES_MIN of room. Heights are measured from the page.
  const STARTS = { min: 110, initial: 260 };
  // About 120 px of visible list once its margins and border are taken off.
  const PLACES_MIN = 140;
  let asideH = $state(0);
  let topH = $state(0);
  let footerH = $state(0);
  let startsHeaderH = $state(0);
  let startsListH = $state(0);
  let placesHeaderH = $state(0);
  // Panel padding, the list's top margin and border.
  const PANEL_EXTRA = 16 + 12 + 1;
  const startsMax = $derived(
    Math.max(STARTS.min, asideH - topH - footerH - 1 - (placesHeaderH + PANEL_EXTRA) - PLACES_MIN),
  );
  const startsNatural = $derived(startsHeaderH + startsListH + PANEL_EXTRA);
  let startsHeight = $state(storedSize("startsHeight", STARTS.initial));
  const startsShown = $derived(
    Math.min(startsNatural, clamp(startsHeight, STARTS.min, startsMax)),
  );
  $effect(() => localStorage.setItem("startsHeight", String(Math.round(startsHeight))));
  let sidebarWidth = $state(storedSize("sidebarWidth", SIDEBAR.initial));
  let tableHeight = $state(storedSize("tableHeight", TABLE.initial));
  $effect(() => localStorage.setItem("sidebarWidth", String(Math.round(sidebarWidth))));
  $effect(() => localStorage.setItem("tableHeight", String(Math.round(tableHeight))));

  const active = $derived(starts.find((s) => s.id === activeStartId) ?? starts[0] ?? null);

  // ---- Traffic from TomTom: driving from starts only, never the heatmap -----

  let tomtom = $state<TomTomStatus | null>(null);
  /** The default departure time, for places without their own. */
  let trafficTime = $state(localStorage.getItem("trafficTime") || "08:00");
  $effect(() => localStorage.setItem("trafficTime", trafficTime));
  const defaultDeparture = $derived<Departure>({ day: DEFAULT_DAY, time: trafficTime });
  /** When the user usually leaves for a place: its own setting, or the default. */
  const departureOf = (d: Destination): Departure => d.departure ?? defaultDeparture;
  /** The user's switch, so traffic can be turned off without removing the key. */
  let trafficEnabled = $state(localStorage.getItem("trafficEnabled") !== "false");
  $effect(() => localStorage.setItem("trafficEnabled", String(trafficEnabled)));
  /** Traffic is in effect: driving, with a saved key, and switched on. */
  const trafficOn = (m: Mode) => m === "car" && !!tomtom?.hasKey && trafficEnabled;
  /** One departure per place when traffic applies to this mode, else nulls. */
  const departuresFor = (m: Mode) =>
    destinations.map((d) => (trafficOn(m) ? departureOf(d) : null));
  /** Identifies a set of departures, so times fetched for others are not shown. */
  const departureKey = (list: (Departure | null)[]) =>
    list.map((d) => (d ? departureLabel(d) : "")).join(",");
  /** Whether the times shown include traffic, and why not when they should. */
  let matrixTraffic = $state(false);
  let trafficNote = $state("");

  function refreshTomTom() {
    tomtomStatus()
      .then((s) => (tomtom = s))
      .catch(() => (tomtom = null));
  }
  refreshTomTom();

  const modeLabel = $derived.by(() => {
    const name = modeNames[mode].toLowerCase();
    if (!trafficOn(mode) || !matrixTraffic) return name;
    const labels = new Set(destinations.map((d) => departureLabel(departureOf(d))));
    return labels.size > 1
      ? `${name} with typical traffic at your usual times`
      : `${name} with typical traffic, ${formatDeparture(departureOf(destinations[0]) ?? defaultDeparture, true)}`;
  });

  // ---- Times from every start to every destination -------------------------

  /** Each row remembers the mode, traffic setting and position it was fetched for. */
  let matrix = $state.raw<Record<string, { key: string; times: Times }>>({});
  let calculating = $state(false);
  let commuteError = $state("");
  let retries = $state(0);

  const rowKey = (s: Start, m: Mode) =>
    `${m}|${departureKey(departuresFor(m))}|${s.lat}|${s.lon}`;
  const timesFor = (s: Start | null): Times =>
    s && matrix[s.id]?.key === rowKey(s, mode) ? matrix[s.id].times : {};

  const commutes = $derived(timesFor(active));
  const scores = $derived(
    Object.fromEntries(starts.map((s) => [s.id, weeklyScore(destinations, timesFor(s))])),
  ) as Record<string, Score>;
  const score = $derived(active ? scores[active.id] : null);
  const bestStartId = $derived.by(() => {
    if (starts.length < 2) return null;
    const ready = starts.filter((s) => isReady(scores[s.id]));
    if (ready.length < starts.length) return null;
    return ready.reduce((a, b) => (scores[b.id].seconds < scores[a.id].seconds ? b : a)).id;
  });
  const startLabels = $derived(
    starts.length > 1
      ? Object.fromEntries(
          starts.map((s) => {
            const sc = scores[s.id];
            const value = sc.waiting ? "…" : sc.counted ? formatDuration(sc.seconds) : "–";
            return [s.id, value];
          }),
        )
      : null,
  );

  // Only coordinates matter here, so a late address lookup triggers no new request.
  const commuteKey = $derived(
    JSON.stringify([
      mode,
      starts.map((s) => [s.id, s.lat, s.lon]),
      destinations.map((d, i) => [d.id, d.lat, d.lon, departuresFor(mode)[i]]),
    ]),
  );

  $effect(() => {
    const [m, from, to] = JSON.parse(commuteKey) as [
      Mode,
      [string, number, number][],
      [string, number, number, Departure | null][],
    ];
    const departures = to.map(([, , , departure]) => departure);
    const traffic = departures.every((d) => d)
      ? departures.map((d) => trafficFor(d)!)
      : null;
    void retries;
    commuteError = "";
    calculating = false;
    if (!from.length || !to.length) return;

    let current = true;
    calculating = true;
    const timer = setTimeout(async () => {
      try {
        const result = await commuteMatrix(
          from.map(([, lat, lon]) => ({ lat, lon })),
          to.map(([, lat, lon]) => ({ lat, lon })),
          m,
          "list",
          traffic,
        );
        if (traffic) refreshTomTom();
        if (!current) return;
        matrixTraffic = result.traffic;
        trafficNote = result.note ?? "";
        matrix = Object.fromEntries(
          from.map(([id, lat, lon], i) => [
            id,
            {
              key: `${m}|${departureKey(departures)}|${lat}|${lon}`,
              times: Object.fromEntries(to.map(([destId], j) => [destId, result.rows[i][j]])),
            },
          ]),
        );
      } catch (e) {
        if (current) commuteError = String(e);
      } finally {
        if (current) calculating = false;
      }
    }, 300);
    return () => {
      current = false;
      clearTimeout(timer);
    };
  });

  const sorted = $derived(
    destinations
      .map((destination, i) => ({
        destination,
        number: i + 1,
        commute: commutes[destination.id],
      }))
      .sort((a, b) => {
        const x = a.commute?.durationS ?? Infinity;
        const y = b.commute?.durationS ?? Infinity;
        return x === y ? a.number - b.number : x - y;
      }),
  );

  // ---- Route lines from the active start -----------------------------------

  let lines = $state.raw<Record<string, Line>>({});
  let routeError = $state("");
  const lineCache: Record<string, Line> = {};

  const routeKey = $derived(
    JSON.stringify([
      mode,
      showRoutes && active ? [active.lat, active.lon] : null,
      // Nothing to draw until a time is known, or if there is no route.
      sorted
        .filter((s) => s.commute)
        .map(({ destination: d }) => [
          d.id,
          d.lat,
          d.lon,
          trafficOn(mode) ? departureOf(d) : null,
        ]),
    ]),
  );
  const routes = $derived(
    sorted
      .filter((s) => lines[s.destination.id])
      .map((s) => ({ id: s.destination.id, line: lines[s.destination.id] })),
  );

  $effect(() => {
    const [m, from, to] = JSON.parse(routeKey) as [
      Mode,
      [number, number] | null,
      [string, number, number, Departure | null][],
    ];
    void retries;
    routeError = "";
    lines = {};
    if (!from) return;

    let current = true;
    const cacheKey = (lat: number, lon: number, departure: Departure | null) =>
      JSON.stringify([m, departure && departureLabel(departure), from, lat, lon]);
    const cached: Record<string, Line> = {};
    const missing: typeof to = [];
    for (const target of to) {
      const line = lineCache[cacheKey(target[1], target[2], target[3])];
      if (line) cached[target[0]] = line;
      else missing.push(target);
    }
    lines = cached;

    // One at a time, so an outdated list leaves at most one request in the queue.
    (async () => {
      let drawn = cached;
      for (const [id, lat, lon, departure] of missing) {
        const line = await routeGeometry(
          { lat: from[0], lon: from[1] },
          { lat, lon },
          m,
          trafficFor(departure),
        );
        if (Object.keys(lineCache).length >= 500) {
          for (const key in lineCache) delete lineCache[key];
        }
        lineCache[cacheKey(lat, lon, departure)] = line;
        if (!current) return;
        drawn = { ...drawn, [id]: line };
        lines = drawn;
      }
    })().catch((e) => {
      if (current) routeError = `Not all routes could be drawn: ${e}`;
    });
    return () => {
      current = false;
    };
  });

  // ---- Heatmap --------------------------------------------------------------

  let heatShown = $state(false);
  let heatGrid = $state.raw<Grid | null>(null);
  let heatData = $state.raw<{
    mode: Mode;
    destinationIds: string[];
    rows: ((Commute | null)[] | undefined)[];
  } | null>(null);
  let heatProgress = $state<{ done: number; total: number } | null>(null);
  let heatError = $state("");
  let hoverPoint = $state<{ lat: number; lon: number } | null>(null);
  let heatRun = 0;
  // Cells per request. The backend batches its own lookups, so this mostly sets
  // how often the preview updates while a heatmap loads.
  const HEAT_CHUNK = 300;

  const visited = $derived(destinations.filter((d) => d.visits?.count));

  async function computeHeat() {
    heatShown = true;
    heatError = "";
    const m = mode;
    // Places with no route from the current start (another continent) would
    // stretch the area to nonsense, so they are left out.
    const targets = $state.snapshot(visited).filter((d) => commutes[d.id] !== null);
    if (!targets.length) {
      heatError = "Set how often you visit at least one place first.";
      return;
    }
    const area = heatArea(
      $state.snapshot(starts),
      targets.map((d) => ({ lat: d.lat, lon: d.lon, weight: visitsPerWeek(d) })),
      m,
    );
    if (!area) return;
    map.show(area);
    const run = ++heatRun;
    const grid = gridFor(area);
    const rows: ((Commute | null)[] | undefined)[] = new Array(grid.points.length);
    heatGrid = grid;
    heatData = { mode: m, destinationIds: targets.map((d) => d.id), rows: [...rows] };
    try {
      for (let k = 0; k < grid.points.length; k += HEAT_CHUNK) {
        heatProgress = { done: k, total: grid.points.length };
        // Never with traffic: the heatmap would use up TomTom's free allowance.
        const { rows: part } = await commuteMatrix(
          grid.points.slice(k, k + HEAT_CHUNK),
          targets,
          m,
          "heatmap",
        );
        if (run !== heatRun) return;
        part.forEach((row, i) => (rows[k + i] = row));
        heatData = { ...heatData, rows: [...rows] };
      }
    } catch (e) {
      if (run === heatRun) heatError = String(e);
    } finally {
      if (run === heatRun) heatProgress = null;
    }
  }

  function hideHeat() {
    heatRun++;
    heatShown = false;
    heatProgress = null;
    heatError = "";
  }

  const heat = $derived.by(() => {
    if (!heatShown || !heatGrid || !heatData) return null;
    const grid = heatGrid;
    const data = heatData;
    // Use the frequencies as they are now, for the places the heatmap has times for.
    const columns = data.destinationIds
      .map((id, k) => ({ k, destination: destinations.find((d) => d.id === id) }))
      .filter((c): c is { k: number; destination: Destination } => !!c.destination?.visits?.count);
    const loaded = data.rows.filter((r) => r);
    // A place no cell can reach (another continent, an island) is left out, not blanking the map.
    const reachable = columns.filter(({ k }) => !loaded.length || loaded.some((r) => r![k]));
    const excluded = heatProgress
      ? []
      : columns.filter((c) => !reachable.includes(c)).map((c) => labelOf(c.destination));
    const values = cellScores(
      grid,
      reachable.map((c) => c.destination),
      data.rows.map((row) => row && reachable.map(({ k }) => row[k])),
    );
    const outdated =
      data.mode !== mode ||
      visited.some((d) => commutes[d.id] !== null && !data.destinationIds.includes(d.id));
    // Quick previews while cells arrive; the full-quality drawing once at the end.
    const image = heatImage(grid, values, heatProgress !== null);
    return { grid, values, image, excluded, outdated };
  });

  const hoverValue = $derived.by(() => {
    if (!heat || !hoverPoint) return undefined;
    const cell = cellAt(heat.grid, hoverPoint.lat, hoverPoint.lon);
    return cell === null ? null : heat.values[cell];
  });

  // ---- CSV export -----------------------------------------------------------

  let exportMessage = $state("");
  const exportReady = $derived(
    starts.length > 0 &&
      destinations.length > 0 &&
      starts.every((s) => destinations.every((d) => timesFor(s)[d.id] !== undefined)),
  );

  async function exportCsv() {
    exportMessage = "";
    const rows = compareRows(
      $state.snapshot(starts),
      $state.snapshot(destinations),
      timesFor,
      scores,
      modeLabel,
      units,
      trafficOn(mode) && matrixTraffic
        ? Object.fromEntries(destinations.map((d) => [d.id, shortDeparture(departureOf(d))]))
        : null,
    );
    const date = new Date().toISOString().slice(0, 10);
    try {
      const path = await saveCsv(rows, `routechecker-${modeNames[mode].toLowerCase()}-${date}.csv`);
      if (path) exportMessage = `Saved ${path.split(/[\\/]/).pop()}`;
    } catch (e) {
      exportMessage = `Could not save: ${e}`;
    }
  }

  // ---- Cache ----------------------------------------------------------------

  let cachedTimes = $state<number | null>(null);
  let confirmingClear = $state(false);

  function refreshCacheSize() {
    cacheSize()
      .then((n) => (cachedTimes = n))
      .catch(() => (cachedTimes = null));
  }

  // Recount whenever a batch of times or heatmap cells arrives.
  $effect(() => {
    void matrix;
    void heatData;
    refreshCacheSize();
  });

  async function clearAllCaches() {
    confirmingClear = false;
    try {
      await clearCache();
    } catch (e) {
      notice = `Could not clear the cache: ${e}`;
      return;
    }
    for (const key in lineCache) delete lineCache[key];
    matrix = {};
    lines = {};
    hideHeat();
    heatGrid = null;
    heatData = null;
    // Fetch the times on screen again.
    retries++;
    refreshCacheSize();
  }

  // ---- Loading and saving ---------------------------------------------------

  onMount(async () => {
    try {
      const saved = await loadSaved();
      starts = saved.starts;
      activeStartId = saved.activeStartId;
      destinations = saved.destinations.map((d, i) => ({ ...d, color: d.color ?? i }));
      loaded = true;
      await tick();
      map.fitAll();
    } catch (e) {
      // `loaded` stays false, so an unreadable file is never overwritten.
      notice = `Saved locations could not be loaded, so changes will not be kept: ${e}`;
    }
  });

  $effect(() => {
    const data = $state.snapshot({
      starts,
      activeStartId: active?.id ?? null,
      destinations,
    });
    if (!loaded) return;
    save(data).catch((e) => (notice = `Could not save: ${e}`));
  });

  // ---- Editing --------------------------------------------------------------

  const unnamed = (lat: number, lon: number): Place => ({
    name: `${lat.toFixed(5)}, ${lon.toFixed(5)}`,
    address: "",
    lat,
    lon,
  });

  // Returns null if there is no address; the pin then keeps its coordinates as a name.
  async function lookUp(lat: number, lon: number) {
    try {
      return await reverseGeocode(lat, lon);
    } catch {
      return null;
    }
  }

  function addStart(place: Place) {
    const id = crypto.randomUUID();
    starts.push({ ...place, id });
    activeStartId = id;
    return id;
  }

  async function addStartAt(lat: number, lon: number) {
    const id = addStart(unnamed(lat, lon));
    const found = await lookUp(lat, lon);
    const start = starts.find((s) => s.id === id);
    if (found && start && start.lat === lat && start.lon === lon) {
      start.name = found.name;
      start.address = found.address;
    }
  }

  async function moveStart(id: string, lat: number, lon: number) {
    const start = starts.find((s) => s.id === id);
    if (!start) return;
    Object.assign(start, unnamed(lat, lon));
    activeStartId = id;
    const found = await lookUp(lat, lon);
    // Skip if it has moved again since.
    if (found && start.lat === lat && start.lon === lon) {
      start.name = found.name;
      start.address = found.address;
    }
  }

  function removeStart(id: string) {
    starts = starts.filter((s) => s.id !== id);
    if (activeStartId === id) activeStartId = starts[0]?.id ?? null;
  }

  function addDestination(place: Place) {
    const id = crypto.randomUUID();
    const color = nextColor(destinations.map((d) => d.color));
    destinations.push({ ...place, id, color });
    return id;
  }

  async function addDestinationAt(lat: number, lon: number) {
    const id = addDestination(unnamed(lat, lon));
    const found = await lookUp(lat, lon);
    const destination = destinations.find((d) => d.id === id);
    if (found && destination) {
      destination.name = found.name;
      destination.address = found.address;
    }
  }

  /** Replaces every start and place with imported ones. */
  function applyImport(imported: Locations) {
    starts = imported.starts;
    destinations = imported.destinations;
    activeStartId = imported.activeStartId;
    selectedId = null;
    renamingId = null;
    editingDepartureId = null;
    hideHeat();
    // An import is also the way back from a saved file that could not be
    // read, so saving resumes once the user has chosen what to keep.
    notice = "";
    loaded = true;
    tick().then(() => map.fitAll());
  }

  function removeDestination(id: string) {
    destinations = destinations.filter((d) => d.id !== id);
    if (selectedId === id) selectedId = null;
  }

  function setVisitCount(destination: Destination, value: string) {
    const count = Math.max(0, Math.round(Number(value) || 0));
    const target = destinations.find((d) => d.id === destination.id);
    if (!target) return;
    target.visits = count ? { count, per: target.visits?.per ?? "week" } : undefined;
  }

  let editingDepartureId = $state<string | null>(null);

  /** Sets when the user usually leaves for a place; null goes back to the default. */
  function setDeparture(destination: Destination, departure: Departure | null) {
    const target = destinations.find((d) => d.id === destination.id);
    if (!target) return;
    const same =
      departure && departure.day === DEFAULT_DAY && departure.time === trafficTime;
    target.departure = departure && !same ? departure : undefined;
  }

  /** "Tue 8 AM", short enough for a chip. */
  const shortDeparture = ({ day, time }: Departure) =>
    `${DAYS[day]} ${formatDeparture({ day, time }).slice(4).replace(":00", "")}`;

  function setVisitPeriod(destination: Destination, per: string) {
    const target = destinations.find((d) => d.id === destination.id);
    if (target?.visits && per in WEEKS_PER) target.visits.per = per as Period;
  }

  function startRenaming(item: Start | Destination) {
    renamingId = item.id;
    nicknameDraft = item.nickname ?? "";
  }

  // Runs on Enter and on leaving the field. Escape clears renamingId first.
  function saveNickname(id: string) {
    if (renamingId !== id) return;
    renamingId = null;
    const target = starts.find((s) => s.id === id) ?? destinations.find((d) => d.id === id);
    if (target) target.nickname = nicknameDraft.trim() || undefined;
  }

  const focusOnMount = (input: HTMLInputElement) => {
    input.focus();
    input.select();
  };

  function pick(lat: number, lon: number) {
    if (clickAction === "view") return;
    notice = "";
    if (clickAction === "start") addStartAt(lat, lon);
    else addDestinationAt(lat, lon);
  }

  function selectStart(id: string) {
    notice = "";
    activeStartId = id;
  }

  function toggleSelected(id: string) {
    notice = "";
    selectedId = selectedId === id ? null : id;
  }
</script>

{#snippet renameForm(item: Start | Destination)}
  <form
    class="rename"
    onsubmit={(e) => {
      e.preventDefault();
      saveNickname(item.id);
    }}
  >
    <input
      {@attach focusOnMount}
      aria-label={`Nickname for ${item.name}`}
      placeholder={item.name}
      maxlength="60"
      bind:value={nicknameDraft}
      onblur={() => saveNickname(item.id)}
      onkeydown={(e) => e.key === "Escape" && (renamingId = null)}
    />
    <button type="submit">Save</button>
  </form>
{/snippet}

{#snippet scoreText(sc: Score | undefined)}
  {#if !sc || sc.waiting}
    <span class="muted">…</span>
  {:else if sc.counted}
    {formatDuration(sc.seconds)}
  {:else}
    <span class="muted">–</span>
  {/if}
{/snippet}

<svelte:window bind:innerHeight={windowHeight} />

<main style:grid-template-columns={`${sidebarWidth}px auto minmax(0, 1fr)`}>
  <aside bind:clientHeight={asideH}>
    <section class="panel" style:height={`${startsShown}px`}>
      <div bind:clientHeight={startsHeaderH}>
      <h2>Starts</h2>
      {#if !starts.length}
        <p class="muted">Add a place you might start from: search, or click the map.</p>
      {/if}
      <SearchBox
        label="Search for a start to add"
        placeholder="Add a start"
        onselect={(place) => {
          addStart(place);
          map.focus(place.lat, place.lon);
        }}
      />
      </div>
      <div class="scroll">
      <ol class="starts" bind:clientHeight={startsListH}>
        {#each starts as start, i (start.id)}
          <li class:selected={start.id === active?.id}>
            {#if renamingId === start.id}
              {@render renameForm(start)}
            {:else}
              <button
                type="button"
                class="row start-row"
                aria-pressed={start.id === active?.id}
                title={start.address || start.name}
                onclick={() => selectStart(start.id)}
              >
                <span class="letter">{letterOf(i)}</span>
                <span class="one-line">
                  <span class="title">{labelOf(start)}</span>
                  <span class="muted">{start.nickname ? start.name : start.address}</span>
                </span>
                <span class="time inline">
                  {#if start.id === bestStartId}<span class="best">Lowest</span>{/if}
                  {@render scoreText(scores[start.id])}
                </span>
              </button>
              <button
                type="button"
                class="tool"
                aria-label={`Nickname ${labelOf(start)}`}
                title="Nickname"
                onclick={() => startRenaming(start)}>✎</button
              >
            {/if}
            <button
              type="button"
              class="tool"
              aria-label={`Remove ${labelOf(start)}`}
              title="Remove"
              onclick={() => removeStart(start.id)}>×</button
            >
          </li>
        {/each}
      </ol>
      </div>
    </section>

    <Splitter
      orientation="horizontal"
      label="Resize starts list"
      value={startsShown}
      min={STARTS.min}
      max={startsMax}
      onmove={(delta) => (startsHeight = clamp(startsShown + delta, STARTS.min, startsMax))}
    />

    <section class="list panel">
      <div bind:clientHeight={placesHeaderH}>
      <h2>Places you go</h2>

      {#if active && destinations.length}
        <div class="score" role="status">
          {#if !score || score.visited === 0}
            <span class="muted">
              Set how often you go to each place to get a weekly travel score.
            </span>
          {:else if score.waiting}
            <span class="muted">Calculating weekly travel…</span>
          {:else}
            <span class="label">
              Weekly travel · {starts.length > 1 ? `${letterOf(starts.indexOf(active))}, ` : ""}{labelOf(active)}
            </span>
            <!-- The details live in the tooltip, to keep this to one line. -->
            <span
              class="value"
              title={score.counted
                ? `${formatDuration(score.seconds)} a week, ${modeLabel}, there and back to ` +
                  `${score.counted} ${score.counted === 1 ? "place" : "places"}. ` +
                  (score.withTraffic
                    ? `Typical traffic from TomTom adds ${formatDuration(score.seconds - score.noTrafficSeconds)}; ` +
                      `${formatDuration(score.noTrafficSeconds)} without it. `
                    : "") +
                  `About ${formatDuration(score.seconds * WEEKS_PER.year)} a year.`
                : ""}
            >
              {#if score.counted}
                <strong>{formatShort(score.seconds)}</strong>
                {#if score.withTraffic}
                  <span class="delta">{formatDelta(score.seconds - score.noTrafficSeconds)}</span>
                {/if}
              {:else}
                <strong>–</strong>
              {/if}
            </span>
            {#if score.unreachable.length}
              <span class="warning">
                Not counted, no route: {score.unreachable.join(", ")}
              </span>
            {/if}
          {/if}
        </div>
      {/if}

      <SearchBox
        label="Search for a destination to add"
        placeholder="Add a destination"
        onselect={(place) => {
          addDestination(place);
          tick().then(() => map.fitAll());
        }}
      />
      {#if trafficNote && trafficOn(mode)}
        <p class="warning" role="status">{trafficNote}</p>
      {/if}
      {#if commuteError || routeError}
        <p class="error" role="alert">
          {commuteError || routeError}
          <button type="button" onclick={() => retries++}>Retry</button>
        </p>
      {/if}
      {#if notice}<p class="error" role="alert">{notice}</p>{/if}

      {#if !destinations.length}
        <p class="muted">
          Add the places you travel to. Their times appear here, quickest first.
        </p>
      {/if}
      </div>

      <div class="scroll">
      <ol>
        {#each sorted as { destination, number, commute } (destination.id)}
          <li class="place" class:selected={selectedId === destination.id}>
            {#if renamingId === destination.id}
              {@render renameForm(destination)}
            {:else}
              <button
                type="button"
                class="row compact"
                aria-pressed={selectedId === destination.id}
                title={destination.address || destination.name}
                onclick={() => toggleSelected(destination.id)}
              >
                <span class="number" style:background={routeColor(destination.color)}>
                  {number}
                </span>
                <span class="name">
                  <span class="title">{labelOf(destination)}</span>
                  <span class="sub muted">
                    {destination.nickname ? destination.name : destination.address}
                  </span>
                </span>
              </button>
            {/if}
            <div class="side">
              <div class="line">
                <span
                  class="time"
                  title={commute?.noTrafficS !== undefined
                    ? `With typical traffic from TomTom, leaving ${formatDeparture(departureOf(destination), true)}. ` +
                      `Without traffic: ${formatDuration(commute.noTrafficS)}. ` +
                      formatDistance(commute.distanceM, units)
                    : commute
                      ? `Without traffic (OpenStreetMap). ${formatDistance(commute.distanceM, units)}`
                      : ""}
                >
                  {#if commute}
                    <strong>{formatDuration(commute.durationS)}</strong>
                    {#if commute.noTrafficS !== undefined}
                      <span class="delta">{formatDelta(commute.durationS - commute.noTrafficS)}</span>
                    {:else}
                      <span class="muted">{formatDistance(commute.distanceM, units)}</span>
                    {/if}
                  {:else if commute === null}
                    <span class="muted">No route</span>
                  {:else if calculating}
                    <span class="muted">…</span>
                  {:else}
                    <span class="muted">–</span>
                  {/if}
                </span>
                {#if renamingId !== destination.id}
                  <button
                    type="button"
                    class="tool"
                    aria-label={`Nickname ${labelOf(destination)}`}
                    title="Nickname"
                    onclick={() => startRenaming(destination)}>✎</button
                  >
                {/if}
                <button
                  type="button"
                  class="tool"
                  aria-label={`Remove ${labelOf(destination)}`}
                  title="Remove"
                  onclick={() => removeDestination(destination.id)}>×</button
                >
              </div>
              <div class="line visits">
                {#if trafficOn(mode)}
                  <button
                    type="button"
                    class="departure-chip"
                    class:custom={destination.departure}
                    aria-expanded={editingDepartureId === destination.id}
                    title={destination.departure
                      ? `You usually leave ${formatDeparture(destination.departure, true)}. Click to change.`
                      : `Default departure, ${formatDeparture(defaultDeparture, true)}. Click to set this place's usual time.`}
                    onclick={() =>
                      (editingDepartureId =
                        editingDepartureId === destination.id ? null : destination.id)}
                    >{shortDeparture(departureOf(destination))}</button
                  >
                {/if}
                <input
                  type="number"
                  min="0"
                  max="99"
                  step="1"
                  placeholder="0"
                  title="How many times you go"
                  aria-label={`Visits to ${labelOf(destination)}`}
                  value={destination.visits?.count ?? ""}
                  oninput={(e) => setVisitCount(destination, e.currentTarget.value)}
                />
                <select
                  title="Per week, month or year"
                  aria-label={`How often you visit ${labelOf(destination)}`}
                  value={destination.visits?.per ?? "week"}
                  disabled={!destination.visits}
                  onchange={(e) => setVisitPeriod(destination, e.currentTarget.value)}
                >
                  <option value="week">×/wk</option>
                  <option value="month">×/mo</option>
                  <option value="year">×/yr</option>
                </select>
                <span
                  class="weekly muted"
                  title={commute && destination.visits ? "Weekly travel to this place, there and back" : ""}
                >
                  {#if commute && destination.visits}
                    {formatShort(weeklySeconds(commute.durationS, destination.visits))}/wk
                  {/if}
                </span>
              </div>
            </div>
            {#if editingDepartureId === destination.id}
              {@const departure = departureOf(destination)}
              <div class="departure-editor">
                <span class="muted">Usually leave</span>
                <select
                  aria-label={`Day you usually go to ${labelOf(destination)}`}
                  value={String(departure.day)}
                  onchange={(e) =>
                    setDeparture(destination, { ...departure, day: Number(e.currentTarget.value) })}
                >
                  {#each DAYS as day, i (day)}<option value={String(i)}>{day}</option>{/each}
                </select>
                <input
                  type="time"
                  aria-label={`Time you usually leave for ${labelOf(destination)}`}
                  value={departure.time}
                  onchange={(e) =>
                    e.currentTarget.value &&
                    setDeparture(destination, { ...departure, time: e.currentTarget.value })}
                />
                {#if destination.departure}
                  <button
                    type="button"
                    class="link"
                    title={`Use the default, ${formatDeparture(defaultDeparture, true)}`}
                    onclick={() => setDeparture(destination, null)}>Default</button
                  >
                {/if}
                <button type="button" class="link" onclick={() => (editingDepartureId = null)}
                  >Done</button
                >
              </div>
            {/if}
            {#if commute && commute.snapM > SNAP_WARNING_M}
              <span class="warning snap">
                Measured from the nearest road, {formatDistance(commute.snapM, units)} away
              </span>
            {/if}
          </li>
        {/each}
      </ol>
      </div>
    </section>

    <footer class="muted" bind:clientHeight={footerH}>
      <TrafficSettings
        status={tomtom}
        time={trafficTime}
        onstatus={(s) => (tomtom = s)}
        ontime={(t) => (trafficTime = t)}
        enabled={trafficEnabled}
        onenabled={(on) => (trafficEnabled = on)}
      />
      {#if trafficOn(mode) && matrixTraffic}
        <span
          title="Traffic comes from TomTom. The map, place search and the heatmap use OpenStreetMap, without traffic."
        >
          Driving times include typical traffic. The orange
          <span class="delta">+time</span> is how much traffic adds.
        </span>
      {:else}
        <span title="Times come from OpenStreetMap.">Driving times don't include traffic.</span>
      {/if}
      <LocationsTransfer
        current={() =>
          $state.snapshot({ starts, activeStartId: active?.id ?? null, destinations })}
        onimport={applyImport}
      />
      <span class="cache">
        {#if confirmingClear}
          Delete all saved times? They will be fetched again, which can be slow.
          <span class="cache-actions">
            <button type="button" class="danger" onclick={clearAllCaches}>Delete</button>
            <button type="button" onclick={() => (confirmingClear = false)}>Cancel</button>
          </span>
        {:else}
          {#if cachedTimes !== null}
            {cachedTimes.toLocaleString()} travel {cachedTimes === 1 ? "time" : "times"} cached.
          {/if}
          <button
            type="button"
            class="link"
            disabled={cachedTimes === 0}
            onclick={() => (confirmingClear = true)}>Clear cache</button
          >
        {/if}
      </span>
    </footer>
  </aside>

  <Splitter
    orientation="vertical"
    label="Resize sidebar"
    value={sidebarWidth}
    min={SIDEBAR.min}
    max={SIDEBAR.max}
    onmove={(delta) => (sidebarWidth = clamp(sidebarWidth + delta, SIDEBAR.min, SIDEBAR.max))}
  />

  <div
    class="map-area"
    style:grid-template-rows={tableShown
      ? `minmax(0, 1fr) auto ${clamp(tableHeight, TABLE.min, tableMax)}px`
      : "minmax(0, 1fr)"}
  >
    <div class="map-wrap">
      <Map
        bind:this={map}
        {starts}
        activeStartId={active?.id ?? null}
        {startLabels}
        {bestStartId}
        {destinations}
        {selectedId}
        routes={showRoutes ? routes : []}
        trafficRoutes={trafficOn(mode) && matrixTraffic}
        heat={heat?.image ?? null}
        editable={clickAction !== "view"}
        onpick={pick}
        onmovestart={moveStart}
        onselectstart={selectStart}
        onselect={toggleSelected}
        onhover={(lat, lon) => (hoverPoint = { lat, lon })}
      />
      <div class="map-controls">
        <div class="segmented" role="group" aria-label="Clicking the map">
          <button
            type="button"
            aria-pressed={clickAction === "view"}
            title="Clicking the map does nothing, and pins cannot be dragged"
            onclick={() => (clickAction = "view")}>View only</button
          >
          <button
            type="button"
            aria-pressed={clickAction === "start"}
            onclick={() => (clickAction = "start")}>Click adds start</button
          >
          <button
            type="button"
            aria-pressed={clickAction === "destination"}
            onclick={() => (clickAction = "destination")}>Click adds destination</button
          >
        </div>
        <button
          type="button"
          aria-pressed={showRoutes}
          title="Route lines from the selected start to your places"
          onclick={() => (showRoutes = !showRoutes)}>Routes</button
        >
        <button
          type="button"
          aria-pressed={heatShown}
          onclick={() => (heatShown ? hideHeat() : computeHeat())}>Heatmap</button
        >
        <button type="button" onclick={() => map.fitAll()}>Show all</button>
      </div>
      {#if starts.length > 1}
        <button
          type="button"
          class="table-toggle"
          aria-pressed={tableShown}
          aria-controls="compare-table"
          onclick={() => (showTable = !showTable)}
          >{tableShown ? "▾ Hide table" : "▴ Compare table"}</button
        >
      {/if}
      {#if heatShown}
        <div class="legend-slot">
          <HeatLegend
            modeName={modeNames[heatData?.mode ?? mode] +
              ((heatData?.mode ?? mode) === "car" ? " without traffic" : "")}
            breaks={heat?.image?.breaks ?? null}
            hover={hoverValue}
            progress={heatProgress}
            outdated={heat?.outdated ?? false}
            excluded={heat?.excluded ?? []}
            error={heatError}
            onupdate={computeHeat}
            onclose={hideHeat}
          />
        </div>
      {/if}
    </div>
    {#if tableShown}
      <Splitter
        orientation="horizontal"
        label="Resize table"
        value={clamp(tableHeight, TABLE.min, tableMax)}
        min={TABLE.min}
        max={tableMax}
        onmove={(delta) =>
          (tableHeight = clamp(clamp(tableHeight, TABLE.min, tableMax) - delta, TABLE.min, tableMax))}
      />
      <div class="compare" id="compare-table">
        <div class="compare-bar">
          <strong>Compare starts</strong>
          {#if exportMessage}
            <span class:error={exportMessage.startsWith("Could")} class="muted" role="status">
              {exportMessage}
            </span>
          {/if}
          <button
            type="button"
            class="small"
            disabled={!exportReady}
            title={exportReady
              ? "Save every start's times to each place as a spreadsheet file"
              : "Available once every start has its times"}
            onclick={exportCsv}>Export CSV</button
          >
        </div>
        <CompareTable
          {starts}
          {destinations}
          {timesFor}
          {scores}
          activeStartId={active?.id ?? null}
          {bestStartId}
          departures={trafficOn(mode) && matrixTraffic
            ? Object.fromEntries(destinations.map((d) => [d.id, shortDeparture(departureOf(d))]))
            : null}
          onselect={selectStart}
        />
      </div>
    {/if}
  </div>
</main>

<style>
  :global(:root) {
    color-scheme: light dark;
    --bg: light-dark(#ffffff, #1b2128);
    --raised: light-dark(#f2f4f7, #262e37);
    --text: light-dark(#16202b, #e8edf2);
    --muted: light-dark(#566473, #a3b0bd);
    --border: light-dark(#d5dbe2, #3a4550);
    --accent: light-dark(#0b63ce, #6db1ff);
    --on-accent: light-dark(#ffffff, #0d1a28);
    --danger: light-dark(#b3261e, #ff9d94);
    --warning: light-dark(#8a5200, #f0b95b);
    font: 14px/1.45 "Segoe UI", system-ui, sans-serif;
    color: var(--text);
    background: var(--bg);
  }
  :global(body) {
    margin: 0;
    /* Each panel scrolls on its own; the window itself never should. */
    overflow: hidden;
  }
  :global(button),
  :global(input) {
    font: inherit;
    color: inherit;
    padding: 6px 10px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
  :global(button) {
    cursor: pointer;
  }
  :global(button:hover:not(:disabled)) {
    background: var(--raised);
  }
  :global(button:disabled) {
    opacity: 0.55;
    cursor: default;
  }
  :global(:focus-visible) {
    outline: 2px solid var(--accent);
    outline-offset: -2px;
  }
  :global(.muted) {
    color: var(--muted);
  }
  :global(.error) {
    color: var(--danger);
  }

  main {
    display: grid;
    height: 100vh;
  }
  /* The sidebar itself does not scroll; each list inside it does. */
  aside {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  section {
    padding: 16px;
  }
  section + section {
    border-top: 1px solid var(--border);
  }
  .panel {
    display: flex;
    flex-direction: column;
    flex-shrink: 0;
    min-height: 0;
    padding-bottom: 0;
  }
  .list {
    flex: 1 1 0;
  }
  /* The last paragraph's margin would otherwise sit outside the measured header. */
  .panel > div:first-child {
    display: flow-root;
  }
  .scroll {
    flex: 1;
    min-height: 0;
    margin: 12px -16px 0;
    overflow-y: auto;
    border-top: 1px solid var(--border);
  }
  .scroll ol {
    margin: 0;
  }
  .scroll li:first-child {
    border-top: 0;
  }
  h2 {
    margin: 0 0 8px;
    font-size: 16px;
  }
  .small {
    padding: 3px 10px;
    font-size: 12px;
  }
  p {
    margin: 10px 0;
  }
  .segmented {
    display: flex;
  }
  .segmented button {
    flex: 1;
    border-radius: 0;
  }
  .segmented button + button {
    margin-left: -1px;
  }
  .segmented button:first-child {
    border-radius: 6px 0 0 6px;
  }
  .segmented button:last-child {
    border-radius: 0 6px 6px 0;
  }
  .segmented button[aria-pressed="true"],
  .map-controls > button[aria-pressed="true"] {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }

  ol {
    list-style: none;
    margin: 12px -16px 0;
    padding: 0;
  }
  li {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    padding-right: 8px;
    border-top: 1px solid var(--border);
  }
  li.selected {
    background: var(--raised);
  }
  .row {
    flex: 1;
    min-width: 0;
    display: grid;
    grid-template-columns: auto 1fr auto;
    align-items: center;
    gap: 2px 10px;
    padding: 10px 8px 10px 16px;
    border: 0;
    border-radius: 0;
    background: none;
    text-align: left;
  }
  .number,
  .letter {
    display: grid;
    place-items: center;
    width: 22px;
    height: 22px;
    border-radius: 50%;
    color: #fff;
    font-size: 12px;
    font-weight: 600;
  }
  .letter {
    border-radius: 5px;
    background: #5b6670;
  }
  li.selected .letter {
    background: #111;
  }
  .best {
    display: block;
    margin-top: 2px;
    padding: 0 6px;
    border-radius: 4px;
    background: var(--text);
    color: var(--bg);
    font-size: 11px;
    text-align: center;
  }
  .name {
    overflow-wrap: anywhere;
  }
  .name span {
    display: block;
    font-size: 12px;
  }
  /* Places: two lines each. Name and address on the left; time, buttons and
     how often on the right. */
  li.place {
    flex-wrap: nowrap;
    align-items: stretch;
  }
  .row.compact {
    grid-template-columns: auto 1fr;
    padding: 6px 4px 6px 16px;
  }
  .row.compact .name {
    min-width: 0;
  }
  .row.compact .title,
  .row.compact .sub {
    display: block;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .row.compact .sub {
    font-size: 12px;
  }
  .side {
    display: grid;
    align-content: center;
    gap: 2px;
    padding: 4px 0;
  }
  .side .line {
    display: flex;
    align-items: center;
    justify-content: flex-end;
    gap: 4px;
  }
  .side .time {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }
  .side .time strong {
    font-size: 15px;
  }
  .side .time strong + span {
    display: inline;
    font-size: 12px;
  }
  .side .tool {
    padding: 2px 4px;
    font-size: 15px;
  }
  .visits {
    font-size: 12px;
  }
  .visits input {
    width: 3.2em;
    padding: 1px 4px;
    font-size: 12px;
  }
  .visits select {
    font: inherit;
    color: inherit;
    padding: 1px 2px;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
  .weekly {
    min-width: 4.5em;
    padding-right: 4px;
    text-align: right;
    font-variant-numeric: tabular-nums;
  }
  li.place .rename {
    padding: 6px 4px 6px 16px;
  }
  /* The snap warning, when shown, takes its own line under the row. */
  li.place:has(.snap) {
    flex-wrap: wrap;
  }
  .snap {
    flex-basis: 100%;
    padding: 0 8px 6px 48px;
  }
  /* One line: whose score on the left, the weekly total on the right. */
  .score {
    display: grid;
    grid-template-columns: minmax(0, 1fr) auto;
    align-items: baseline;
    gap: 2px 8px;
    margin-bottom: 8px;
    padding: 5px 10px;
    border-radius: 6px;
    background: var(--raised);
  }
  .score > .muted,
  .score > .warning {
    grid-column: 1 / -1;
  }
  .score .label {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
    color: var(--muted);
  }
  .score .value {
    display: flex;
    align-items: baseline;
    gap: 5px;
    white-space: nowrap;
  }
  .score strong {
    font-size: 17px;
    line-height: 1.3;
  }
  /* What traffic adds to a time. */
  .delta {
    color: var(--warning);
    font-size: 12px;
    font-weight: 600;
    font-variant-numeric: tabular-nums;
  }
  /* Starts: one line each, name then address, score on the right. */
  .row.start-row {
    padding: 6px 4px 6px 16px;
  }
  .one-line {
    min-width: 0;
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
  }
  .one-line .muted {
    margin-left: 4px;
    font-size: 12px;
  }
  .time.inline {
    display: flex;
    align-items: center;
    gap: 6px;
  }
  .time.inline .best {
    margin: 0;
  }
  /* When the user usually leaves for a place, for traffic. */
  .departure-chip {
    padding: 0 5px;
    border: 1px dashed var(--border);
    border-radius: 4px;
    background: none;
    color: var(--muted);
    font-size: 11px;
    line-height: 1.6;
    white-space: nowrap;
  }
  .departure-chip.custom {
    border-style: solid;
    border-color: var(--warning);
    color: var(--warning);
  }
  .departure-editor {
    flex-basis: 100%;
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 0 8px 6px 48px;
    font-size: 12px;
  }
  .departure-editor select,
  .departure-editor input {
    padding: 1px 4px;
    font: inherit;
    color: inherit;
    border: 1px solid var(--border);
    border-radius: 6px;
    background: var(--bg);
  }
  li.place:has(.departure-editor) {
    flex-wrap: wrap;
  }
  .score span {
    font-size: 12px;
  }
  .rename {
    flex: 1;
    min-width: 0;
    display: flex;
    gap: 8px;
    padding: 10px 8px 10px 16px;
  }
  .rename input {
    flex: 1;
    min-width: 0;
  }
  .time {
    text-align: right;
    white-space: nowrap;
    font-variant-numeric: tabular-nums;
  }
  .time strong {
    font-size: 16px;
  }
  .time strong + span {
    display: block;
    font-size: 12px;
  }
  .warning {
    grid-column: 2 / -1;
    font-size: 12px;
    color: var(--warning);
  }
  .tool {
    padding: 6px 8px;
    border: 0;
    background: none;
    font-size: 18px;
    line-height: 1;
    color: var(--muted);
  }
  footer {
    display: grid;
    gap: 4px;
    padding: 10px 16px;
    border-top: 1px solid var(--border);
    font-size: 12px;
  }
  .cache-actions {
    display: flex;
    gap: 8px;
    margin-top: 6px;
  }
  .cache-actions button {
    padding: 3px 10px;
    font-size: 12px;
  }
  .danger {
    border-color: var(--danger);
    color: var(--danger);
  }
  .link {
    padding: 0;
    border: 0;
    background: none;
    color: var(--accent);
    font-size: 12px;
    text-decoration: underline;
  }
  .link:hover:not(:disabled) {
    background: none;
  }

  .map-area {
    display: grid;
    /* Without this a wide table would widen the column and the whole window. */
    grid-template-columns: minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
  }
  .map-wrap {
    position: relative;
    min-height: 0;
  }
  .compare {
    display: grid;
    grid-template-rows: auto minmax(0, 1fr);
    min-width: 0;
    min-height: 0;
    overflow: hidden;
  }
  /* The table's own header bar, with its export. */
  .compare-bar {
    display: flex;
    align-items: center;
    gap: 10px;
    padding: 5px 10px;
    border-bottom: 1px solid var(--border);
    font-size: 13px;
  }
  .compare-bar .muted,
  .compare-bar .error {
    overflow: hidden;
    white-space: nowrap;
    text-overflow: ellipsis;
    font-size: 12px;
  }
  .compare-bar button {
    margin-left: auto;
    flex-shrink: 0;
  }
  /* Opens and closes the table, at the bottom edge of the map. */
  .table-toggle {
    position: absolute;
    left: 50%;
    bottom: 0;
    z-index: 1000;
    translate: -50% 0;
    padding: 3px 14px;
    border-radius: 6px 6px 0 0;
    border-bottom: 0;
    font-size: 12px;
    box-shadow: 0 -1px 4px rgb(0 0 0 / 25%);
  }
  .table-toggle[aria-pressed="true"],
  .map-controls > button[aria-pressed="true"] {
    background: var(--accent);
    border-color: var(--accent);
    color: var(--on-accent);
  }
  .map-controls {
    position: absolute;
    top: 10px;
    right: 10px;
    display: flex;
    gap: 8px;
    white-space: nowrap;
  }
  .legend-slot {
    position: absolute;
    left: 10px;
    bottom: 24px;
  }
</style>
