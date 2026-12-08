/**
 * Whether a key pressed at `target` belongs to it, before an app's own shortcut: a text field, editable text, or an
 * element inside a dialog, a menu or a listbox. GraphView's Escape follows the same rule.
 */
export function isEditableTarget(target: EventTarget | null): boolean {
  if (typeof Element === "undefined" || !(target instanceof Element)) return false;
  if (target instanceof HTMLElement && target.isContentEditable) return true;
  return target.closest('input, textarea, select, dialog, [role="dialog"], [role="alertdialog"], [role="menu"], [role="listbox"]') !== null;
}
