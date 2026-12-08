/**
 * The texts of a graph view's own notes. An app passes its own in a view's `notes`; each one it leaves out keeps the
 * default below.
 */
export interface ViewNotes {
  /** No graph given yet (`nodes` null or absent). */
  empty: string;
  /** A graph with no nodes. */
  noGraph: string;
  /** Over a large graph while its layout runs hidden. */
  layout: string;
  /** The view is on the page but its container gives it no height, so its layout waits. */
  noSize: string;
  /** This browser has WebGL turned off. */
  noWebgl: string;
  /** The 2D renderer did not load; the error follows in parentheses. */
  loadFailed: string;
  /** The 3D renderer did not load. */
  load3dFailed: string;
  /** The title over an error note, such as a 3D layout kosmeo refused. */
  errorTitle: string;
  /** kosmeo refused a layout: the preset, kosmeo's reason, and what drew the graph instead. */
  layoutFallback(preset: string, error: string, ran: "classic" | "circular"): string;
  /** kosmeo refused a 3D layout and classic drew the graph. */
  fallback3d(name: string, failure: { error: string; code?: string }): string;
  /** kosmeo refused classic in 3D too: its reason. */
  layout3dFailed(error: string): string;
}

/** The legend's and the chips' name for nodes without a category. */
export const OTHER_LABEL = "Other";

const layoutFallback = (preset: string, error: string, ran: "classic" | "circular"): string =>
  `Shown ${ran === "classic" ? "with classic" : "on a circle"} instead of ${preset}: ${error.replace(/\.$/, "")}.`;

/** The views' own notes, as a view without `notes` shows them. */
export const VIEW_NOTES: ViewNotes = {
  empty: "Nothing to show yet.",
  noGraph: "No nodes or relationships to draw.",
  layout: "Laying out the graph…",
  noSize: "The view has no size: give its container a height.",
  noWebgl: "The graph view needs WebGL, which this browser has turned off.",
  loadFailed: "The graph view did not load. Reload the page to try again.",
  load3dFailed: "The 3D view did not load. Reload the page to try again.",
  errorTitle: "The view failed.",
  layoutFallback,
  // A layout without a 3D form yet says so; any other refusal (a graph too large, say) gives kosmeo's reason
  fallback3d: (name, failure) =>
    failure.code === "Unsupported" || failure.code === "NotImplemented"
      ? `${name} in 3D isn't built yet: showing it with classic.`
      : layoutFallback(name, failure.error, "classic"),
  layout3dFailed: (error) => `The 3D layout failed: ${error.replace(/\.$/, "")}.`,
};

/** `VIEW_NOTES` with an app's own texts over it: each one left out, or given as undefined, keeps its default. */
export function viewNotes(notes: Partial<ViewNotes> | undefined): ViewNotes {
  return { ...VIEW_NOTES, ...Object.fromEntries(Object.entries(notes ?? {}).filter(([, text]) => text !== undefined)) };
}
