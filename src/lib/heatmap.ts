// A grid of possible starts around the user's places, scored by weekly travel.
import { WEEKS_PER, weeklySeconds } from "./format";
import type { Commute, Destination, Mode } from "./types";

export interface Bounds {
  west: number;
  east: number;
  south: number;
  north: number;
}

export interface Grid {
  /** Edges of cell (0, 0), on a fixed lattice so the same cells recur when panning */
  west: number;
  south: number;
  lonStep: number;
  latStep: number;
  cols: number;
  rows: number;
  /** Cell centres, row by row from the south-west */
  points: { lat: number; lon: number }[];
}

/** Widest area worth scoring: nobody commutes daily across more than this. */
const MAX_SPAN_KM: Record<Mode, number> = { car: 120, bike: 40, foot: 16 };
const KM_PER_DEGREE = 111.32;

/**
 * The area to score: around the starts and the places that count, padded a
 * little. If they spread wider than is sensible for the mode, the area centres
 * on where the user goes most often, weighted by visits.
 */
export function heatArea(
  starts: { lat: number; lon: number }[],
  places: { lat: number; lon: number; weight: number }[],
  mode: Mode,
): Bounds | null {
  const points = [...starts, ...places];
  if (!points.length) return null;
  const lats = points.map((p) => p.lat);
  const lons = points.map((p) => p.lon);
  let south = Math.min(...lats);
  let north = Math.max(...lats);
  let west = Math.min(...lons);
  let east = Math.max(...lons);

  const midLat = (south + north) / 2;
  const kmPerLon = KM_PER_DEGREE * Math.max(0.1, Math.cos((midLat * Math.PI) / 180));
  const maxLat = MAX_SPAN_KM[mode] / KM_PER_DEGREE;
  const maxLon = MAX_SPAN_KM[mode] / kmPerLon;

  // Pad by a fifth, and at least 3 km, so the best spot is not cut off at an edge.
  const padLat = Math.max((north - south) * 0.2, 3 / KM_PER_DEGREE);
  const padLon = Math.max((east - west) * 0.2, 3 / kmPerLon);
  south -= padLat;
  north += padLat;
  west -= padLon;
  east += padLon;

  if (north - south > maxLat || east - west > maxLon) {
    const weighted = places.length ? places : points.map((p) => ({ ...p, weight: 1 }));
    const total = weighted.reduce((sum, p) => sum + p.weight, 0) || 1;
    const lat = weighted.reduce((sum, p) => sum + p.lat * p.weight, 0) / total;
    const lon = weighted.reduce((sum, p) => sum + p.lon * p.weight, 0) / total;
    if (north - south > maxLat) [south, north] = [lat - maxLat / 2, lat + maxLat / 2];
    if (east - west > maxLon) [west, east] = [lon - maxLon / 2, lon + maxLon / 2];
  }
  return {
    south: Math.max(-85, south),
    north: Math.min(85, north),
    west: Math.max(-180, west),
    east: Math.min(180, east),
  };
}

const STEPS = [0.0025, 0.005, 0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1, 2];
const MAX_COLS = 28;
const MAX_ROWS = 36;

const round6 = (n: number) => Math.round(n * 1e6) / 1e6;

export function gridFor(view: Bounds): Grid {
  const centre = (view.south + view.north) / 2;
  // Roughly square cells, with a factor that only changes every few degrees of latitude.
  const squash = Math.max(0.1, Math.round(Math.cos((centre * Math.PI) / 180) * 10) / 10);
  const fits = (step: number) =>
    (view.east - view.west) / step <= MAX_COLS &&
    (view.north - view.south) / (step * squash) <= MAX_ROWS;
  const lonStep = STEPS.find(fits) ?? STEPS[STEPS.length - 1];
  const latStep = lonStep * squash;

  const i0 = Math.floor(view.west / lonStep);
  const j0 = Math.floor(view.south / latStep);
  const cols = Math.ceil(view.east / lonStep) - i0;
  const rows = Math.ceil(view.north / latStep) - j0;
  const points = [];
  for (let j = 0; j < rows; j++) {
    for (let i = 0; i < cols; i++) {
      points.push({
        lat: round6((j0 + j + 0.5) * latStep),
        lon: round6((i0 + i + 0.5) * lonStep),
      });
    }
  }
  return { west: i0 * lonStep, south: j0 * latStep, lonStep, latStep, cols, rows, points };
}

