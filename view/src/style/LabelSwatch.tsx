import { useRef, useState, type CSSProperties } from "react";
import { useOptionalCategories } from "../colour/CategoryProvider.js";
import { useOptionalTheme } from "../theme/ThemeProvider.js";
import { slotShape } from "../graph/shapes.js";
import { resolvedColour, swatchColour } from "./label-style.js";
import { LabelStylePopover } from "./LabelStylePopover.js";
import { Tooltip } from "../page/Tooltip.js";

export interface LabelSwatchProps {
  /** The label (node category); null is Other. */
  category: string | null;
  /** An edge-type swatch is a hairline and not a control (edge styling comes later). */
  kind?: "node" | "edge";
  /** False draws the dot only, for dense places such as table cells. Default true. */
  interactive?: boolean;
}

/**
 * A label's colour dot, drawn like its nodes (ring over a 38% fill). The dot is the one control for the label's
 * style: a button named "Change style of <label>" that opens the style popover. Other and edge types are not
 * controls. Without a CategoryProvider above it, the dot is plain and in the Other colour.
 */
export function LabelSwatch({ category, kind = "node", interactive = true }: LabelSwatchProps) {
  const categories = useOptionalCategories();
  // Other in the palette's Other colour, as its nodes are drawn; without a theme, the token it is generated from
  const theme = useOptionalTheme();
  const palette = theme?.palette;
  const other = palette?.other;
  const button = useRef<HTMLButtonElement>(null);
  const [open, setOpen] = useState(false);

  if (kind === "edge") return <span className="gu-swatch-edge" aria-hidden="true" />;

  const slot = category === null || !categories ? null : categories.registry.slot(category);
  // In its label's shape, as its nodes are drawn: its style's, else the preset's for its slot; a circle carries none
  const shape = category === null ? undefined : (categories?.styles[category]?.shape ?? slotShape(theme?.shapes, slot));
  const dot = (
    <span
      className="gu-swatch gu-legend-swatch"
      data-shape={shape && shape !== "circle" ? shape : undefined}
      data-colour={resolvedColour(slot, palette)}
      style={{ "--gu-swatch": swatchColour(slot, other) } as CSSProperties}
      aria-hidden="true"
    />
  );
  if (category === null || !categories || !interactive) return dot;

  return (
    <>
      <Tooltip content="Change style">
        <button
          ref={button}
          type="button"
          className="gu-swatch-button"
          aria-label={`Change style of ${category}`}
          aria-haspopup="dialog"
          aria-expanded={open}
          onClick={() => setOpen((o) => !o)}
        >
          {dot}
        </button>
      </Tooltip>
      {open ? <LabelStylePopover category={category} anchor={button} onClose={() => setOpen(false)} /> : null}
    </>
  );
}
