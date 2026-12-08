import { colourBlind } from "./colour-blind.js";
import { highContrast } from "./high-contrast.js";
import { kosmeo } from "./kosmeo.js";
import { neutral } from "./neutral.js";
import { print } from "./print.js";
import type { ViewPreset } from "./types.js";

export { cssVariables, resolvePreset } from "./resolve.js";
export type { CustomPreset, CustomSide, Mode, NodeShape, Palette, PresetSide, ViewPreset } from "./types.js";

/** The kit's presets by name; `kosmeo` is the default. */
export const PRESETS = { kosmeo, neutral, "high-contrast": highContrast, "colour-blind": colourBlind, print } satisfies Record<string, ViewPreset>;
