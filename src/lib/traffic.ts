// Typical traffic from TomTom, for driving times from the user's starts.

export interface Traffic {
  /** What the times are cached under: "08:00" for a Tuesday, "6-10:00" for other days */
  time: string;
  /** The next such departure, in local time without an offset */
  departAt: string;
}

/** When the user usually leaves for a place. */
export interface Departure {
  /** 0 is Sunday, as in Date.getDay() */
  day: number;
  /** "08:00" */
  time: string;
}

export interface TomTomStatus {
  hasKey: boolean;
  usedThisMonth: number;
  limit: number;
  freeAllowance: number;
}

/** Tuesday: a typical working day, and the day used when none is chosen. */
export const DEFAULT_DAY = 2;

export const DAYS = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
const DAY_NAMES = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];

const pad = (n: number) => String(n).padStart(2, "0");

/**
 * The next such weekday at the given time, always in the future, since
 * TomTom predicts future departures from its traffic history. Without an
 * offset, TomTom reads it as the start's local time.
 */
export function nextWeekdayAt(day: number, time: string, now = new Date()): string {
  const date = new Date(now);
  const days = (day - date.getDay() + 7) % 7 || 7;
  date.setDate(date.getDate() + days);
  return `${date.getFullYear()}-${pad(date.getMonth() + 1)}-${pad(date.getDate())}T${time}:00`;
}

export const nextTuesdayAt = (time: string, now = new Date()) =>
  nextWeekdayAt(DEFAULT_DAY, time, now);

/** The cache label. Tuesdays keep the plain time, as before days could be chosen. */
export const departureLabel = ({ day, time }: Departure) =>
  day === DEFAULT_DAY ? time : `${day}-${time}`;

export const trafficFor = (departure: Departure | null): Traffic | null =>
  departure && {
    time: departureLabel(departure),
    departAt: nextWeekdayAt(departure.day, departure.time),
  };

/** "8:00 AM" style, in the user's own clock format. */
export function formatTime(time: string): string {
  const [h, m] = time.split(":").map(Number);
  return new Date(2000, 0, 1, h, m).toLocaleTimeString([], { hour: "numeric", minute: "2-digit" });
}

/** "Tue 8:00 AM", or "Tuesday 8:00 AM" in full. */
export const formatDeparture = ({ day, time }: Departure, full = false) =>
  `${(full ? DAY_NAMES : DAYS)[day]} ${formatTime(time)}`;
