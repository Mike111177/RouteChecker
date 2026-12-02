// Dark enough for white numbers on the pins and to stand out from the map.
const palette = [
  "#1d5fd1", // blue
  "#c2410c", // orange
  "#15803d", // green
  "#7e22ce", // purple
  "#be185d", // pink
  "#0e7490", // teal
  "#854d0e", // brown
  "#475569", // grey
];

export const routeColor = (index: number) => palette[index % palette.length];

/** The least used colour, so colours only repeat once all are taken. */
export function nextColor(used: number[]): number {
  const counts = palette.map((_, i) => used.filter((u) => u === i).length);
  return counts.indexOf(Math.min(...counts));
}
