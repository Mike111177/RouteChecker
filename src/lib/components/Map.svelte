<script lang="ts">
  import L from "leaflet";
  import "leaflet/dist/leaflet.css";
  import { onMount } from "svelte";
  import { routeColor } from "$lib/colors";
  import { formatDuration, labelOf, letterOf } from "$lib/format";
  import type { Bounds, HeatImage } from "$lib/heatmap";
  import type { Destination, Line, Start } from "$lib/types";

  interface Props {
    starts: Start[];
    activeStartId: string | null;
    /** Shown above each start when set, keyed by start id */
    startLabels: Record<string, string> | null;
    bestStartId: string | null;
    destinations: Destination[];
    selectedId: string | null;
    /** Quickest first */
    routes: { id: string; line: Line }[];
    heat: HeatImage | null;
    /** Route lines are TomTom routes with traffic */
    trafficRoutes: boolean;
    /** Whether start pins can be dragged */
    editable: boolean;
    onpick: (lat: number, lon: number) => void;
    onmovestart: (id: string, lat: number, lon: number) => void;
    onselectstart: (id: string) => void;
    onselect: (id: string) => void;
    onhover: (lat: number, lon: number) => void;
  }
  let {
    starts,
    activeStartId,
    startLabels,
    bestStartId,
    destinations,
    selectedId,
    routes,
    heat,
    trafficRoutes,
    editable,
    onpick,
    onmovestart,
    onselectstart,
    onselect,
    onhover,
  }: Props = $props();

  let element: HTMLDivElement;
  let map = $state.raw<L.Map>();
  const markers = L.layerGroup();
  const lines = L.layerGroup();
  const heatLayer = L.layerGroup();

  onMount(() => {
    const m = L.map(element).setView([30, 0], 2);
    L.tileLayer("https://tile.openstreetmap.org/{z}/{x}/{y}.png", {
      maxZoom: 19,
      attribution:
        '&copy; <a href="https://www.openstreetmap.org/copyright" target="_blank">OpenStreetMap</a> contributors, routing by <a href="https://project-osrm.org" target="_blank">OSRM</a> and <a href="https://routing.openstreetmap.de/about.html" target="_blank">FOSSGIS</a>',
    }).addTo(m);
    // Below route lines and pins.
    m.createPane("heat").style.zIndex = "350";
    heatLayer.addTo(m);
    lines.addTo(m);
    markers.addTo(m);
    m.on("click", (e) => {
      const { lat, lng } = e.latlng.wrap();
      onpick(lat, lng);
    });
    m.on("mousemove", (e) => onhover(e.latlng.lat, e.latlng.lng));
    const observer = new ResizeObserver(() => m.invalidateSize());
    observer.observe(element);
    map = m;
    return () => {
      observer.disconnect();
      m.remove();
    };
  });

  const icon = (className: string, html = "") =>
    L.divIcon({ className: `pin ${className}`, html, iconSize: [26, 26] });

  // Text nodes, because Leaflet treats strings as HTML.
  function text(content: string) {
    const span = document.createElement("span");
    span.textContent = content;
    return span;
  }

  $effect(() => {
    if (!map) return;
    markers.clearLayers();
    destinations.forEach((d, i) => {
      const { id } = d;
      const marker = L.marker([d.lat, d.lon], {
        icon: icon(id === selectedId ? "selected" : "", String(i + 1)),
        alt: labelOf(d),
      })
        .bindTooltip(text(labelOf(d)), { offset: [13, 0] })
        .on("click", () => onselect(id))
        .addTo(markers);
      marker.getElement()!.style.background = routeColor(d.color);
    });

    starts.forEach((start, i) => {
      const { id } = start;
      const active = id === activeStartId;
      const name = `Start ${letterOf(i)}: ${labelOf(start)}`;
      const marker = L.marker([start.lat, start.lon], {
        icon: icon(`start${active ? " active" : ""}`, letterOf(i)),
        alt: name,
        title: startLabels ? name : "",
        draggable: editable,
        zIndexOffset: active ? 1000 : 500,
      });
      const label = startLabels?.[id];
      if (label) {
        marker.bindTooltip(text(label), {
          permanent: true,
          direction: "top",
          offset: [0, -12],
          className: `start-label${id === bestStartId ? " best" : ""}`,
        });
      } else {
        marker.bindTooltip(text(name), { offset: [13, 0] });
      }
      marker.on("click", () => onselectstart(id));
      marker.on("dragend", () => {
        const { lat, lng } = marker.getLatLng().wrap();
        onmovestart(id, lat, lng);
      });
      marker.addTo(markers);
    });
  });

  $effect(() => {
    if (!map) return;
    lines.clearLayers();
    // Longest first and widest, so routes sharing a road show as nested bands.
    const step = Math.min(2.5, 8 / Math.max(1, routes.length - 1));
    const drawn = routes
      .map(({ id, line }, i) => ({
        id,
        line,
        weight: 4 + i * step,
        destination: destinations.find((d) => d.id === id),
      }))
      .reverse();
    // The selected route goes on top of the others.
    drawn.sort((a, b) => Number(a.id === selectedId) - Number(b.id === selectedId));

    for (const { line, weight } of drawn) {
      L.polyline(line, {
        className: "route-casing",
        weight: weight + 3,
        interactive: false,
      }).addTo(lines);
    }
    for (const { id, line, weight, destination } of drawn) {
      if (!destination) continue;
      L.polyline(line, {
        color: routeColor(destination.color),
        opacity: !selectedId || id === selectedId ? 1 : 0.35,
        weight: id === selectedId ? 6 : weight,
        // A click on a route must not also count as a click on the map.
        bubblingMouseEvents: false,
      })
        .bindTooltip(
          text(labelOf(destination) + (trafficRoutes ? " · TomTom route, typical traffic" : "")),
          { sticky: true },
        )
        .on("click", () => onselect(id))
        .addTo(lines);
    }
  });

  $effect(() => {
    if (!map) return;
    heatLayer.clearLayers();
    if (!heat) return;
    L.imageOverlay(heat.url, heat.bounds, {
      pane: "heat",
      opacity: 0.72,
      interactive: false,
      className: "heat-image",
    }).addTo(heatLayer);
    if (heat.best) {
      L.marker([heat.best.lat, heat.best.lon], {
        icon: L.divIcon({ className: "best-spot", iconSize: [14, 14] }),
        interactive: false,
        keyboard: false,
      })
        .bindTooltip(text(`Lowest: ${formatDuration(heat.best.seconds)}/week`), {
          permanent: true,
          direction: "right",
          offset: [8, 0],
          className: "best-label",
        })
        .addTo(heatLayer);
    }
  });

  const selectedLine = $derived(routes.find((r) => r.id === selectedId)?.line);
  $effect(() => {
    if (map && selectedLine?.length) {
      map.fitBounds(L.latLngBounds(selectedLine), { padding: [50, 50] });
    }
  });

  export function focus(lat: number, lon: number) {
    map?.setView([lat, lon], Math.max(map.getZoom(), 13));
  }

  export function fitAll() {
    const points = [...starts, ...destinations];
    if (!map || !points.length) return;
    map.fitBounds(
      points.map((p): [number, number] => [p.lat, p.lon]),
      { padding: [60, 60], maxZoom: 14 },
    );
  }

  export function show(area: Bounds) {
    map?.fitBounds(
      [
        [area.south, area.west],
        [area.north, area.east],
      ],
      { padding: [20, 20] },
    );
  }
