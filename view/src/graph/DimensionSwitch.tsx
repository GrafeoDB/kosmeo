import { useEffect, useEffectEvent, useState } from "react";
import { createSegmentedControlController, SegmentedControl, SegmentedControlIndicator, SegmentedControlItem } from "@ui-sdk/react/segmented-control";
import { Tooltip } from "../page/Tooltip.js";

/** How the graph is drawn: flat, flat with a type on a lower layer (2.5D), or laid out in three dimensions. */
export type Dimension = "2d" | "2.5d" | "3d";

export const DIMENSIONS: readonly Dimension[] = ["2d", "2.5d", "3d"];
const LABELS: Record<Dimension, string> = { "2d": "2D", "2.5d": "2.5D", "3d": "3D" };
const HINTS: Record<Dimension, string> = {
  "2d": "One layer",
  "2.5d": "A type on a lower layer, drawn faint",
  "3d": "Laid out in three dimensions",
};

export interface DimensionSwitchProps {
  value: Dimension;
  onChange(dimension: Dimension): void;
  /** A setting's tooltip in place of its own, such as why 2.5D draws as 2D for this graph. */
  hints?: Partial<Record<Dimension, string>>;
  /** Takes focus as it mounts: the switch moved into another view's tools while it had focus. */
  focusOnMount?: boolean;
  /** The settings offered, in this order (default all three, `DIMENSIONS`); `value` is one of them. */
  dimensions?: readonly Dimension[];
}

/** 2D | 2.5D | 3D: a radio group with one tab stop, arrow keys moving the choice, and a hint on each setting. */
export function DimensionSwitch({ value, onChange, hints, focusOnMount = false, dimensions = DIMENSIONS }: DimensionSwitchProps) {
  const [controller] = useState(() => createSegmentedControlController());
  const focusIfAsked = useEffectEvent(() => {
    if (focusOnMount) controller.focus();
  });
  useEffect(() => focusIfAsked(), []);
  return (
    <SegmentedControl
      className="gu-dimension-switch"
      aria-label="Dimension"
      controller={controller}
      value={value}
      onValueChange={(v) => v && onChange(v as Dimension)}
    >
      <SegmentedControlIndicator className="gu-dimension-switch-indicator" />
      {dimensions.map((d) => (
        <Tooltip key={d} content={hints?.[d] ?? HINTS[d]} side="bottom" type="description">
          <SegmentedControlItem value={d}>{LABELS[d]}</SegmentedControlItem>
        </Tooltip>
      ))}
    </SegmentedControl>
  );
}
