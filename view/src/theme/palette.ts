// The views' default colours: the data colours (8 slots in fixed order), Other and the graph colours of each theme.
// Held by hand; an app passes its own through ThemeProvider's `palettes`. Grafeo's are src/views/palette.ts.
import type { Palette } from "./types.js";

export const LIGHT: Palette = {
  data: ["#4263b5", "#f05f4c", "#6036aa", "#008f6d", "#8a6000", "#c66e92", "#3c802c", "#cf766f"],
  other: "#888e9a",
  background: "#f5f6f9",
  surface: "#ffffff",
  edge: "#888e9a",
  label: "#556079",
  selection: "#111726",
  highlight: "#23408e",
  spark: "#c4510f",
  strongEdge: "#6b707c",
};

export const DARK: Palette = {
  data: ["#718bd3", "#b74a00", "#9f7fd9", "#008665", "#8f6900", "#b65b81", "#3c7d2d", "#b6605a"],
  other: "#5d6881",
  background: "#0d111b",
  surface: "#121827",
  edge: "#5d6881",
  label: "#929cb3",
  selection: "#e4e8f1",
  highlight: "#93abeb",
  spark: "#e0702a",
  strongEdge: "#75819b",
};
