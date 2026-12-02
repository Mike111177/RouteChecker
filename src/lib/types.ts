export interface Place {
  name: string;
  address: string;
  lat: number;
  lon: number;
}

/** A place the user might live or start from. */
export interface Start extends Place {
  id: string;
  nickname?: string;
}

/** A place the user travels to. */
export interface Destination extends Place {
  id: string;
  nickname?: string;
  /** How often the user goes there. Unset means it is left out of the score. */
  visits?: Visits;
  /** Index into the palette in colors.ts */
  color: number;
  /** When the user usually leaves for it, for traffic. Unset uses the default. */
  departure?: { day: number; time: string };
}

export type Line = [number, number][];

export type Period = "week" | "month" | "year";

export interface Visits {
  count: number;
  per: Period;
}

export type Mode = "car" | "bike" | "foot";


export interface Commute {
  durationS: number;
  distanceM: number;
  snapM: number;
  /** For times with traffic (from TomTom): the same route's time without it. */
  noTrafficS?: number;
}

/** Times from one start, by destination id. Missing means not known yet. */
export type Times = Record<string, Commute | null | undefined>;
