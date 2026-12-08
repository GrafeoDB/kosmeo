import type { ComponentProps } from "react";
import { Tooltip } from "./Tooltip.js";

export type ButtonVariant = "primary" | "secondary" | "ghost" | "danger";

export interface ButtonProps extends ComponentProps<"button"> {
  /** `danger` is outlined in the destructive colour, never a red fill. */
  variant?: ButtonVariant;
  /** `sm` is the 24px button for table rows and section actions; the default is the 28px control. */
  size?: "md" | "sm";
  /**
   * Why it is disabled, read only while `disabled`: the button then stays focusable (`aria-disabled`), ignores
   * clicks, Enter and Space, and shows the reason as its tooltip and description, on a press too (a tap has no
   * hover). Pass it whether or not the button is disabled, so the button stays the same element and keeps focus when
   * `disabled` changes. An `aria-describedby` given as well replaces the reason as the description.
   */
  disabledReason?: string;
}

/** The shared button: 28px, the control radius, four looks. */
export function Button({ variant = "secondary", size = "md", type = "button", className, disabled, disabledReason, onClick, ...rest }: ButtonProps) {
  const classes = ["gu-button", `gu-button-${variant}`, size === "sm" ? "gu-button-sm" : null, className].filter(Boolean).join(" ");
  if (!disabledReason) return <button type={type} className={classes} disabled={disabled} onClick={onClick} {...rest} />;
  return (
    <Tooltip content={disabledReason} disabled={!disabled} openOnPress>
      <button
        type={type}
        className={classes}
        aria-disabled={disabled ? "true" : undefined}
        {...rest}
        // Disabled, a press does nothing (a submit button's included) but show the reason
        onClick={disabled ? (event) => event.preventDefault() : onClick}
      />
    </Tooltip>
  );
}
