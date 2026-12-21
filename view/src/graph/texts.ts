import type { LayoutRan } from "./engine-run.js";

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
  /** With `positionOf`: how many nodes' points are in another kind of coordinate system than the one drawn. */
  elsewhere(count: number): string;
  /** With `positionOf`: the layout can't hold located nodes still, so classic lays out the others. */
  locatedLayout(layout: string): string;
  /** The `meter`'s line: how the layout ran. */
  meter(run: LayoutRan): string;
  /** A leg of the path between selected nodes, found in the loaded graph: its hops and its ends' captions. */
  pathHops(hops: number, from: string, to: string): string;
  /** A leg with no path in the loaded graph. */
  pathNotLoaded(from: string, to: string): string;
  /** A leg the database, asked through `onFindPath`, has no path for either. */
  pathNotConnected(from: string, to: string): string;
  /** A leg after the database answered: its hops there (the loaded graph's now), and in the loaded graph before (null: none). */
  pathDatabase(hops: number, loaded: number | null): string;
  /** The path's nodes, for the screen reader, by caption in order. */
  pathNodes(captions: string[]): string;
  /** The button that asks the database (`onFindPath`). */
  pathFind: string;
  /** While the database is asked. */
  pathPending: string;
  /** The database could not be asked: the app's error message. */
  pathFailed(message: string): string;
  /** The badge on the first selected node. */
  pathStart: string;
  /** The badge on a later selected node: its leg's hops. */
  pathBadge(hops: number): string;
  /** The badge on a selected node its leg does not reach. */
  pathNone: string;
  /** Unused since 0.4.1, which draws the path in 3D too: kept so an app's notes still type-check, and goes in 0.5.0. */
  pathIn3d: string;
  /** With `highlightIndex`: the centred match's caption, its place and the number of matches, for the screen reader. */
  highlightMatch(caption: string, at: number, of: number): string;
  /** `PresetPicker`'s visible label. */
  presetLabel: string;
  /** `PresetPicker`'s name for a preset, by its key in `PRESETS` or in the app's `presets`. */
  presetName(name: string): string;
  /** `NodePopover`'s actions, each shown with its handler: `onExpand`. */
  popoverExpand: string;
  /** `onFocusNode`: the node and its neighbours only. */
  popoverFocusNode: string;
  /** `onPin`, on a node not pinned. */
  popoverPin: string;
  /** `onUnpin`, on a pinned node. */
  popoverUnpin: string;
  /** `onOpenProperties`. */
  popoverProperties: string;
  /** `onRemove`: out of the view, not the database (GraphMenu's Delete is that). */
  popoverRemove: string;
}

/** The kit's presets by their names on screen; an app's own keep their keys. */
const PRESET_NAMES: Record<string, string> = {
  kosmeo: "kosmeo",
  neutral: "Neutral",
  "high-contrast": "High contrast",
  "colour-blind": "Colour-blind",
  print: "Print",
};

/** The legend's and the chips' name for nodes without a category. */
export const OTHER_LABEL = "Other";

const layoutFallback = (preset: string, error: string, ran: "classic" | "circular"): string =>
  `Shown ${ran === "classic" ? "with classic" : "on a circle"} instead of ${preset}: ${error.replace(/\.$/, "")}.`;

const hopsText = (hops: number) => `${hops} ${hops === 1 ? "hop" : "hops"}`;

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
  elsewhere: (count) =>
    count === 1
      ? "1 node is in another coordinate system, so the layout places it."
      : `${count} nodes are in another coordinate system, so the layout places them.`,
  locatedLayout: (layout) => `${layout} can't hold located nodes still: showing the others with classic.`,
  meter: ({ preset, device, ms, cut }) =>
    [preset, device.toUpperCase(), ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`, ...(cut ? ["stopped early"] : [])].join(" · "),
  pathHops: (hops, from, to) => `${hopsText(hops)} from ${from} to ${to}`,
  pathNotLoaded: (from, to) => `${from} and ${to} are not connected in the loaded graph`,
  pathNotConnected: (from, to) => `${from} and ${to} are not connected`,
  pathDatabase: (hops, loaded) =>
    loaded === hops ? `${hopsText(hops)}, also in the database` : `${hopsText(hops)} in the database, ${loaded === null ? "none" : loaded} in the loaded graph`,
  pathNodes: (captions) => `Path: ${captions.join(", ")}.`,
  pathFind: "Find in the database",
  pathPending: "Asking the database…",
  pathFailed: (message) => `The database could not be asked: ${message.replace(/\.$/, "")}.`,
  pathStart: "start",
  pathBadge: (hops) => hopsText(hops),
  pathNone: "no path",
  pathIn3d: "The path shows in the 2D view.",
  highlightMatch: (caption, at, of) => `${caption}, ${at} of ${of}`,
  presetLabel: "Colours",
  presetName: (name) => (Object.hasOwn(PRESET_NAMES, name) ? PRESET_NAMES[name] : name),
  popoverExpand: "Expand neighbours",
  popoverFocusNode: "Show neighbours only",
  popoverPin: "Pin",
  popoverUnpin: "Unpin",
  popoverProperties: "Properties",
  popoverRemove: "Remove from view",
};

/** `VIEW_NOTES` with an app's own texts over it: each one left out, or given as undefined, keeps its default. */
export function viewNotes(notes: Partial<ViewNotes> | undefined): ViewNotes {
  return { ...VIEW_NOTES, ...Object.fromEntries(Object.entries(notes ?? {}).filter(([, text]) => text !== undefined)) };
}
