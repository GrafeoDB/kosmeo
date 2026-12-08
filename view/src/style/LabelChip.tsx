import { LabelSwatch } from "./LabelSwatch.js";

export interface LabelChipProps {
  /** The text on the chip. */
  label: string;
  /** The category whose colour the swatch shows; default the label itself. Null is Other. */
  category?: string | null;
  /** True makes the swatch the button that opens the label's style popover. Default false. */
  interactive?: boolean;
}

/** A label as a small chip: its swatch (drawn like its nodes, ring over a 38% fill) and the label in mono. */
export function LabelChip({ label, category = label, interactive = false }: LabelChipProps) {
  return (
    <span className="gu-label-chip">
      <LabelSwatch category={category} interactive={interactive} />
      <span className="gu-label-chip-name" title={label}>
        {label}
      </span>
    </span>
  );
}
