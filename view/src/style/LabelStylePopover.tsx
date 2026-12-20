import { createPopoverController, Popover, PopoverContent } from "@ui-sdk/react/popover";
import { useEffect, useId, useRef, useState, type CSSProperties, type KeyboardEvent, type RefObject } from "react";
import { useCategories } from "../colour/CategoryProvider.js";
import { SLOTS, type SlotChoice } from "../colour/slots.js";
import { Button } from "../page/Button.js";
import { OTHER_LABEL } from "../graph/texts.js";
import { useOptionalTheme } from "../theme/ThemeProvider.js";
import { slotShape, type NodeShape } from "../graph/shapes.js";
import { resolvedColour, swatchColour, type NodeSize } from "./label-style.js";

export interface LabelStylePopoverProps {
  /** The label whose style it edits. */
  category: string;
  /** Called on Escape, on a click outside and on a second click on the swatch. */
  onClose(): void;
  /** The swatch that opened it: the popover sits next to it, and focus goes back to it on close. */
  anchor?: RefObject<HTMLElement | null>;
}

const COLOURS: SlotChoice[] = [...Array.from({ length: SLOTS }, (_, i) => i), "other"];
const colourName = (choice: SlotChoice) => (choice === "other" ? OTHER_LABEL : `Colour ${choice + 1}`);

const SIZES: { value: NodeSize; short: string; name: string }[] = [
  { value: "auto", short: "Auto", name: "Automatic" },
  { value: "small", short: "S", name: "Small" },
  { value: "medium", short: "M", name: "Medium" },
  { value: "large", short: "L", name: "Large" },
];

const SHAPES: { value: NodeShape; name: string }[] = [
  { value: "circle", name: "Circle" },
  { value: "square", name: "Square" },
  { value: "triangle", name: "Triangle" },
  { value: "diamond", name: "Diamond" },
];

/** The gap between the swatch's row and the popover, and the least distance the popover keeps from the viewport edge. */
const GAP = 8;
const EDGE = 8;

/** The index an arrow, Home or End key moves to in a row of `count` choices (wrapping), or null for other keys. */
function moved(key: string, index: number, count: number): number | null {
  switch (key) {
    case "ArrowRight":
    case "ArrowDown":
      return index === count - 1 ? 0 : index + 1;
    case "ArrowLeft":
    case "ArrowUp":
      return index === 0 ? count - 1 : index - 1;
    case "Home":
      return 0;
    case "End":
      return count - 1;
    default:
      return null;
  }
}

/** The row a swatch sits in (a list entry, such as a legend, schema or sidebar entry, or a table row); the swatch itself elsewhere. */
function rowOf(el: HTMLElement): DOMRect {
  return (el.closest("li, tr") ?? el).getBoundingClientRect();
}

/**
 * The box the popover is placed against: the swatch's row, from 18px above the swatch's middle (the popover's title
 * line sits level with the swatch). The popover goes past the row's end, so the label's name stays in view, and on
 * the start side when the end has no room. Without a swatch, the top-left corner.
 */
function spotOf(swatch: HTMLElement | null | undefined): DOMRect {
  if (!swatch) return new DOMRect(EDGE - GAP, EDGE, 0, 0);
  const box = swatch.getBoundingClientRect();
  const row = rowOf(swatch);
  return new DOMRect(row.left, box.top + box.height / 2 - 18, row.width, 0);
}

/**
 * The style popover of a label: colour (the 8 data colours or Other), caption, size and, with CategoryProvider's
 * `shapes`, shape. Every change applies at once through `setStyle`; Reset brings back the automatic style. A size in
 * pixels (from the app's styles) checks none of the sizes. In the radio groups the arrow keys, Home and
 * End move focus only (a colour may belong to another label, and picking it swaps the two); Space, Enter or a click
 * applies. Escape, a click outside, a scroll and focus leaving it close it (a UI SDK popover; the scroll is ours).
 */
