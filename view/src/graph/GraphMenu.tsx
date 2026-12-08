import { createMenuController, Menu } from "@ui-sdk/react/menu";
import { Fragment, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { MenuItem, MenuPopup, MenuSeparator } from "../page/Menu.js";
import type { GraphTarget } from "./interaction.js";
import { EDGE, pointAnchor } from "./point-anchor.js";

export type GraphAction = "new-node" | "connect" | "edit" | "expand" | "delete";

export interface GraphMenuProps {
  /** What was right-clicked; null opens nothing. */
  target: GraphTarget | null;
  /** Where it opens, in window pixels (as GraphView's `onContextMenu` gives). */
  point: { x: number; y: number };
  onAction(action: GraphAction): void;
  /** Called once it has closed (an action, Escape, a click outside), or at once for a target with no actions. */
  onClose(): void;
  /** False leaves only Expand neighbours, and only on a node. */
  canEdit: boolean;
  /** Where focus goes on close; without it UI SDK returns focus to where it was. */
  returnFocus?: () => HTMLElement | null;
}

const LABELS: Record<GraphAction, string> = {
  "new-node": "New node",
  edit: "Edit",
  connect: "Connect from here",
  expand: "Expand neighbours",
  delete: "Delete",
};

function actionsFor(target: GraphTarget | null, canEdit: boolean): GraphAction[] {
  if (!target) return [];
  if (target.kind === "node") return canEdit ? ["edit", "connect", "expand", "delete"] : ["expand"];
  if (!canEdit) return [];
  return target.kind === "edge" ? ["edit", "delete"] : ["new-node"];
}

/** The right-click / long-press menu on the graph: items depend on the target and whether editing is allowed. */
export function GraphMenu({ target, point, onAction, onClose, canEdit, returnFocus }: GraphMenuProps) {
  const actions = actionsFor(target, canEdit);
  const [menu] = useState(() => createMenuController());
  // A new point moves an open menu there (a reused menu for another right-click)
  const { x, y } = point;
  const spot = useMemo(() => pointAnchor(x, y), [x, y]);
  const has = actions.length > 0;

  const closed = useRef(onClose);
  useLayoutEffect(() => {
    closed.current = onClose;
  });
  const none = target !== null && !has;

  // Opened once mounted: a menu that mounts open leaves focus where it was
  // Once: a second open, as StrictMode's rerun makes, leaves focus on the page behind the menu
  useEffect(() => {
    if (has && !menu.isOpen()) void menu.open();
  }, [menu, has]);
  // A target with no actions (the stage without editing) opens nothing, and is closed at once for the app's open state;
  // once per target, also when StrictMode runs the effect twice
  const closedFor = useRef<GraphTarget | null>(null);
  useEffect(() => {
    // A target that is not an empty one ends the last: the same empty target later is closed again
    if (!none) closedFor.current = null;
    if (!none || closedFor.current === target) return;
    closedFor.current = target;
    closed.current();
  }, [none, target]);

  if (!has) return null;
  return (
    <Menu controller={menu} onAction={(value) => onAction(value as GraphAction)} onOpenChangeComplete={(open) => !open && onClose()}>
      <MenuPopup
        className="gu-graph-menu"
        aria-label="Graph actions"
        anchor={spot}
        collisionPadding={EDGE}
        finalFocus={returnFocus ? () => returnFocus() : undefined}
      >
        {actions.map((a) => (
          <Fragment key={a}>
            {a === "delete" && actions.length > 1 && <MenuSeparator />}
            <MenuItem value={a} destructive={a === "delete"}>
              {LABELS[a]}
            </MenuItem>
          </Fragment>
        ))}
      </MenuPopup>
    </Menu>
  );
}
