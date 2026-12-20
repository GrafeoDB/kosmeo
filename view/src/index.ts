import "./kosmeo-view.css";

// The graph views: 2D and 2.5D (GraphView), 3D (GraphView3D) and both behind one switch (GraphStage), over `nodes`
// and `edges`, with the parts they draw with

export { graphData, mergeGraph } from "./graph/data.js";
export type { EdgeInput, GraphData, GraphEdge, GraphInput, GraphNode, NodeInput } from "./graph/data.js";
export { categoryOf, displayName, relationshipName } from "./graph/display.js";
export type { CaptionOf, CategoryOf, RelationshipCaptionOf } from "./graph/display.js";
export { OTHER_LABEL, VIEW_NOTES } from "./graph/texts.js";
export type { ViewNotes } from "./graph/texts.js";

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
// Hop distance and the path between nodes, over the loaded graph
export { findPath, pathEdges, pathStatus, withAnswer } from "./path/index.js";
export type { FindPathAnswer, FindPathRequest, PathEdge, PathLeg, PathNode, PathOptions, PathResult, PathStatus } from "./path/index.js";
// A graphology graph as the views take it
export { fromGraphology } from "./graphology.js";
export type { FromGraphologyOptions, GraphologyGraph } from "./graphology.js";

export { buildGraph, legendEntries, nodeSize, paintGraph, seedPosition } from "./graph/model.js";
export type { EdgeTone, GraphLook, LegendEntry } from "./graph/model.js";
export type { DensityLook, Drawing } from "./graph/density.js";
export { NODE_SHAPES } from "./graph/shapes.js";
export type { NodeShape } from "./graph/shapes.js";
export { GraphView } from "./graph/GraphView.js";
export type { GraphShown } from "./graph/shown.js";
// Where a node is: Grafeo's point values as a view's `positionOf` takes them
export { locationOf, pointOf, pointText, type GraphPoint } from "./location/point.js";
export type { PositionOf } from "./location/places.js";
export { Timeline, type TimelineProps } from "./timeline/Timeline.js";
export type { GraphMatch, GraphViewApi, GraphViewProps, LayoutEngineOptions } from "./graph/GraphView.js";
export type { HiddenType, HideChoice } from "./graph/layers.js";
// A derived relationship (2.5D) is told apart by this, for the card an app opens from onSelect
export { derivedEdgeOf } from "./graph/layers.js";
export { viewBoxFrame } from "./graph/fit.js";
export type { BoxCaption, Float as StageFloat } from "./graph/fit.js";
export type { LayoutName } from "./graph/layouts.js";
export type { EnginePreset, LayoutFallback } from "./graph/layout.js";
export type { LayoutRan, LayoutStopped } from "./graph/engine-run.js";
export { layoutPositions } from "./graph/layout.js";
export { matchesHighlight, neighbourhood, nodesInBox, nodesInPolygon } from "./graph/interaction.js";
export type { GraphTarget } from "./graph/interaction.js";
export { GraphMenu } from "./graph/GraphMenu.js";
export type { GraphAction, GraphMenuProps } from "./graph/GraphMenu.js";
export { NodePopover } from "./graph/NodePopover.js";
export type { NodePopoverProps } from "./graph/NodePopover.js";
export { EDGE_PICKING_MAX } from "./graph/gestures.js";
export { PropertyList } from "./graph/PropertyList.js";
export type { PropertyListProps } from "./graph/PropertyList.js";
export { DerivedRelationshipCard, NodeDetailsCard, RelationshipCard } from "./graph/DetailsCards.js";
export type { DerivedRelationshipCardProps, DetailsCardPlace, NodeDetailsCardProps, RelationshipCardProps } from "./graph/DetailsCards.js";
export { Legend } from "./graph/Legend.js";
export type { LegendProps } from "./graph/Legend.js";
export { ZoomControls } from "./graph/ZoomControls.js";
export type { ZoomControlsProps } from "./graph/ZoomControls.js";
export { ViewSwitch } from "./graph/ViewSwitch.js";
export type { MainView, ViewSwitchProps } from "./graph/ViewSwitch.js";
export { GraphStage } from "./graph/GraphStage.js";
export type { GraphStageProps } from "./graph/GraphStage.js";
export { DimensionSwitch, DIMENSIONS } from "./graph/DimensionSwitch.js";
export type { Dimension, DimensionSwitchProps } from "./graph/DimensionSwitch.js";
export { HIDE_PRESETS, threeDName, twoDName } from "./graph3d/names.js";
export { GraphView3D } from "./graph3d/GraphView3D.js";
export type { GraphView3DApi, GraphView3DProps } from "./graph3d/GraphView3D.js";
export type { Point3 } from "./graph3d/space.js";
export { pca3 } from "./graph3d/pca.js";
export { isTap, PICK_RADIUS, pickNearest } from "./graph3d/pick.js";
export type { ScreenPoint } from "./graph3d/pick.js";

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
