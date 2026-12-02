// Typed wrappers around the Rust commands in src-tauri/src/commands.rs
import { invoke } from "@tauri-apps/api/core";
import type { TomTomStatus, Traffic } from "./traffic";
import type { Commute, Line, Mode, Place } from "./types";

type Point = { lat: number; lon: number };
const point = ({ lat, lon }: Point): Point => ({ lat, lon });

export const searchPlaces = (query: string) =>
  invoke<Place[]>("search_places", { query });

export const reverseGeocode = (lat: number, lon: number) =>
  invoke<Place | null>("reverse_geocode", { lat, lon });

export interface Matrix {
  /** One row per origin */
  rows: (Commute | null)[][];
  /** Whether the times include traffic */
  traffic: boolean;
  /** Why traffic was asked for but not used */
  note: string | null;
}

/**
 * Times from every origin to every destination.
 * A new call on a channel replaces that channel's calls still waiting their turn.
 * Traffic, one departure per destination, is only used for driving on the
 * "list" channel, never the heatmap.
 */
export const commuteMatrix = (
  origins: Point[],
  destinations: Point[],
  mode: Mode,
  channel: "list" | "heatmap",
  traffic: Traffic[] | null = null,
) =>
  invoke<Matrix>("commute_matrix", {
    origins: origins.map(point),
    destinations: destinations.map(point),
    mode,
    channel,
    traffic,
  });

/** How many travel times are cached on disk. */
export const cacheSize = () => invoke<number>("cache_size");

/** Deletes every cached travel time. */
export const clearCache = () => invoke<void>("clear_cache");

export const routeGeometry = (
  from: Point,
  to: Point,
  mode: Mode,
  traffic: Traffic | null = null,
) =>
  invoke<Line>("route_geometry", {
    from: point(from),
    to: point(to),
    mode,
    traffic,
  });

/** Whether a TomTom key is saved, and this month's use of it. */
export const tomtomStatus = () => invoke<TomTomStatus>("tomtom_status");

/** Checks and saves a TomTom key; null removes it. */
export const setTomtomKey = (key: string | null) =>
  invoke<TomTomStatus>("set_tomtom_key", { key });
