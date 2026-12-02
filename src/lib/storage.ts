// Saves the user's locations to the app data folder with tauri-plugin-store
import { load } from "@tauri-apps/plugin-store";
import type { Destination, Place, Start } from "./types";

export interface Saved {
  starts: Start[];
  activeStartId: string | null;
  destinations: Destination[];
}

const store = () => load("locations.json", { defaults: {}, autoSave: 200 });

export async function loadSaved(): Promise<Saved> {
  const s = await store();
  let starts = await s.get<Start[]>("starts");
  if (!starts) {
    // Versions before several starts kept a single "origin".
    const origin = await s.get<Place | null>("origin");
    starts = origin ? [{ ...origin, id: crypto.randomUUID() }] : [];
  }
  return {
    starts,
    activeStartId: (await s.get<string | null>("activeStartId")) ?? starts[0]?.id ?? null,
    destinations: (await s.get<Destination[]>("destinations")) ?? [],
  };
}

export async function save(data: Saved) {
  const s = await store();
  await s.set("starts", data.starts);
  await s.set("activeStartId", data.activeStartId);
  await s.set("destinations", data.destinations);
  // Settings from earlier versions: "origin" is now in "starts", the app only
  // drives now, and the routes and table have their own switches.
  for (const old of ["origin", "mode", "view"]) await s.delete(old);
}
