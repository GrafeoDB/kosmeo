import { Collapsible, CollapsiblePanel, CollapsibleTrigger } from "@ui-sdk/react/collapsible";
import { Toggle } from "@ui-sdk/react/toggle";
import { LabelSwatch } from "../style/LabelSwatch.js";
import type { LegendEntry } from "./model.js";

export interface LegendProps {
  entries: LegendEntry[];
  /** The hidden categories (null is the Other bucket, as in the graph's `hiddenCategories`). */
  hidden?: (string | null)[];
  /** Adds a hide toggle to each entry; called with the entry's category (null for Other). */
  onToggleHidden?(category: string | null): void;
  /** The legend is folded to its header. Only used with onFoldChange. */
  folded?: boolean;
  /** Adds the "Legend" header that folds the list. */
  onFoldChange?(folded: boolean): void;
  /**
   * Adds the "Legend" header, with the legend keeping the fold itself and starting folded when true (as on a phone).
   * Ignored with onFoldChange, whose `folded` is the state.
   */
  defaultFolded?: boolean;
  /** The categories on the lower layer (2.5D), marked "lower layer". */
  lowered?: string[];
  /** With it, each lowered category gets a "Show on top" toggle. */
  onShowLowered?(category: string): void;
}

function EyeIcon({ off }: { off: boolean }) {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z" />
      <circle cx="8" cy="8" r="1.75" />
      {off ? <path d="M3 13 13 3" /> : null}
    </svg>
  );
}

/**
 * The floating legend, bottom-left in the nearest positioned container: each category with its swatch (drawn like
 * its nodes, and the control that opens the label's style popover), the name and the node count. With onToggleHidden
 * each entry also has a "Hide <name>" toggle, pressed while the entry is hidden; with onFoldChange or defaultFolded a
 * "Legend" header folds the list. Other is not a style control. Nothing renders without entries.
 */
function LayersIcon() {
  return (
    <svg
      width="12"
      height="12"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M8 2 14.5 5.5 8 9 1.5 5.5z" />
      <path d="M1.5 9 8 12.5 14.5 9" />
    </svg>
  );
}

export function Legend({ entries, hidden = [], onToggleHidden, folded = false, onFoldChange, defaultFolded, lowered = [], onShowLowered }: LegendProps) {
  if (entries.length === 0) return null;
  const list = (
    <ul aria-label="Legend">
      {entries.map((entry) => {
        const isHidden = hidden.includes(entry.category);
        const isLowered = entry.category !== null && lowered.includes(entry.category);
        return (
          // Keyed by category, so a swatch (and its open popover) survives a colour change that reorders the rows
          <li
            key={entry.category === null ? "other" : `c:${entry.category}`}
            data-hidden={isHidden ? "true" : undefined}
            data-lowered={isLowered ? "true" : undefined}
          >
            <LabelSwatch category={entry.category} />
            <span className="gu-legend-name" title={entry.name}>
              {entry.name}
            </span>
            <span className="gu-legend-count">{entry.shown === undefined ? entry.count : `${entry.shown} of ${entry.count}`}</span>
            {isLowered ? <span className="gu-legend-lowered">lower layer</span> : null}
            {isLowered && onShowLowered ? (
              // Pressed while the type is on the lower layer, as a hide toggle is while its type is hidden
              <Toggle className="gu-legend-hide" aria-label={`Lower layer ${entry.name}`} pressed onPressedChange={() => onShowLowered(entry.category!)}>
                <LayersIcon />
              </Toggle>
            ) : null}
            {onToggleHidden ? (
              // The name stays put and the pressed state says hidden: a name and a state that both flip contradict
              <Toggle className="gu-legend-hide" aria-label={`Hide ${entry.name}`} pressed={isHidden} onPressedChange={() => onToggleHidden(entry.category)}>
                <EyeIcon off={isHidden} />
              </Toggle>
            ) : null}
          </li>
        );
      })}
    </ul>
  );
  return (
    <div className="gu-float gu-legend">
      {onFoldChange || defaultFolded !== undefined ? (
        <Collapsible {...(onFoldChange ? { open: !folded, onOpenChange: (open: boolean) => onFoldChange(!open) } : { defaultOpen: !defaultFolded })}>
          <CollapsibleTrigger className="gu-legend-fold">
            <span className="gu-eyebrow">Legend</span>
          </CollapsibleTrigger>
          <CollapsiblePanel>{list}</CollapsiblePanel>
        </Collapsible>
      ) : (
        list
      )}
    </div>
  );
}
