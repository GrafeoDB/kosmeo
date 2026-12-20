// A layout's name in 3D. kosmeo's 3D names are its 2D layouts in three dimensions under another name: "cone" is
// "tree" in 3D. The views take the 2D name in every dimension; these give the 3D one to show, and the 2D one for a
// 3D name an app or a URL still uses.
// shortcut: a copy of kosmeo's presetNames(), so a name shows before the engine loads; tests/unit/names-3d.test.ts
// fails when kosmeo's list changes. Read kosmeo's at startup if the copy ever gets in the way.

/** kosmeo's presets in its order, each with its 3D name (null where it keeps its name in 3D), as presetNames() gives them. */
export const PRESET_NAMES = [
  { name: "classic", name3d: null },
  { name: "kosmeo", name3d: null },
  { name: "stress", name3d: null },
  { name: "multilevel", name3d: null },
  { name: "springs", name3d: null },
  { name: "focus", name3d: "orbit" },
  { name: "layered", name3d: "stack" },
  { name: "tree", name3d: "cone" },
  { name: "radial", name3d: "onion" },
  { name: "balloon", name3d: "bubble" },
  { name: "grouped", name3d: "islands" },
  { name: "circle", name3d: "ball" },
] as const satisfies readonly { name: string; name3d: string | null }[];

/** One of kosmeo's standard layouts, by its 2D name. */
export type PresetName = (typeof PRESET_NAMES)[number]["name"];

const THREE_D: Readonly<Record<string, string>> = Object.fromEntries(PRESET_NAMES.flatMap((p) => (p.name3d ? [[p.name, p.name3d]] : [])));
const TWO_D: Readonly<Record<string, string>> = Object.fromEntries(Object.entries(THREE_D).map(([two, three]) => [three, two]));

/** The layout's 3D name ("cone" for "tree"), or the name itself where kosmeo has no other. */
export function threeDName(layout: string): string {
  return THREE_D[layout] ?? layout;
}

/** The layout's 2D name ("tree" for "cone"), or the name itself for a 2D name. */
export function twoDName(layout: string): string {
  return TWO_D[layout] ?? layout;
}

/** The 3D names with their 2D ones, for a test or a list. */
export const THREE_D_NAMES: Readonly<Record<string, string>> = THREE_D;

/** The presets that take `hide`: kosmeo's force presets. The others place by structure and refuse it; an app greys its own 2.5D control with this. */
export const HIDE_PRESETS: ReadonlySet<string> = new Set<PresetName>(["kosmeo", "classic", "multilevel", "stress", "springs"]);

/**
 * The layouts that lay out the nodes without a location around the located ones, holding those still (kosmeo's
 * `previous` and `pinned`, from kosmeo 0.4.1 on stress and 2D multilevel), and the dimensions they do it in. Any other
 * layout draws a located graph with classic, and `notes.locatedLayout` says so.
 */
export const LOCATED_LAYOUTS: Record<string, readonly ("2d" | "3d")[]> = {
  classic: ["2d", "3d"],
  multilevel: ["2d", "3d"],
  stress: ["2d", "3d"],
};

/** The layout a located graph is drawn with in `dimension`: `layout` (by its 2D or 3D name) where it holds located nodes, else classic. */
export function locatedLayout(layout: string, dimension: "2d" | "3d"): string {
  return LOCATED_LAYOUTS[twoDName(layout)]?.includes(dimension) ? layout : "classic";
}

/** `hide` as the views send it: null for a kosmeo preset that refuses it (by its 2D or 3D name), else kept. */
export function hideFor<T>(layout: string, hide: T | null): T | null {
  const name = twoDName(layout);
  return PRESET_NAMES.some((p) => p.name === name) && !HIDE_PRESETS.has(name) ? null : hide;
}