export function cellAt(grid: Grid, lat: number, lon: number): number | null {
  const i = Math.floor((lon - grid.west) / grid.lonStep);
  const j = Math.floor((lat - grid.south) / grid.latStep);
  if (i < 0 || j < 0 || i >= grid.cols || j >= grid.rows) return null;
  return j * grid.cols + i;
}

/**
 * Weekly travel from each cell, or null where it is unknown: off the road
 * network (lakes, parks) or with no route to a place.
 */
export function cellScores(
  grid: Grid,
  destinations: Destination[],
  rows: ((Commute | null)[] | undefined)[],
): (number | null)[] {
  const cellMetres = grid.lonStep * 111_320 * Math.cos(((grid.south + grid.rows * grid.latStep / 2) * Math.PI) / 180);
  // A cell counts if the router found a road within reach of its centre.
  const maxSnap = Math.max(300, 0.6 * cellMetres);
  return rows.map((row) => {
    if (!row) return null;
    let total = 0;
    for (let k = 0; k < destinations.length; k++) {
      const commute = row[k];
      if (!commute || commute.snapM > maxSnap) return null;
      total += weeklySeconds(commute.durationS, destinations[k].visits);
    }
    return total;
  });
}

/** Visits per week, used to weight where the heatmap centres. */
export const visitsPerWeek = (d: Destination) =>
  d.visits ? d.visits.count / WEEKS_PER[d.visits.per] : 0;

/**
 * Eight bands from green (least travel) through yellow to red (most): the
 * ColorBrewer RdYlGn scale, its darkest green lightened a touch so table text
 * on it stays readable. Red and green are hard to tell apart for some
 * colour-blind readers, so the legend and table also show the times.
 */
