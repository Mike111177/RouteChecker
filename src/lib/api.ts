// Typed wrappers around the Rust commands in src-tauri/src/commands.rs
import { invoke } from "@tauri-apps/api/core";
import type { Commute, Line, Mode, Place } from "./types";

type Point = { lat: number; lon: number };
const point = ({ lat, lon }: Point): Point => ({ lat, lon });

export const searchPlaces = (query: string) =>
  invoke<Place[]>("search_places", { query });

export const reverseGeocode = (lat: number, lon: number) =>
  invoke<Place | null>("reverse_geocode", { lat, lon });

/**
 * Times from every origin to every destination: one row per origin.
 * A new call on a channel replaces that channel's calls still waiting their turn.
 */
export const commuteMatrix = (
  origins: Point[],
  destinations: Point[],
  mode: Mode,
  channel: "list" | "heatmap",
) =>
  invoke<(Commute | null)[][]>("commute_matrix", {
    origins: origins.map(point),
    destinations: destinations.map(point),
    mode,
    channel,
  });

/** How many travel times are cached on disk. */
export const cacheSize = () => invoke<number>("cache_size");

/** Deletes every cached travel time. */
export const clearCache = () => invoke<void>("clear_cache");

export const routeGeometry = (from: Point, to: Point, mode: Mode) =>
  invoke<Line>("route_geometry", {
    from: point(from),
    to: point(to),
    mode,
  });
