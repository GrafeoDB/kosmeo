export type Theme = "light" | "dark";

export interface Palette {
  /** The 8 data colours, in slot order. */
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
  /** The home page's match colour, for GraphView's `litTone="spark"`; missing falls back to `highlight`. */
  spark?: string;
  /** The stronger edge tone (`--gu-edge-strong`, 4.5:1 on the stage), for GraphView's `edgeTone`; missing falls back to `edge`. */
  strongEdge?: string;
}
