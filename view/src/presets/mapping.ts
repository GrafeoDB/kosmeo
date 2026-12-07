import type { Palette } from "./types.js";

/** The design token each palette field is drawn from (`data` is `data-1` to `data-8`). `other` and `edge` share `input`. */
export const PALETTE_TOKENS: Record<Exclude<keyof Palette, "data">, string> = {
  other: "input",
  background: "background",
  surface: "surface",
  edge: "input",
  label: "muted-foreground",
  selection: "foreground",
  highlight: "link",
  spark: "spark",
  strongEdge: "edge-strong",
};

export const DATA_SLOTS = 8;
export const dataToken = (slot: number) => `data-${slot + 1}`;
