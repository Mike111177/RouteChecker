import type { Period, Visits } from "./types";

export const labelOf = (p: { name: string; nickname?: string }) => p.nickname || p.name;

/** Starts are lettered so they never look like the numbered destinations. */
export const letterOf = (index: number) =>
  String.fromCharCode(65 + (index % 26)) + (index >= 26 ? Math.floor(index / 26) + 1 : "");

export const WEEKS_PER: Record<Period, number> = { week: 1, month: 52 / 12, year: 52 };

/** Travel time per week, counting each visit as there and back. */
export function weeklySeconds(oneWayS: number, visits: Visits | undefined): number {
  if (!visits || visits.count <= 0) return 0;
  return (2 * oneWayS * visits.count) / WEEKS_PER[visits.per];
}

export function formatDuration(seconds: number): string {
  const minutes = Math.max(1, Math.round(seconds / 60));
  if (minutes < 60) return `${minutes} min`;
  const rest = minutes % 60;
  const hours = Math.floor(minutes / 60);
  return rest ? `${hours} h ${rest} min` : `${hours} h`;
}

/** "1h 5m", "45m": for tight spaces. */
export function formatShort(seconds: number): string {
  return formatDuration(seconds).replace(" min", "m").replace(" h", "h");
}

/** What traffic adds: "+5m", "+1h 5m", "−2m", or "+0m" under half a minute. */
export function formatDelta(seconds: number): string {
  if (Math.abs(seconds) < 30) return "+0m";
  return (seconds < 0 ? "−" : "+") + formatShort(Math.abs(seconds));
}

export type Units = "km" | "mi";

export function formatDistance(metres: number, units: Units): string {
  const value = metres / (units === "mi" ? 1609.344 : 1000);
  return `${value.toFixed(value < 10 ? 1 : 0)} ${units}`;
}

// The few places that use miles on the road.
export const localUnits = (): Units =>
  /-(US|GB|LR|MM)$/.test(navigator.language) ? "mi" : "km";
