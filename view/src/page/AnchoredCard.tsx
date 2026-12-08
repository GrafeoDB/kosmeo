import { createPopoverController, Popover, PopoverContent } from "@ui-sdk/react/popover";
import { useContext, useEffect, useId, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { EDGE, pointAnchor } from "../graph/point-anchor.js";
import { useOptionalTheme } from "../theme/ThemeProvider.js";
import { VIEW_ROOT_ATTRIBUTE, ViewRootContext } from "./host.js";
import { pressedGraph } from "./press.js";

/** Where it opens, in window pixels (as GraphView's `onContextMenu` gives). */
type Anchor = { x: number; y: number };

interface AnchoredCardBase {
  /** The card's title, shown at its top and naming the dialog. */
  title: string;
  /** Called once it has closed: Escape, a click outside, focus leaving, Close on a sheet, or `close()`. */
  onClose(): void;
  /**
   * Where focus goes on close; default where it was before the card opened (the graph, for a card opened by a press on
   * one, which moves no focus), or when that is gone (a card's button that opened this one), the graph nearest the
   * anchor.
   */
  returnFocus?: () => HTMLElement | null;
  /**
   * Where focus starts: `"first-field"` (default) the first field, or the first button without one; `"card"` the card
   * itself (out of the tab order, announced by its title), for a read-only card; `"none"` leaves it to the content,
   * such as a form that focuses its own field; or a CSS selector inside the card.
   */
  initialFocus?: "first-field" | "card" | "none" | (string & {});
  /** Shown above the title, such as a node's labels. */
  header?: ReactNode;
  /** A line under the title that describes the card, read on arrival after its name, such as a relationship's ends. */
  description?: ReactNode;
  /** More classes for the card, for a part built on it. */
  className?: string;
  /** The content; a function gets `close`, for a form that closes the card after a save. */
  children?: ReactNode | ((close: () => void) => ReactNode);
}

/** Where a card opens: at `anchor`, or with `sheet` along the bottom (a sheet needs no anchor). */
export type CardPlacement = { anchor: Anchor; sheet?: false } | { anchor?: Anchor; sheet: true } | { anchor: Anchor; sheet: boolean };

/**
 * A card at `anchor`; or, with `sheet`, a sheet along the bottom instead, as on a phone (`sheet={usePhone()}`): full
 * width, above the shell's status bar and phone tabs, scrolling past half the window's height, with a Close button.
 * A sheet needs no anchor.
 */
export type AnchoredCardProps = AnchoredCardBase & CardPlacement;

/**
 * The focus target of the graph nearest the anchor (the first one without an anchor). Null without a GraphView on the
 * page.
 */
export function nearestGraph(anchor: Anchor | undefined): HTMLElement | null {
  const targets = [...document.querySelectorAll<HTMLElement>(".gu-graph-focus")];
  if (!anchor || targets.length < 2) return targets[0] ?? null;
  const away = (el: HTMLElement) => {
    const box = el.getBoundingClientRect();
    return Math.hypot(Math.max(box.left - anchor.x, 0, anchor.x - box.right), Math.max(box.top - anchor.y, 0, anchor.y - box.bottom));
  };
  return targets.reduce((best, el) => (away(el) < away(best) ? el : best));
}

const FIELD = "input:not([disabled]):not([type='hidden']), select:not([disabled]), textarea:not([disabled])";
const BUTTON = "button:not(.gu-card-close):not([disabled])";

function CloseIcon() {
  return (
    <svg
      width="14"
      height="14"
      viewBox="0 0 16 16"
      fill="none"
      stroke="currentColor"
      strokeWidth="1.5"
      strokeLinecap="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d="M4 4l8 8M12 4l-8 8" />
    </svg>
  );
}

/**
 * A dialog card at a point, such as a node's card or a form opened from the graph menu: 8px from the window's edges,
 * Escape and a click outside close it, and focus goes back on close. NodePopover is one.
 */
export function AnchoredCard({
  title,
  anchor,
  sheet = false,
  onClose,
  returnFocus,
  initialFocus = "first-field",
  header,
  description,
  className,
  children,
}: AnchoredCardProps) {
  const ids = useId();
  const [popover] = useState(() => createPopoverController());
  // A new anchor moves an open card there (a card reused for another target)
  const x = anchor?.x ?? 0;
  const y = anchor?.y ?? 0;
  const spot = useMemo(() => pointAnchor(x, y), [x, y]);
  const shellRoot = useContext(ViewRootContext);
  // Where focus was as the card opened, for its return
  const opener = useRef<Element | null>(null);

  // Inside a shell, a sheet waits for the shell's root, so it is placed there once and never moved
  const waiting = sheet && shellRoot === null;
  // Opened once mounted: a popover that mounts open leaves focus where it was
  useEffect(() => {
    if (waiting) return;
    opener.current ??= pressedGraph() ?? document.activeElement;
    void popover.open();
  }, [popover, waiting]);

  const body = typeof document === "undefined" ? undefined : document.body;
  // A sheet is inline (placed by its CSS, not at the anchor) in its shell, whose bar heights (--gu-shell-*-height) it
  // sits above; inline content renders where it is, so the whole popover moves there. Outside a shell's tree: the
  // first view root on the page (`data-view-root`, as an app shell sets it), else the body
  const shell = sheet && body ? (shellRoot ?? document.querySelector<HTMLElement>(`[${VIEW_ROOT_ATTRIBUTE}]`) ?? body) : null;
  // A sheet mounted away from the kit's root takes the preset's tokens with it
  const tokens = useOptionalTheme()?.tokens;
  if (waiting) return null;
  const close = () => void popover.close();
  // The given target; else the opener while it is on the page, else the graph nearest the anchor; null leaves it to UI SDK
  const back = () => {
    const given = returnFocus?.();
    if (given) return given;
    const from = opener.current;
    if (from instanceof HTMLElement && from.isConnected && from !== document.body) return from;
    return nearestGraph(anchor) ?? null;
  };
  const classes = ["gu-root gu-card", sheet ? "gu-card-sheet" : null, className].filter(Boolean).join(" ");

  const card = (
    <Popover controller={popover} onOpenChangeComplete={(open) => !open && onClose()}>
      <PopoverContent
        className={classes}
        style={shell ? tokens : undefined}
        aria-labelledby={`${ids}-title`}
        aria-describedby={description === undefined ? undefined : `${ids}-description`}
        anchor={spot}
        side="bottom"
        align="start"
        sideOffset={EDGE}
        collisionPadding={EDGE}
        initialFocus={
          initialFocus === "first-field"
            ? () => {
                // A field wherever it is, before a button that comes first (in the header, say)
                const card = document.getElementById(`${ids}-title`)?.closest<HTMLElement>(".gu-card");
                return card?.querySelector<HTMLElement>(FIELD) ?? card?.querySelector<HTMLElement>(BUTTON);
              }
            : initialFocus === "card"
              ? "content"
              : initialFocus
        }
        finalFocus={() => back()}
        inline={sheet}
        container={body}
      >
        {sheet && (
          <button type="button" className="gu-card-close" aria-label="Close" onClick={close}>
            <CloseIcon />
          </button>
        )}
        {header}
        <p className="gu-card-title" id={`${ids}-title`}>
          {title}
        </p>
        {description === undefined ? null : (
          <p className="gu-card-description" id={`${ids}-description`}>
            {description}
          </p>
        )}
        <div className="gu-card-body">{typeof children === "function" ? children(close) : children}</div>
      </PopoverContent>
    </Popover>
  );
  return shell ? createPortal(card, shell) : card;
}
