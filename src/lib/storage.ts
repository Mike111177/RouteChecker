// Saves the user's locations to the app data folder with tauri-plugin-store
import { load } from "@tauri-apps/plugin-store";
import type { Destination, Mode, Place, Start, View } from "./types";

export interface Saved {
  starts: Start[];
  activeStartId: string | null;
  destinations: Destination[];
  mode: Mode;
  view: View;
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
    mode: (await s.get<Mode>("mode")) ?? "car",
    view: (await s.get<View>("view")) ?? "single",
  };
}

export async function save(data: Saved) {
  const s = await store();
  await s.set("starts", data.starts);
  await s.set("activeStartId", data.activeStartId);
  await s.set("destinations", data.destinations);
  await s.set("mode", data.mode);
  await s.set("view", data.view);
  // Superseded by "starts", which now holds it.
  await s.delete("origin");
}
