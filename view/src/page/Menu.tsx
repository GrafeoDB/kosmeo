import {
  MenuContent,
  MenuGroup as SdkMenuGroup,
  MenuGroupLabel as SdkMenuGroupLabel,
  MenuItem as SdkMenuItem,
  MenuSeparator as SdkMenuSeparator,
  MenuTrigger,
} from "@ui-sdk/react/menu";
import { useId, type ComponentProps, type CSSProperties, type ReactNode } from "react";
import { useOptionalTheme } from "../theme/ThemeProvider.js";
import type { ButtonProps } from "./Button.js";
import { isSlotContent } from "./slot.js";

type ClassName<S> = string | ((state: S) => string | undefined) | undefined;
type Style<S> = CSSProperties | ((state: S) => CSSProperties | undefined) | undefined;

/** The part's own class first, then the app's (UI SDK also takes a function of the part's state). */
function withClass<S>(own: string, extra: ClassName<S>) {
  const join = (more: string | undefined) => (more ? `${own} ${more}` : own);
  return typeof extra === "function" ? (state: S) => join(extra(state)) : join(extra);
}

/** The preset's tokens first, then the app's own style, which wins (also as a function of the part's state). */
function withTokens<S>(tokens: CSSProperties | undefined, extra: Style<S>) {
  if (!tokens) return extra;
  return typeof extra === "function" ? (state: S) => ({ ...tokens, ...extra(state) }) : { ...tokens, ...extra };
}

export type MenuPopupProps = Omit<ComponentProps<typeof MenuContent>, "finalFocus"> & {
  /**
   * Where focus goes when the menu closes: an element, or a function that finds one (UI SDK's other targets work
   * too). `false` moves it nowhere, for an app that moves focus itself after an item ran. Default: the trigger.
   */
  finalFocus?: ComponentProps<typeof MenuContent>["finalFocus"] | false;
};
export type MenuItemProps = ComponentProps<typeof SdkMenuItem> & {
  /** A muted line under the label, read as the item's description; the label alone stays its name. */
  description?: ReactNode;
};
export type MenuGroupProps = ComponentProps<typeof SdkMenuGroup>;
export type MenuGroupLabelProps = ComponentProps<typeof SdkMenuGroupLabel>;
export type MenuSeparatorProps = ComponentProps<typeof SdkMenuSeparator>;
export type MenuButtonProps = ComponentProps<typeof MenuTrigger> & Pick<ButtonProps, "variant" | "size">;

/**
 * UI SDK's menu trigger in the look of `Button` (default `secondary`, 28px; `size="sm"` is 24px), for a menu's
 * opening button such as Compare. It goes inside UI SDK's `Menu`, before its `MenuPopup`.
 */
export function MenuButton({ variant = "secondary", size = "md", className, ...props }: MenuButtonProps) {
  const own = `gu-button gu-button-${variant}${size === "sm" ? " gu-button-sm" : ""}`;
  return <MenuTrigger {...props} className={withClass(own, className)} />;
}

/**
 * UI SDK's menu content in the package's look, placed as GraphMenu's: below its anchor, start-aligned, 8px from the
 * window edges, in the body (so a clipped app area never cuts it off), and scrolling once it is taller than the room.
 * It goes inside UI SDK's `Menu`, next to its `MenuTrigger` or a controller; each prop can be overridden. A menu a
 * controller opens takes `finalFocus` here as well (the controller's `open()` has no such option).
 */
export function MenuPopup({ className, finalFocus, style, ...props }: MenuPopupProps) {
  // In the body, away from the kit's root: the menu carries the preset's tokens itself, as Select's list does
  const tokens = useOptionalTheme()?.tokens;
  return (
    <MenuContent
      side="bottom"
      align="start"
      collisionPadding={8}
      container={typeof document === "undefined" ? undefined : document.body}
      {...props}
      finalFocus={finalFocus === false ? "none" : finalFocus}
      className={withClass("gu-root gu-menu", className)}
      style={withTokens(tokens, style)}
    />
  );
}

/** A menu item; `destructive` draws it in the destructive colour, and `description` adds a line under the label. */
export function MenuItem({ className, description, children, ...props }: MenuItemProps) {
  const id = useId();
  if (!isSlotContent(description)) {
    return (
      <SdkMenuItem {...props} className={withClass("gu-menu-item", className)}>
        {children}
      </SdkMenuItem>
    );
  }
  // The app's own ids stay: its aria-labelledby names the item, its aria-describedby follows the description
  const { "aria-labelledby": labelledBy, "aria-describedby": describedBy } = props as { "aria-labelledby"?: string; "aria-describedby"?: string };
  return (
    <SdkMenuItem
      {...props}
      aria-labelledby={labelledBy ?? `${id}-label`}
      aria-describedby={[`${id}-description`, describedBy].filter(Boolean).join(" ")}
      className={withClass("gu-menu-item", className)}
    >
      <span className="gu-menu-item-label" id={`${id}-label`}>
        {children as ReactNode}
      </span>
      <span className="gu-menu-item-description" id={`${id}-description`}>
        {description}
      </span>
    </SdkMenuItem>
  );
}

/** Items that belong together, named by a `MenuGroupLabel` inside it. */
export function MenuGroup({ className, ...props }: MenuGroupProps) {
  return <SdkMenuGroup {...props} className={withClass("gu-menu-group", className)} />;
}

/** The small heading of a `MenuGroup`, in the eyebrow style. */
export function MenuGroupLabel({ className, ...props }: MenuGroupLabelProps) {
  return <SdkMenuGroupLabel {...props} className={withClass("gu-eyebrow gu-menu-label", className)} />;
}

/** A hairline between items. */
export function MenuSeparator({ className, ...props }: MenuSeparatorProps) {
  return <SdkMenuSeparator {...props} className={withClass("gu-menu-separator", className)} />;
}

/** UI SDK's `Menu` root, so an app needs no import of UI SDK of its own for a menu in the package's look. */
export { Menu } from "@ui-sdk/react/menu";
