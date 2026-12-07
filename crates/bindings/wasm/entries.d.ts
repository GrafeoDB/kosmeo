/** Every preset and 3D name, as `Options.preset` takes them. */
export type PresetName =
  | "classic" | "multilevel" | "kosmeo" | "stress" | "springs" | "focus" | "orbit" | "grouped" | "islands"
  | "layered" | "stack" | "tree" | "cone" | "radial" | "onion" | "balloon" | "bubble" | "circle" | "ball";

/**
 * The engine entry of the package that draws a layout, by its 2D or 3D name: `kosmeo/energy`, `kosmeo/force` or
 * `kosmeo/layered` (or `kosmeo`, every engine). `kosmeo/energy` also draws the force presets.
 * Throws a KosmeoError with code "UnknownPreset" for another name.
 */
export function entryOf(name: string): "energy" | "force" | "layered";
