// Exports all of the user's locations to a JSON file, and reads them back.
import type { Destination, Period, Start } from "./types";

/** Marks a file as a RouteChecker export, and its format version. */
const KIND = "routechecker-locations";
const FORMAT = 1;

export interface Locations {
  starts: Start[];
  activeStartId: string | null;
  destinations: Destination[];
}

export function toJson(locations: Locations): string {
  return (
    JSON.stringify(
      {
        kind: KIND,
        format: FORMAT,
        exportedAt: new Date().toISOString(),
        starts: locations.starts,
        activeStartId: locations.activeStartId,
        destinations: locations.destinations,
      },
      null,
      2,
    ) + "\n"
  );
}

/** Thrown for a file that cannot be imported; the message is shown to the user. */
export class ImportError extends Error {}

const PERIODS: Period[] = ["week", "month", "year"];
const isObject = (v: unknown): v is Record<string, unknown> =>
  typeof v === "object" && v !== null && !Array.isArray(v);
const text = (v: unknown, max = 300) => (typeof v === "string" ? v.slice(0, max) : "");
const optionalText = (v: unknown) => (typeof v === "string" && v.trim() ? v.slice(0, 60) : undefined);

function coordinates(item: Record<string, unknown>, what: string) {
  const { lat, lon } = item;
  if (
    typeof lat !== "number" ||
    typeof lon !== "number" ||
    !(lat >= -90 && lat <= 90) ||
    !(lon >= -180 && lon <= 180)
  ) {
    throw new ImportError(`${what} has missing or invalid coordinates.`);
  }
  return { lat, lon };
}

/**
 * Checks and cleans an exported file. Anything not understood is dropped
 * rather than trusted; missing ids are made up, and duplicates replaced.
 */
export function parseLocations(json: string): Locations {
  let data: unknown;
  try {
    data = JSON.parse(json);
  } catch {
    throw new ImportError("This file isn't valid JSON.");
  }
  if (!isObject(data) || data.kind !== KIND) {
    throw new ImportError("This isn't a RouteChecker locations file.");
  }
  if (typeof data.format !== "number" || data.format > FORMAT) {
    throw new ImportError(
      "This file comes from a newer version of RouteChecker. Update the app to import it.",
    );
  }
  if (!Array.isArray(data.starts) || !Array.isArray(data.destinations)) {
    throw new ImportError("This file has no starts or places.");
  }

  const ids = new Set<string>();
  const uniqueId = (v: unknown) => {
    const id = typeof v === "string" && v && !ids.has(v) ? v : crypto.randomUUID();
    ids.add(id);
    return id;
  };

  const starts: Start[] = data.starts.map((item, i) => {
    if (!isObject(item)) throw new ImportError(`Start ${i + 1} is not readable.`);
    const name = text(item.name) || `Start ${i + 1}`;
    return {
      id: uniqueId(item.id),
      name,
      address: text(item.address),
      ...coordinates(item, `Start "${name}"`),
      nickname: optionalText(item.nickname),
    };
  });

  const destinations: Destination[] = data.destinations.map((item, i) => {
    if (!isObject(item)) throw new ImportError(`Place ${i + 1} is not readable.`);
    const name = text(item.name) || `Place ${i + 1}`;
    const place: Destination = {
      id: uniqueId(item.id),
      name,
      address: text(item.address),
      ...coordinates(item, `Place "${name}"`),
      nickname: optionalText(item.nickname),
      color: Number.isInteger(item.color) && (item.color as number) >= 0 ? (item.color as number) : i,
    };
    const visits = item.visits;
    if (
      isObject(visits) &&
      Number.isInteger(visits.count) &&
      (visits.count as number) > 0 &&
      PERIODS.includes(visits.per as Period)
    ) {
      place.visits = { count: Math.min(visits.count as number, 99), per: visits.per as Period };
    }
    const departure = item.departure;
    if (
      isObject(departure) &&
      Number.isInteger(departure.day) &&
      (departure.day as number) >= 0 &&
      (departure.day as number) <= 6 &&
      typeof departure.time === "string" &&
      /^([01]\d|2[0-3]):[0-5]\d$/.test(departure.time)
    ) {
      place.departure = { day: departure.day as number, time: departure.time };
    }
    return place;
  });

  const activeStartId =
    typeof data.activeStartId === "string" && starts.some((s) => s.id === data.activeStartId)
      ? data.activeStartId
      : (starts[0]?.id ?? null);
  return { starts, activeStartId, destinations };
}

const plural = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;

/** "3 starts and 6 places" */
export const describe = (l: { starts: unknown[]; destinations: unknown[] }) =>
  `${plural(l.starts.length, "start")} and ${plural(l.destinations.length, "place")}`;
