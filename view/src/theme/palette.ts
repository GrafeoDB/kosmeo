// The views' default colours, kosmeo's preset: the data colours (8 slots in fixed order), Other and the graph colours
// of each theme. An app passes its own through ThemeProvider's `preset`.
import { kosmeo } from "../presets/kosmeo.js";
import type { PresetSide } from "../presets/types.js";
import type { Palette } from "./types.js";

/** A preset side's palette: everything but its DOM tokens. */
export const paletteOf = (side: PresetSide): Palette => Object.fromEntries(Object.entries(side).filter(([key]) => key !== "tokens")) as unknown as Palette;

export const LIGHT: Palette = paletteOf(kosmeo.light);
export const DARK: Palette = paletteOf(kosmeo.dark);
