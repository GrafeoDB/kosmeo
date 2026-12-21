// kosmeo-view/parts: the kit without its views, for a page that shows no graph: graph data and names, point values,
// themes and presets, label colours and styles, the property list and the page primitives. Loads no graphology, Sigma or
// three.js (the build checks it). The root exports all of it too; the stylesheet is kosmeo-view/style.css.

export { graphData, mergeGraph } from "./graph/data.js";
export type { EdgeInput, GraphData, GraphEdge, GraphInput, GraphNode, NodeInput } from "./graph/data.js";
export { categoryOf, displayName, relationshipName } from "./graph/display.js";
export type { CaptionOf, CategoryOf, RelationshipCaptionOf } from "./graph/display.js";
export { OTHER_LABEL, VIEW_NOTES } from "./graph/texts.js";
export type { ViewNotes } from "./graph/texts.js";
// Where a node is: Grafeo's point values, read, and shown as text
export { locationOf, pointOf, pointText, type GraphPoint } from "./location/point.js";

export type { Palette, Theme } from "./theme/types.js";
export { DARK, LIGHT } from "./theme/palette.js";
export { contrast } from "./theme/contrast.js";
export { readStoredTheme, storeTheme } from "./theme/theme-store.js";
export { ThemeProvider, useTheme } from "./theme/ThemeProvider.js";
export type { ThemeContextValue, ThemeProviderProps } from "./theme/ThemeProvider.js";
export { ThemeSwitch } from "./theme/ThemeSwitch.js";
export { PresetPicker } from "./theme/PresetPicker.js";
export type { PresetPickerProps } from "./theme/PresetPicker.js";

export { CategoryRegistry, countBy, SLOTS } from "./colour/slots.js";
export type { SlotChoice } from "./colour/slots.js";
export { mixOver } from "./colour/mix.js";
export { CategoryProvider, useAssignFrom, useCategories, useOptionalCategories } from "./colour/CategoryProvider.js";
export type { CategoriesValue, CategoryProviderProps } from "./colour/CategoryProvider.js";
export { applyStyles, propertyKeysOf, SIZE_PX } from "./style/label-style.js";
export type { LabelStyle, LabelStyles, NodeSize } from "./style/label-style.js";
export { LabelSwatch } from "./style/LabelSwatch.js";
export type { LabelSwatchProps } from "./style/LabelSwatch.js";
export { LabelStylePopover } from "./style/LabelStylePopover.js";
export type { LabelStylePopoverProps } from "./style/LabelStylePopover.js";
export { LabelChip } from "./style/LabelChip.js";
export type { LabelChipProps } from "./style/LabelChip.js";

// The colour presets by name, and an app's own preset resolved over kosmeo's
export { cssVariables, PRESETS, resolvePreset } from "./presets/index.js";
export type { CustomPreset, CustomSide, Mode, PresetSide, ViewPreset } from "./presets/index.js";

export { PropertyList } from "./graph/PropertyList.js";
export type { PropertyListProps } from "./graph/PropertyList.js";

export { ViewCoverContext, ViewRootContext, VIEW_ROOT_ATTRIBUTE } from "./page/host.js";
export { ViewNote } from "./page/ViewNote.js";
export type { ViewNoteProps } from "./page/ViewNote.js";
export { Button } from "./page/Button.js";
export type { ButtonProps, ButtonVariant } from "./page/Button.js";
export { Tooltip } from "./page/Tooltip.js";
export type { TooltipProps } from "./page/Tooltip.js";
export { Select } from "./page/Select.js";
export type { SelectOption, SelectProps } from "./page/Select.js";
export { AnchoredCard } from "./page/AnchoredCard.js";
export type { AnchoredCardProps, CardPlacement } from "./page/AnchoredCard.js";
export { isEditableTarget } from "./page/editable.js";
export { Menu, MenuButton, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup, MenuSeparator } from "./page/Menu.js";
export type { MenuButtonProps, MenuGroupLabelProps, MenuGroupProps, MenuItemProps, MenuPopupProps, MenuSeparatorProps } from "./page/Menu.js";
