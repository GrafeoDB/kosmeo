import { createTooltipController, Tooltip as Root, TooltipContent, TooltipTrigger } from "@ui-sdk/react/tooltip";
import { useEffect, useRef, useState, type ReactElement, type ReactNode } from "react";

export interface TooltipProps {
  /** The hint: a few words of plain text, as a tooltip cannot be focused. */
  content: ReactNode;
  /** The control it describes; it must pass its props and ref on to its element, as the package's controls do. */
  children: ReactElement;
  /** Where it opens; it flips when there is no room. Default `"top"`. */
  side?: "top" | "bottom" | "left" | "right";
  /**
   * `"label"` names the control with the hint (an icon button whose hint is its name); `"description"` adds it as the
   * control's description. Default: the name of a control without one, otherwise its description.
   */
  type?: "label" | "description";
  /**
   * Off: it neither opens nor describes the control. Switch it with the control's state rather than leaving the
   * Tooltip out, so the control stays the same element and keeps focus.
   */
  disabled?: boolean;
  /**
   * A press on the control (a tap included, which has no hover) opens it, and the next press, an outside press or
   * Escape closes it: for a control disabled with a reason, whose press does nothing else.
   */
  openOnPress?: boolean;
}

/**
 * A short hint on hover and on keyboard focus; Escape hides it and leaves focus on the control. It is in the page
 * from the start, so a screen reader reads it as the control's description (or name) before it opens.
 */
export function Tooltip({ content, children, side = "top", type, disabled = false, openOnPress = false }: TooltipProps) {
  // Only a tooltip a press opens needs a controller; the others stay idle until hovered or focused
  const [controller] = useState(() => (openOnPress ? createTooltipController() : undefined));
  // Whether a press opened it: a press closes only that one, not one hover or focus opened (UI SDK's toggleable rule)
  const byPress = useRef(false);
  useEffect(() => {
    if (disabled) controller?.close();
  }, [disabled, controller]);
  const press = () => {
    if (!controller) return;
    if (!controller.isOpen()) {
      byPress.current = true;
      void controller.open();
    } else if (byPress.current) controller.close();
  };
  return (
    // With openOnPress the press handler below is the only one: closing on press as well would undo it
    <Root
      type={type}
      disabled={disabled}
      controller={controller}
      closeOnPress={!openOnPress}
      onOpenChange={(open) => {
        if (!open) byPress.current = false;
      }}
    >
      {/* In the capture phase: the control's own click handler may cancel the event, which skips the tooltip's */}
      <TooltipTrigger render={children} onClickCapture={controller && !disabled ? press : undefined} />
      {/* Kept while off, so what the control points at is there and the tree stays the same: empty as a description,
          whole as a label, which still names it */}
      <TooltipContent className="gu-root gu-tooltip" side={side} sideOffset={6} collisionPadding={8}>
        {disabled && type !== "label" ? null : content}
      </TooltipContent>
    </Root>
  );
}
