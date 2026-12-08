import { kosmeo } from "./kosmeo.js";
import { DATA_SLOTS, dataToken, PALETTE_TOKENS } from "./mapping.js";
import type { CustomPreset, CustomSide, Palette, PresetSide, ViewPreset } from "./types.js";

// Palette fields written back to the DOM's tokens; `other` shares `input` with `edge`, which owns it
const WRITTEN = Object.entries(PALETTE_TOKENS).filter(([field]) => field !== "other") as [keyof Omit<Palette, "data">, string][];

function resolveSide(own: CustomSide | undefined, base: PresetSide): PresetSide {
  // a copy: the caller may change what it gets, never kosmeo's own preset
  if (!own) return { ...base, data: [...base.data], tokens: { ...base.tokens } };
  const given = own.tokens ?? {};
  // each palette field: the side's own, else drawn from a token the side gives, else kosmeo's; `other` follows the
  // side's `edge` first, as `edge` owns the `input` token they share
  const field = (name: keyof Omit<Palette, "data">) => own[name] ?? (name === "other" ? own.edge : undefined) ?? given[PALETTE_TOKENS[name]] ?? base[name];
  const palette = {
    data: Array.from({ length: DATA_SLOTS }, (_, slot) => own.data?.[slot] ?? given[dataToken(slot)] ?? base.data[slot]) as PresetSide["data"],
    ...(Object.fromEntries(Object.keys(PALETTE_TOKENS).map((name) => [name, field(name as keyof Omit<Palette, "data">)])) as Omit<Palette, "data">),
  };
  // the DOM reads the same colours the canvases draw with: kosmeo's tokens, the side's own, then its palette fields
  const tokens = { ...base.tokens, ...given };
  palette.data.forEach((colour, slot) => (tokens[dataToken(slot)] = colour));
  for (const [name, token] of WRITTEN) if (own[name] !== undefined) tokens[token] = own[name]!;
  return { ...palette, tokens };
}

/** A full preset from a custom one: each palette field and token it leaves out, on either side, is kosmeo's. */
export function resolvePreset(preset: ViewPreset | CustomPreset): ViewPreset {
  return {
    name: preset.name ?? "custom",
    light: resolveSide(preset.light, kosmeo.light),
    dark: resolveSide(preset.dark, kosmeo.dark),
    ...(preset.shapes && { shapes: preset.shapes }),
  };
}

/**
 * The custom properties the kit's root carries for one resolved side (`--<prefix>-<token>`). They are scoped to the
 * kit's root, so inside the kit they beat an app's own `:root` values of the same names: a custom preset that leaves
 * tokens out shows kosmeo's for them, even over the app's global CSS. An app that styles the kit's DOM with its own
 * tokens gives them all in its preset.
 */
export function cssVariables(side: PresetSide, prefix: string): Record<string, string> {
  return Object.fromEntries(Object.entries(side.tokens).map(([name, value]) => [`--${prefix}-${name}`, value]));
}
