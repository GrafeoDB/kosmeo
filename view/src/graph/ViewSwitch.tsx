import { useEffect, useRef, type KeyboardEvent } from "react";
import { markCut } from "../page/cut.js";

/**
 * What the main area shows. "3d" is deprecated: it still names a 3D view where an app lists it, but the dimension is
 * now GraphStage's own switch (2D | 2.5D | 3D) on the graph, so offer Graph and set the dimension there.
 */
export type MainView = "graph" | "3d" | "table" | "json" | "plan";

const LABELS: Record<MainView, string> = { graph: "Graph", "3d": "3D", table: "Table", json: "JSON", plan: "Plan" };
// The 3D view shows only where an app asks for it through `views`
const ALL: MainView[] = ["graph", "table", "json", "plan"];

export interface ViewSwitchProps {
  value: MainView;
  onChange(view: MainView): void;
  /** The views to offer, in order. Default Graph, Table, JSON and Plan; "3d" (named 3D, deprecated) is offered only when listed. */
  views?: MainView[];
}

/**
 * The floating segmented control that picks what the main area shows. It sits top-left in the nearest positioned
 * container. A radio group: one tab stop, arrow keys move the choice (wrapping), Home and End jump to the ends.
 */
export function ViewSwitch({ value, onChange, views = ALL }: ViewSwitchProps) {
  const buttons = useRef(new Map<MainView, HTMLButtonElement>());
  const group = useRef<HTMLDivElement>(null);
  // A narrow stage cuts the switch: it scrolls, and the chosen view comes into view there, on a new choice and when the
  // stage narrows later
  useEffect(() => {
    const el = group.current;
    if (!el) return;
    const reveal = () => {
      // Only the switch scrolls, never the page around it
      const chosen = buttons.current.get(value);
      if (chosen) {
        const outer = el.getBoundingClientRect();
        const box = chosen.getBoundingClientRect();
        if (box.left < outer.left) el.scrollLeft -= outer.left - box.left;
        else if (box.right > outer.right) el.scrollLeft += box.right - outer.right;
      }
      markCut(el);
    };
    reveal();
    if (typeof ResizeObserver !== "function") return;
    const watch = new ResizeObserver(reveal);
    watch.observe(el);
    return () => watch.disconnect();
  }, [value, views.length]);

  const pick = (view: MainView) => {
    onChange(view);
    buttons.current.get(view)?.focus();
  };

  const onKeyDown = (event: KeyboardEvent<HTMLButtonElement>, index: number) => {
    const last = views.length - 1;
    let next: number;
    switch (event.key) {
      case "ArrowRight":
      case "ArrowDown":
        next = index === last ? 0 : index + 1;
        break;
      case "ArrowLeft":
      case "ArrowUp":
        next = index === 0 ? last : index - 1;
        break;
      case "Home":
        next = 0;
        break;
      case "End":
        next = last;
        break;
      default:
        return;
    }
    event.preventDefault();
    pick(views[next]);
  };

  // When the value is not among the views, the first one takes the tab stop
  const focusable = views.includes(value) ? value : views[0];
  return (
    <div className="gu-float gu-view-switch" role="radiogroup" aria-label="View">
      {/* The views scroll and fade at a cut edge inside the float, which keeps its border and shadow */}
      <div ref={group} className="gu-view-switch-track" onScroll={(e) => markCut(e.currentTarget)}>
        {views.map((view, index) => (
          <button
            key={view}
            ref={(el) => {
              if (el) buttons.current.set(view, el);
              else buttons.current.delete(view);
            }}
            type="button"
            role="radio"
            aria-checked={view === value}
            tabIndex={view === focusable ? 0 : -1}
            onClick={() => pick(view)}
            onKeyDown={(event) => onKeyDown(event, index)}
          >
            {LABELS[view]}
          </button>
        ))}
      </div>
    </div>
  );
}
