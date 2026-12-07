export type Mode = "light" | "dark";

/** A node's outline: print tells categories apart by shape as well as shade. */
export type NodeShape = "circle" | "square" | "triangle" | "diamond";

/** What the canvases draw with, on one side of a preset (grafeo-ui's `Palette`). */
export interface Palette {
  /** The 8 category colours, in slot order. */
  data: string[];
  /** The colour of the "Other" category. */
  other: string;
  background: string;
  surface: string;
  edge: string;
  label: string;
  selection: string;
  /** Lit relationships and the keyboard cursor's node ring. */
  highlight: string;
  /** The match colour; missing falls back to `highlight`. */
  spark?: string;
  /** The stronger edge tone (4.5:1 on the stage); missing falls back to `edge`. */
  strongEdge?: string;
}

/** One side of a preset: what the canvases draw with, and the colour tokens the kit's DOM reads. */
export interface PresetSide extends Palette {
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

/** One side of a custom preset: any palette field and any colour token; whatever it leaves out comes from kosmeo. */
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