export const BAND_COLOURS = [
  "#20a055", "#66bd63", "#a6d96a", "#d9ef8b", "#fee08b", "#fdae61", "#f46d43", "#d73027",
];
const BAND_RGB = BAND_COLOURS.map((hex) => {
  const n = parseInt(hex.slice(1), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
});

/**
 * Pixels per map cell in the heatmap image: as many as keep the image within
 * about 2000 pixels, up to 32, so band edges follow smooth contours even when
 * zoomed in.
 */
export const pixelsPerCell = (cols: number, rows: number) =>
  Math.max(10, Math.min(32, Math.floor(2048 / Math.max(cols, rows))));

/** Sample positions within each pixel, for antialiasing (a 2 x 2 grid). */
const SUBSAMPLES: [number, number][] = [
  [0.25, 0.25],
  [0.75, 0.25],
  [0.25, 0.75],
  [0.75, 0.75],
];

export interface HeatImage {
  url: string;
  bounds: [[number, number], [number, number]];
  /** Band edges: band k covers breaks[k] to breaks[k + 1] */
  breaks: number[];
  best: { lat: number; lon: number; seconds: number } | null;
}

export function bandOf(value: number, breaks: number[]): number {
  let k = 0;
  while (k < BAND_COLOURS.length - 1 && value >= breaks[k + 1]) k++;
  return k;
}

/** Spots up to this many times the best value get the scale's detail. */
const FOCUS_RATIO = 1.5;
/** ...or at least this share of the area, the best part, if that reaches further. */
const FOCUS_SHARE = 0.25;

/**
 * Band edges: band k covers breaks[k] to breaks[k + 1]. The colours are spread
 * over the competitive spots, so the far outskirts, often several times the
 * best value, do not use up most of the colours. Everything past that shares
 * the last band.
 */
export function bandBreaks(sorted: number[]): number[] {
  const best = sorted[0];
  const cutoff = Math.max(
    best * FOCUS_RATIO,
    sorted[Math.floor((sorted.length - 1) * FOCUS_SHARE)],
  );
  const focus = sorted.filter((v) => v <= cutoff);
  const n = BAND_COLOURS.length;
  // Each band covers an equal share of the focus area, so every colour is used there.
  const breaks = Array.from(
    { length: n },
    (_, k) => focus[Math.min(focus.length - 1, Math.round((k / n) * (focus.length - 1)))],
  );
  // The last edge is the focus limit; the legend shows it with a "+".
  breaks.push(focus[focus.length - 1]);
  return breaks;
}

/** How faint the worst spots get, so they still show as bad. */
export const MIN_OPACITY = 0.1;
/** The fade is complete this far past the scale's last edge (0.5 = at 1.5 times it). */
const FADE_SPAN = 0.5;

/**
 * Spots within the scale are solid. Past its last edge they fade out, the
 * worse the fainter, reaching MIN_OPACITY at 1.5 times that edge, so the
 * really bad areas recede and the map shows through.
 */
export function opacityOf(value: number, breaks: number[]): number {
  const edge = breaks[breaks.length - 1];
  if (value <= edge) return 1;
  const past = (value - edge) / (edge * FADE_SPAN);
  return Math.max(MIN_OPACITY, 1 - past * (1 - MIN_OPACITY));
}

/** The heatmap fades out over this many cells at its edges and around gaps. */
export const FEATHER_CELLS = 1.5;

/** 0 to 1, easing in and out, for a fade without a visible start or end. */
const smooth = (t: number) => {
  const x = Math.min(1, Math.max(0, t));
  return x * x * (3 - 2 * x);
};

/**
 * For each cell: how far its centre is from the nearest cell without a value
 * (a lake, or no route), in cells, up to a little past the feather width.
 * Cells without a value are 0.
 */
export function gapDistances(cols: number, rows: number, scores: (number | null)[]): number[] {
  const gaps: [number, number][] = [];
  scores.forEach((v, index) => {
    if (v === null) gaps.push([index % cols, Math.floor(index / cols)]);
  });
  const cap = FEATHER_CELLS + 1;
  return scores.map((v, index) => {
    if (v === null) return 0;
    const i = index % cols;
    const j = Math.floor(index / cols);
    let nearest = cap;
    for (const [gi, gj] of gaps) {
      // Measured to the gap cell's near side, not its centre.
      nearest = Math.min(nearest, Math.hypot(gi - i, gj - j) - 0.5);
    }
    return nearest;
  });
}

/**
 * How much of a point to show, for a soft edge: 1 well inside the heatmap,
 * easing to 0 at the edge of its area and at gaps. gx and gy are in cells,
 * measured from the centre of cell (0, 0).
 */
export function featherAt(
  gx: number,
  gy: number,
  cols: number,
  rows: number,
  gap: (i: number, j: number) => number,
): number {
  const toEdge = Math.min(gx + 0.5, cols - 0.5 - gx, gy + 0.5, rows - 0.5 - gy);
  // Distance to a gap, blended between the four nearest cell centres.
  const i = Math.floor(gx);
  const j = Math.floor(gy);
  const fx = gx - i;
  const fy = gy - j;
  const toGap =
    gap(i, j) * (1 - fx) * (1 - fy) +
    gap(i + 1, j) * fx * (1 - fy) +
    gap(i, j + 1) * (1 - fx) * fy +
    gap(i + 1, j + 1) * fx * fy;
  return smooth(Math.min(toEdge, toGap) / FEATHER_CELLS);
}

/**
 * The heatmap's pixels, RGBA, `scale` pixels per cell, rows top-down.
 *
 * With `antialias`, pixels on a band edge average four samples so the edge
 * blends; the rest, where a single sample gives the same colour, use one.
 * Without, one sample per pixel, for a quick preview.
 *
 * This runs over a million samples per drawing, so it reads from flat number
 * arrays and creates nothing in its loops. Each sample matches `bandOf`,
 * `opacityOf` and `featherAt`.
 */
export function renderPixels(
  cols: number,
  rows: number,
  scores: (number | null)[],
  breaks: number[],
  scale: number,
  antialias = true,
): Uint8ClampedArray<ArrayBuffer> {
  const width = cols * scale;
  const height = rows * scale;
  const cells = cols * rows;
  // NaN marks cells without a value.
  const values = new Float64Array(cells);
  for (let k = 0; k < cells; k++) values[k] = scores[k] ?? NaN;
  const gaps = Float64Array.from(gapDistances(cols, rows, scores));
  const bands = BAND_COLOURS.length;
  const edge = breaks[breaks.length - 1];
  const pixels = new Uint8ClampedArray(width * height * 4);

  // A sample's result, kept in variables so taking one creates nothing.
  let sampleBand = -1;
  let sampleAlpha = 0;

  const gapAt = (i: number, j: number) =>
    gaps[(j < 0 ? 0 : j >= rows ? rows - 1 : j) * cols + (i < 0 ? 0 : i >= cols ? cols - 1 : i)];

  /** Samples the point (x, y) in canvas pixels; band -1 where there is no value. */
  const sample = (x: number, y: number) => {
    // Canvas rows run top-down, the grid runs south to north.
    const gx = x / scale - 0.5;
    const gy = rows - y / scale - 0.5;
    sampleBand = -1;
    sampleAlpha = 0;
    // Its own cell must have a value; neighbours without one are left out of the blend.
    const ci = Math.round(gx);
    const cj = Math.round(gy);
    if (ci < 0 || cj < 0 || ci >= cols || cj >= rows) return;
    const own = values[cj * cols + ci];
    if (own !== own) return;
    const i = Math.floor(gx);
    const j = Math.floor(gy);
    const fx = gx - i;
    const fy = gy - j;
    const inI0 = i >= 0 && i < cols;
    const inI1 = i + 1 < cols;
    const inJ0 = j >= 0 && j < rows;
    const inJ1 = j + 1 < rows;
    let sum = 0;
    let weight = 0;
    let w: number;
    let v: number;
    if (inI0 && inJ0 && (v = values[j * cols + i]) === v) {
      w = (1 - fx) * (1 - fy);
      sum += v * w;
      weight += w;
    }
    if (inI1 && inJ0 && (v = values[j * cols + i + 1]) === v) {
      w = fx * (1 - fy);
      sum += v * w;
      weight += w;
    }
    if (inI0 && inJ1 && (v = values[(j + 1) * cols + i]) === v) {
      w = (1 - fx) * fy;
      sum += v * w;
      weight += w;
    }
    if (inI1 && inJ1 && (v = values[(j + 1) * cols + i + 1]) === v) {
      w = fx * fy;
      sum += v * w;
      weight += w;
    }
    const value = weight ? sum / weight : own;

    let band = 0;
    while (band < bands - 1 && value >= breaks[band + 1]) band++;

    // Past the scale's last edge, fade out (as opacityOf).
    let opacity = 1;
    if (value > edge) {
      const past = (value - edge) / (edge * FADE_SPAN);
      opacity = Math.max(MIN_OPACITY, 1 - past * (1 - MIN_OPACITY));
    }
    // Soft edges at the area's border and at gaps (as featherAt).
    const toEdge = Math.min(gx + 0.5, cols - 0.5 - gx, gy + 0.5, rows - 0.5 - gy);
    const toGap =
      gapAt(i, j) * (1 - fx) * (1 - fy) +
      gapAt(i + 1, j) * fx * (1 - fy) +
      gapAt(i, j + 1) * (1 - fx) * fy +
      gapAt(i + 1, j + 1) * fx * fy;
    sampleBand = band;
    sampleAlpha = opacity * smooth(Math.min(toEdge, toGap) / FEATHER_CELLS);
  };

  // First, one sample at each pixel's centre.
  const centreBand = new Int8Array(width * height);
  const centreAlpha = new Float32Array(width * height);
  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      sample(x + 0.5, y + 0.5);
      centreBand[y * width + x] = sampleBand;
      centreAlpha[y * width + x] = sampleAlpha;
    }
  }

  for (let y = 0; y < height; y++) {
    for (let x = 0; x < width; x++) {
      const k = y * width + x;
      const band = centreBand[k];
      // A band edge (or the edge of the data) runs through or next to this
      // pixel if a neighbour's band differs: only then is more sampling needed.
      const onEdge =
        antialias &&
        ((x > 0 && centreBand[k - 1] !== band) ||
          (x < width - 1 && centreBand[k + 1] !== band) ||
          (y > 0 && centreBand[k - width] !== band) ||
          (y < height - 1 && centreBand[k + width] !== band));
      const p = k * 4;
      if (!onEdge) {
        if (band < 0) continue;
        const colour = BAND_RGB[band];
        pixels[p] = colour[0];
        pixels[p + 1] = colour[1];
        pixels[p + 2] = colour[2];
        pixels[p + 3] = Math.round(255 * centreAlpha[k]);
        continue;
      }
      // Antialiasing: average four samples, weighted by opacity so a
      // transparent sample adds no colour.
      let r = 0;
      let g = 0;
      let b = 0;
      let a = 0;
      for (let s = 0; s < SUBSAMPLES.length; s++) {
        sample(x + SUBSAMPLES[s][0], y + SUBSAMPLES[s][1]);
        if (sampleBand < 0) continue;
        const colour = BAND_RGB[sampleBand];
        r += colour[0] * sampleAlpha;
        g += colour[1] * sampleAlpha;
        b += colour[2] * sampleAlpha;
        a += sampleAlpha;
      }
      if (a === 0) continue;
      pixels[p] = r / a;
      pixels[p + 1] = g / a;
      pixels[p + 2] = b / a;
      pixels[p + 3] = Math.round((255 * a) / SUBSAMPLES.length);
    }
  }
  return pixels;
}

