import { useOptionalCategories } from "../colour/CategoryProvider.js";
import { LabelChip } from "../style/LabelChip.js";
import { useMemo, type ReactNode } from "react";
import { AnchoredCard } from "../page/AnchoredCard.js";
import { Button } from "../page/Button.js";
import { categoryOf as firstLabel, displayName } from "./display.js";
import type { GraphNode } from "./data.js";
import { OTHER_LABEL, viewNotes, type ViewNotes } from "./texts.js";
import { PropertyList, shownProperties } from "./PropertyList.js";

interface NodePopoverBase {
  node: GraphNode;
  /** True shows Unpin, false Pin. */
  pinned: boolean;
  /** A button shows only when its handler is given. */
  onExpand?(): void;
  onUnpin?(): void;
  onOpenProperties?(): void;
  /** Show only this node and its neighbours ("Show neighbours only"), as an app's working set does: with the node's id. */
  onFocusNode?(id: string): void;
  /** Pin the node where it is ("Pin", while not `pinned`): with the node's id. */
  onPin?(id: string): void;
  /** Take the node out of the view, not the database ("Remove from view"): with the node's id. */
  onRemove?(id: string): void;
  /** The kit's texts its buttons read (`popoverExpand` and the rest); each one left out keeps the default (`VIEW_NOTES`). */
  notes?: Partial<ViewNotes>;
  /** Called once it has closed (Escape, a click outside, focus leaving). */
  onClose(): void;
  /**
   * Where focus goes on close, such as GraphView's `focusTarget`; default as for AnchoredCard: the element that opened
   * it (the graph, for a press on one), else the graph nearest the anchor.
   */
  returnFocus?: () => HTMLElement | null;
  /** Leaves out the properties whose key starts with `_`, such as `_schema` (default false). */
  hideUnderscored?: boolean;
  /** Renders a value, such as a vector; undefined falls back to the built-in text. */
  formatCell?(value: unknown, key: string): ReactNode | undefined;
}

/** Where it opens, in window pixels (as GraphView's `onContextMenu` gives). */
type Anchor = { x: number; y: number };

/**
 * A card at `anchor`; or, with `sheet`, a sheet along the bottom instead, as on a phone (`sheet={usePhone()}`): full
 * width, above the shell's status bar and phone tabs, scrolling past half the window's height, with a Close button,
 * and the same dialog, focus and Escape as the card. A sheet needs no anchor.
 */
export type NodePopoverProps = NodePopoverBase & ({ anchor: Anchor; sheet?: false } | { anchor?: Anchor; sheet: true } | { anchor: Anchor; sheet: boolean });

const MAX_ROWS = 6;

/**
 * A node's labels as chips in their colours, or Other for a node without one: the header of a node's cards. Given the
 * `node`, it reads the node's category as the views do (the CategoryProvider's `categoryOf`): a category other than
 * the first label comes first, in its colour, and the labels follow as plain chips.
 */
export function NodeLabels({ labels, node }: { labels: string[]; node?: GraphNode }) {
  const of = useOptionalCategories()?.categoryOf ?? firstLabel;
  const category = node ? of(node) : (labels[0] ?? null);
  if (category === (labels[0] ?? null)) {
    const shown = labels.length > 0 ? labels : [OTHER_LABEL];
    return (
      <div className="gu-node-popover-labels">
        {shown.map((label) => (
          <LabelChip key={label} label={label} category={labels.length === 0 ? null : label} />
        ))}
      </div>
    );
  }
  return (
    <div className="gu-node-popover-labels">
      <LabelChip label={category ?? OTHER_LABEL} category={category} />
      {labels
        .filter((label) => label !== category)
        .map((label) => (
          <span key={label} className="gu-label-chip">
            <span className="gu-label-chip-name" title={label}>
              {label}
            </span>
          </span>
        ))}
    </div>
  );
}

/**
 * A small card for a clicked node, on AnchoredCard: its labels, up to 6 properties and the actions an app gives: expand,
 * show neighbours only, pin or unpin, properties and remove from view.
 */
export function NodePopover({
  node,
  anchor,
  pinned,
  onExpand,
  onUnpin,
  onOpenProperties,
  onFocusNode,
  onPin,
  onRemove,
  notes,
  onClose,
  returnFocus,
  sheet = false,
  hideUnderscored = false,
  formatCell,
}: NodePopoverProps) {
  const texts = useMemo(() => viewNotes(notes), [notes]);
  // The app's propertyOrder first, so the 6 shown are the ones it put first; its hideProperties never, nor counted
  const categories = useOptionalCategories();
  const entries = shownProperties(node.properties, hideUnderscored, categories?.propertyOrder, categories?.hideProperties);
  const where = sheet ? { sheet: true as const, anchor } : { sheet: false as const, anchor: anchor! };
  return (
    <AnchoredCard
      {...where}
      title={(categories?.caption ?? displayName)(node)}
      className={sheet ? "gu-node-popover gu-node-popover-sheet" : "gu-node-popover"}
      header={<NodeLabels labels={node.labels} node={node} />}
      initialFocus=".gu-node-popover-actions button"
      returnFocus={returnFocus}
      onClose={onClose}
    >
      {entries.length > 0 && <PropertyList properties={Object.fromEntries(entries.slice(0, MAX_ROWS))} formatCell={formatCell} />}
      {entries.length > MAX_ROWS && <p className="gu-node-popover-more">{`+${entries.length - MAX_ROWS} more`}</p>}
      <div className="gu-node-popover-actions">
        {onExpand && (
          <Button size="sm" onClick={onExpand}>
            {texts.popoverExpand}
          </Button>
        )}
        {onFocusNode && (
          <Button size="sm" variant="ghost" onClick={() => onFocusNode(node.id)}>
            {texts.popoverFocusNode}
          </Button>
        )}
        {onOpenProperties && (
          <Button size="sm" variant="ghost" onClick={onOpenProperties}>
            {texts.popoverProperties}
          </Button>
        )}
        {!pinned && onPin && (
          <Button size="sm" variant="ghost" onClick={() => onPin(node.id)}>
            {texts.popoverPin}
          </Button>
        )}
        {pinned && onUnpin && (
          <Button size="sm" variant="ghost" onClick={onUnpin}>
            {texts.popoverUnpin}
          </Button>
        )}
        {onRemove && (
          <Button size="sm" variant="ghost" onClick={() => onRemove(node.id)}>
            {texts.popoverRemove}
          </Button>
        )}
      </div>
    </AnchoredCard>
  );
}
