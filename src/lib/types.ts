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
}

export type Line = [number, number][];

export type Period = "week" | "month" | "year";

export interface Visits {
  count: number;
  per: Period;
}

export type Mode = "car" | "bike" | "foot";

export type View = "single" | "compare";

export interface Commute {
  durationS: number;
  distanceM: number;
  snapM: number;
}

/** Times from one start, by destination id. Missing means not known yet. */
export type Times = Record<string, Commute | null | undefined>;
