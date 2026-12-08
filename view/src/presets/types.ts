import type { Palette } from "../theme/types.js";

export type { Palette };

export type Mode = "light" | "dark";

/** A node's outline: print tells categories apart by shape as well as shade. */
export type NodeShape = "circle" | "square" | "triangle" | "diamond";

/** One side of a preset: what the canvases draw with, and the colour tokens the kit's DOM reads. */
export interface PresetSide extends Palette {
  /** The 8 category colours, in slot order. */
  data: [string, string, string, string, string, string, string, string];
  /** The colour tokens the kit's DOM reads as CSS custom properties, by token name (`background`, `data-1`, ...). */
  tokens: Record<string, string>;
}

/** Everything colour-related in the kit, for a light and a dark side. */
export interface ViewPreset {
  name: string;
  light: PresetSide;
  dark: PresetSide;
  /** A shape per category slot; missing draws every node as a circle. */
  shapes?: NodeShape[];
}

/**
 * One side of a custom preset: any palette field and any colour token. Whatever it leaves out comes from kosmeo's preset
 * (`spark` and `strongEdge` too), except an `other` left out, which takes the side's `edge` when it gives one.
 */
export type CustomSide = Partial<Palette> & { tokens?: Record<string, string> };

/**
 * An app's own preset (grafeo-ui's Grafeo preset, say): each name it leaves out, on either side, comes from kosmeo.
 * That holds for the tokens too, and the kit sets them on its own root: a token the preset leaves out shows kosmeo's
 * value inside the kit even where the app's global CSS sets that name. Give every token the kit's DOM should take from
 * the app.
 */
export interface CustomPreset {
  name?: string;
  light?: CustomSide;
  dark?: CustomSide;
  shapes?: NodeShape[];
}
