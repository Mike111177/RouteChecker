// The compare table as a CSV file, for spreadsheets.
import { save } from "@tauri-apps/plugin-dialog";
import { writeTextFile } from "@tauri-apps/plugin-fs";
import { labelOf, letterOf, type Units } from "./format";
import type { Score } from "./score";
import type { Destination, Mode, Start, Times } from "./types";

type Cell = string | number | null;

/**
 * Quotes a field when needed. Text that a spreadsheet would run as a formula
 * (starting with = + - or @) gets a leading apostrophe; numbers never do.
 */
function field(value: Cell): string {
  if (value === null) return "";
  if (typeof value === "number") return String(value);
  const safe = /^[=+\-@\t\r]/.test(value) ? `'${value}` : value;
  return /[",\r\n]/.test(safe) ? `"${safe.replaceAll('"', '""')}"` : safe;
}

export function toCsv(rows: Cell[][]): string {
  // The byte order mark makes Excel read the file as UTF-8.
  return "﻿" + rows.map((row) => row.map(field).join(",")).join("\r\n") + "\r\n";
}

const minutes = (seconds: number) => Math.round((seconds / 60) * 10) / 10;

const modeNames: Record<Mode, string> = { car: "driving", bike: "cycling", foot: "walking" };

export function compareRows(
  starts: Start[],
  destinations: Destination[],
  timesFor: (start: Start) => Times,
  scores: Record<string, Score>,
  mode: Mode,
  units: Units,
): Cell[][] {
  const perUnit = units === "mi" ? 1609.344 : 1000;
  const header: Cell[] = [
    "Start",
    "Letter",
    "Address",
    "Latitude",
    "Longitude",
    "Mode",
    "Weekly travel (min)",
    "Places counted",
    "Places with no route",
  ];
  for (const d of destinations) {
    const often = d.visits?.count ? `${d.visits.count}x per ${d.visits.per}` : "not counted";
    header.push(`${labelOf(d)} (${often}): one way (min)`, `${labelOf(d)}: distance (${units})`);
  }

  const rows = starts.map((start, i) => {
    const score = scores[start.id];
    const times = timesFor(start);
    const row: Cell[] = [
      labelOf(start),
      letterOf(i),
      start.address || start.name,
      start.lat,
      start.lon,
      modeNames[mode],
      score?.counted ? minutes(score.seconds) : null,
      score?.counted ?? 0,
      score?.unreachable.join("; ") ?? "",
    ];
    for (const d of destinations) {
      const commute = times[d.id];
      row.push(
        commute ? minutes(commute.durationS) : null,
        commute ? Math.round((commute.distanceM / perUnit) * 10) / 10 : null,
      );
    }
    return row;
  });
  return [header, ...rows];
}

/** Asks where to save, then writes the file. Returns the path, or null if cancelled. */
export async function saveCsv(rows: Cell[][], suggestedName: string): Promise<string | null> {
  const path = await save({
    defaultPath: suggestedName,
    filters: [{ name: "CSV", extensions: ["csv"] }],
  });
  if (!path) return null;
  await writeTextFile(path, toCsv(rows));
  return path;
}
