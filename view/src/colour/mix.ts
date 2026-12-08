type RGB = [number, number, number];

/** A hex colour (3, 6 or 8 digits; the alpha is ignored) or rgb()/rgba(); null for anything else. */
function parsed(color: string): RGB | null {
  const c = color.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6}|[0-9a-f]{8})$/i.exec(c)?.[1];
  if (hex) {
    const full =
      hex.length === 3
        ? hex
            .split("")
            .map((d) => d + d)
            .join("")
        : hex.slice(0, 6);
    return [0, 2, 4].map((i) => parseInt(full.slice(i, i + 2), 16)) as RGB;
  }
  // The comma form rgb(r, g, b[, a]) or the space form rgb(r g b[ / a]), not a mix of the two
  const n = String.raw`(\d{1,3}(?:\.\d+)?)`;
  const rgb =
    new RegExp(String.raw`^rgba?\(\s*${n}\s*,\s*${n}\s*,\s*${n}\s*(?:,\s*[\d.]+%?\s*)?\)$`, "i").exec(c) ??
    new RegExp(String.raw`^rgba?\(\s*${n}\s+${n}\s+${n}\s*(?:\/\s*[\d.]+%?\s*)?\)$`, "i").exec(c);
  return rgb ? (rgb.slice(1, 4).map((v) => Math.round(Math.min(255, Number(v)))) as RGB) : null;
}

/**
 * `color` at `alpha` over `background`, as an opaque hex colour, so nothing behind it shows through. Inputs are
 * hex or rgb(); a colour that cannot be read comes back unchanged.
 */
export function mixOver(color: string, background: string, alpha: number): string {
  const c = parsed(color);
  const b = parsed(background);
  if (!c || !b) return color;
  return (
    "#" +
    c
      .map((v, i) =>
        Math.round(alpha * v + (1 - alpha) * b[i])
          .toString(16)
          .padStart(2, "0"),
      )
      .join("")
  );
}