export function LabelStylePopover({ category, onClose, anchor }: LabelStylePopoverProps) {
  const { registry, styles, setStyle, resetStyle, propertyKeys, shapes } = useCategories();
  const theme = useOptionalTheme();
  const palette = theme?.palette;
  const other = palette?.other;
  const root = useRef<HTMLDivElement>(null);
  const colourButtons = useRef<(HTMLButtonElement | null)[]>([]);
  const sizeButtons = useRef<(HTMLButtonElement | null)[]>([]);
  const shapeButtons = useRef<(HTMLButtonElement | null)[]>([]);
  // The roving tab stop of each radio group: the choice the keyboard is on, else the current one
  const [colourFocus, setColourFocus] = useState<number | null>(null);
  const [sizeFocus, setSizeFocus] = useState<number | null>(null);
  const [shapeFocus, setShapeFocus] = useState<number | null>(null);
  const ids = useId();
  const [popover] = useState(() => createPopoverController());
  // Placed from the box read on the first placement, so it stays put while the legend reorders under a colour
  // change; a resize of the window reads the box again, as the swatch may have moved
  const [spot] = useState(() => {
    let box: DOMRect | undefined;
    return {
      getBoundingClientRect: () => (box ??= spotOf(anchor?.current)),
      forget: () => {
        box = undefined;
      },
    };
  });

  const style = styles[category] ?? {};
  const colour: SlotChoice = registry.slot(category) ?? "other";
  // A size in pixels (from the app's styles) is none of the choices
  const size: NodeSize | number = style.size ?? "auto";
  // The automatic shape: the preset's for the label's slot (print's), else a circle
  const auto: NodeShape = slotShape(theme?.shapes, registry.slot(category)) ?? "circle";
  const shape: NodeShape = style.shape ?? auto;
  const keys = propertyKeys(category);
  const captions = style.caption && !keys.includes(style.caption) ? [...keys, style.caption].sort() : keys;

  // Opened once mounted: a popover that mounts open leaves focus where it was, and focus starts on the current colour
  useEffect(() => {
    void popover.open();
  }, [popover]);

  // Placed once, so a scroll of the page or of anything around the swatch closes it
  useEffect(() => {
    const onScroll = (event: Event) => {
      if (event.target instanceof Node && root.current?.contains(event.target)) return;
      popover.close();
    };
    window.addEventListener("scroll", onScroll, true);
    // UI SDK places the popover again in the frame after a resize, so the box forgotten here is read afresh there
    window.addEventListener("resize", spot.forget);
    return () => {
      window.removeEventListener("scroll", onScroll, true);
      window.removeEventListener("resize", spot.forget);
    };
  }, [popover, spot]);

  const colourIndex = COLOURS.indexOf(colour);
  const sizeIndex = SIZES.findIndex((s) => s.value === size);
  const shapeIndex = SHAPES.findIndex((s) => s.value === shape);
  // A change made elsewhere (another control, a swap) moves the tab stop to the new choice; the keyboard's own
  // apply already rests there
  const [seen, setSeen] = useState({ colourIndex, sizeIndex, shapeIndex });
  if (seen.colourIndex !== colourIndex || seen.sizeIndex !== sizeIndex || seen.shapeIndex !== shapeIndex) {
    setSeen({ colourIndex, sizeIndex, shapeIndex });
    if (seen.colourIndex !== colourIndex && colourFocus !== colourIndex) setColourFocus(null);
    if (seen.sizeIndex !== sizeIndex && sizeFocus !== sizeIndex) setSizeFocus(null);
    if (seen.shapeIndex !== shapeIndex && shapeFocus !== shapeIndex) setShapeFocus(null);
  }
  const colourStop = colourFocus ?? colourIndex;
  // With no choice checked (a size in pixels), the group's tab stop is its first choice
  const sizeStop = sizeFocus ?? Math.max(sizeIndex, 0);
  const shapeStop = shapeFocus ?? shapeIndex;

  const applyColour = (index: number) => {
    setColourFocus(index);
    setStyle(category, { slot: COLOURS[index] });
    colourButtons.current[index]?.focus({ preventScroll: true });
  };
  const applySize = (index: number) => {
    setSizeFocus(index);
    setStyle(category, { size: SIZES[index].value });
    sizeButtons.current[index]?.focus({ preventScroll: true });
  };
  const applyShape = (index: number) => {
    setShapeFocus(index);
    // The automatic shape is kept as none, so it follows the preset
    setStyle(category, { shape: SHAPES[index].value === auto ? undefined : SHAPES[index].value });
    shapeButtons.current[index]?.focus({ preventScroll: true });
  };

  /** Arrows, Home and End move focus within a group; Space and Enter apply the choice under focus. */
  const radioKeys = (
    event: KeyboardEvent<HTMLButtonElement>,
    index: number,
    count: number,
    buttons: (HTMLButtonElement | null)[],
    setFocus: (index: number) => void,
    apply: (index: number) => void,
  ) => {
    if (event.key === " " || event.key === "Enter") {
      event.preventDefault();
      apply(index);
      return;
    }
    const next = moved(event.key, index, count);
    if (next === null) return;
    event.preventDefault();
    setFocus(next);
    buttons[next]?.focus({ preventScroll: true });
  };

  // A press on the swatch (and the focus it moves there) is left to the swatch's own click, which closes the popover;
  // focus moved there from the keyboard (Shift+Tab) closes it here
  const onSwatch = (event: Event | undefined) => {
    const swatch = anchor?.current;
    if (!swatch || !event) return false;
    const related = event instanceof FocusEvent ? event.relatedTarget : null;
    return [event.target, related].some((node) => node instanceof Node && swatch.contains(node));
  };

  return (
    <Popover
      controller={popover}
      onOpenChange={(open, details) => {
        if (!open && details.source !== "keyboard" && onSwatch(details.event)) details.cancel();
      }}
      onOpenChangeComplete={(open) => {
        if (!open) onClose();
      }}
    >
      <PopoverContent
        ref={root}
        className="gu-root gu-style-popover"
        aria-labelledby={`${ids}-name`}
        anchor={spot}
        side="right"
        align="start"
        sideOffset={GAP}
        collisionPadding={EDGE}
        initialFocus='.gu-style-colour[aria-checked="true"]'
        finalFocus={() => anchor?.current}
        // In <body>, not beside the swatch: a colour change reorders the legend, and moving a shown popover hides it
        container={typeof document === "undefined" ? undefined : document.body}
      >
        <span id={`${ids}-name`} hidden>{`Style of ${category}`}</span>
        <p className="gu-style-popover-title" title={category}>
          {category}
        </p>

        <div className="gu-eyebrow" id={`${ids}-colour`}>
          Colour
        </div>
        <div className="gu-style-colours" role="radiogroup" aria-labelledby={`${ids}-colour`}>
          {COLOURS.map((choice, index) => {
            const checked = choice === colour;
            return (
              <button
                key={String(choice)}
                ref={(el) => {
                  colourButtons.current[index] = el;
                }}
                type="button"
                role="radio"
                className="gu-style-colour"
                data-other={choice === "other" ? "true" : undefined}
                aria-checked={checked}
                aria-label={colourName(choice)}
                title={colourName(choice)}
                tabIndex={index === colourStop ? 0 : -1}
                onClick={() => applyColour(index)}
                onKeyDown={(event) => radioKeys(event, index, COLOURS.length, colourButtons.current, setColourFocus, applyColour)}
              >
                <span
                  className="gu-swatch gu-legend-swatch"
                  data-colour={resolvedColour(choice === "other" ? null : choice, palette)}
                  style={{ "--gu-swatch": swatchColour(choice === "other" ? null : choice, other) } as CSSProperties}
                  aria-hidden="true"
                />
              </button>
            );
          })}
        </div>

        <label className="gu-eyebrow" htmlFor={`${ids}-caption`}>
          Caption
        </label>
        <select
          id={`${ids}-caption`}
          className="gu-style-caption"
          value={style.caption ?? ""}
          onChange={(event) => setStyle(category, { caption: event.target.value || undefined })}
        >
          <option value="">Automatic</option>
          {captions.map((key) => (
            <option key={key} value={key}>
              {key}
            </option>
          ))}
        </select>

        <div className="gu-eyebrow" id={`${ids}-size`}>
          Size
        </div>
        <div className="gu-style-sizes" role="radiogroup" aria-labelledby={`${ids}-size`}>
          {SIZES.map((choice, index) => {
            const checked = choice.value === size;
            return (
              <button
                key={choice.value}
                ref={(el) => {
                  sizeButtons.current[index] = el;
                }}
                type="button"
                role="radio"
                aria-checked={checked}
                aria-label={choice.name}
                title={choice.name}
                tabIndex={index === sizeStop ? 0 : -1}
                onClick={() => applySize(index)}
                onKeyDown={(event) => radioKeys(event, index, SIZES.length, sizeButtons.current, setSizeFocus, applySize)}
              >
                {choice.short}
              </button>
            );
          })}
        </div>

        {shapes && (
          <>
            <div className="gu-eyebrow" id={`${ids}-shape`}>
              Shape
            </div>
            <div className="gu-style-sizes gu-style-shapes" role="radiogroup" aria-labelledby={`${ids}-shape`}>
              {SHAPES.map((choice, index) => (
                <button
                  key={choice.value}
                  ref={(el) => {
                    shapeButtons.current[index] = el;
                  }}
                  type="button"
                  role="radio"
                  aria-checked={choice.value === shape}
                  aria-label={choice.name}
                  title={choice.name}
                  tabIndex={index === shapeStop ? 0 : -1}
                  onClick={() => applyShape(index)}
                  onKeyDown={(event) => radioKeys(event, index, SHAPES.length, shapeButtons.current, setShapeFocus, applyShape)}
                >
                  <span
                    className="gu-swatch gu-legend-swatch"
                    data-shape={choice.value === "circle" ? undefined : choice.value}
                    data-colour={resolvedColour(colour === "other" ? null : colour, palette)}
                    style={{ "--gu-swatch": swatchColour(colour === "other" ? null : colour, other) } as CSSProperties}
                    aria-hidden="true"
                  />
                </button>
              ))}
            </div>
          </>
        )}

        <div className="gu-style-popover-foot">
          <Button
            variant="ghost"
            size="sm"
            onClick={() => {
              // The tab stops go back to the current choices
              setColourFocus(null);
              setSizeFocus(null);
              setShapeFocus(null);
              resetStyle(category);
            }}
          >
            Reset
          </Button>
        </div>
      </PopoverContent>
    </Popover>
  );
}