</script>

<div class="map" bind:this={element}></div>

<style>
  .map {
    width: 100%;
    height: 100%;
    /* Keeps Leaflet's internal z-indexes below the rest of the page */
    isolation: isolate;
  }
  .map :global(.pin) {
    display: grid;
    place-items: center;
    border: 2px solid #fff;
    border-radius: 50%;
    background: #111;
    color: #fff;
    font: 600 12px/1 system-ui, sans-serif;
    box-shadow: 0 1px 4px rgb(0 0 0 / 45%);
  }
  .map :global(.pin.selected) {
    outline: 3px solid #111;
  }
  .map :global(.pin.start) {
    border-radius: 6px;
    background: #5b6670;
  }
  .map :global(.pin.start.active) {
    background: #111;
    outline: 3px solid #fff;
    box-shadow: 0 0 0 5px #111;
  }
  .map :global(.start-label) {
    padding: 2px 6px;
    font: 600 13px/1.3 system-ui, sans-serif;
    font-variant-numeric: tabular-nums;
    color: #16202b;
  }
  .map :global(.start-label.best) {
    background: #16202b;
    border-color: #16202b;
    color: #fff;
  }
  .map :global(.start-label.best::before) {
    border-top-color: #16202b;
  }
  .map :global(.route-casing) {
    stroke: #fff;
  }
  .map :global(.heat-image) {
    /* Blend between the image's pixels when zoomed in, so band edges stay smooth. */
    image-rendering: auto;
  }
  .map :global(.best-spot) {
    border: 3px solid #fff;
    border-radius: 50%;
    background: #111;
    box-shadow: 0 0 0 2px #111;
  }
  .map :global(.best-label) {
    font-weight: 600;
  }

  /* Dark map, following the app's theme. OpenStreetMap has no dark tiles, so
     the tiles alone are inverted and their hues turned back (water stays blue,
     parks green). Routes, pins and the heatmap are in other panes and keep
     their true colours. */
  @media (prefers-color-scheme: dark) {
    /* The map element is itself the Leaflet container. Its background shows
       wherever tiles have not loaded yet, such as while zooming out, so it
       must be dark too, not Leaflet's light grey. */
    .map {
      background: #1b2128;
    }
    .map :global(.leaflet-tile-pane) {
      filter: invert(1) hue-rotate(180deg) brightness(0.95) contrast(0.9) saturate(0.7);
    }
    .map :global(.route-casing) {
      stroke: #1b2128;
    }
    .map :global(.leaflet-bar a) {
      background: #262e37;
      border-color: #3a4550;
      color: #e8edf2;
    }
    .map :global(.leaflet-bar a:hover) {
      background: #323c47;
    }
    .map :global(.leaflet-control-attribution) {
      background: rgb(27 33 40 / 80%);
      color: #a3b0bd;
    }
    .map :global(.leaflet-control-attribution a) {
      color: #6db1ff;
    }
    .map :global(.leaflet-tooltip) {
      background: #262e37;
      border-color: #3a4550;
      color: #e8edf2;
      box-shadow: 0 1px 4px rgb(0 0 0 / 50%);
    }
    .map :global(.leaflet-tooltip-top::before) {
      border-top-color: #262e37;
    }
    .map :global(.leaflet-tooltip-right::before) {
      border-right-color: #262e37;
    }
    .map :global(.leaflet-tooltip-left::before) {
      border-left-color: #262e37;
    }
    .map :global(.start-label) {
      color: #e8edf2;
    }
    /* The lowest start's label stands out light on the dark map. */
    .map :global(.start-label.best) {
      background: #e8edf2;
      border-color: #e8edf2;
      color: #16202b;
    }
    .map :global(.start-label.best::before) {
      border-top-color: #e8edf2;
    }
    .map :global(.pin.start.active) {
      outline-color: #1b2128;
      box-shadow: 0 0 0 5px #e8edf2;
    }
  }
</style>
