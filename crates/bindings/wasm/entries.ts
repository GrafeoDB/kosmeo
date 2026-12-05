// `kosmeo/entries`: the engine entry of the package that draws each layout, by its 2D or 3D name, so a caller can
// import only what a preset needs (`kosmeo/${entryOf(preset)}`). No WebAssembly: the package ships it as entries.js,
// this file with its types stripped, beside entries.d.ts. `kosmeo/energy` also draws the force presets, and `kosmeo`
// draws every one. kosmeo-wasm's tests check it against the Rust presets.
type Entry = "energy" | "force" | "layered";

const ENTRIES: Record<string, Entry> = {
  classic: "force",
  multilevel: "force",
  kosmeo: "energy",
  stress: "energy",
  springs: "energy",
  focus: "energy",
  orbit: "energy",
  grouped: "energy",
  islands: "energy",
  layered: "layered",
  stack: "layered",
  tree: "layered",
  cone: "layered",
  radial: "layered",
  onion: "layered",
  balloon: "layered",
  bubble: "layered",
  circle: "layered",
  ball: "layered",
};

/** The engine entry that draws a layout: "energy", "force" or "layered". Throws an UnknownPreset KosmeoError for another name. */
export function entryOf(name: string): Entry {
  if (Object.hasOwn(ENTRIES, name)) return ENTRIES[name];
  throw Object.assign(new Error(`unknown preset ${name}`), { name: "KosmeoError", code: "UnknownPreset", detail: { name } });
}