/** Pixels per cell for previews while a heatmap is still loading. */
const PREVIEW_PIXELS_PER_CELL = 8;

/**
 * The heatmap as an image. A `preview`, drawn while cells are still arriving,
 * is coarser and not antialiased, so it takes a few milliseconds.
 */
export function heatImage(
  grid: Grid,
  scores: (number | null)[],
  preview = false,
): HeatImage | null {
  const known = scores.filter((v): v is number => v !== null).sort((a, b) => a - b);
  if (!known.length) return null;
  const breaks = bandBreaks(known);

  const { cols, rows } = grid;
  const scale = preview ? PREVIEW_PIXELS_PER_CELL : pixelsPerCell(cols, rows);
  const canvas = document.createElement("canvas");
  canvas.width = cols * scale;
  canvas.height = rows * scale;
  canvas
    .getContext("2d")!
    .putImageData(
      new ImageData(
        renderPixels(cols, rows, scores, breaks, scale, !preview),
        canvas.width,
        canvas.height,
      ),
      0,
      0,
    );

  let best: HeatImage["best"] = null;
  scores.forEach((value, index) => {
    if (value !== null && (!best || value < best.seconds)) {
      best = { ...grid.points[index], seconds: value };
    }
  });

  return {
    url: canvas.toDataURL(),
    bounds: [
      [grid.south, grid.west],
      [grid.south + rows * grid.latStep, grid.west + cols * grid.lonStep],
    ],
    breaks,
    best,
  };
}
