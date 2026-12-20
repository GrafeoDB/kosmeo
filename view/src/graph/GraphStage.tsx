import { useMemo, useState } from "react";
import { graphData, type EdgeInput, type NodeInput } from "./data.js";
import { Menu, MenuButton, MenuGroup, MenuGroupLabel, MenuItem, MenuPopup } from "../page/Menu.js";
import { GraphView3D, type GraphView3DProps } from "../graph3d/GraphView3D.js";
import { twoDName } from "../graph3d/names.js";
import { DimensionSwitch, type Dimension } from "./DimensionSwitch.js";
import { GraphView, type GraphViewProps } from "./GraphView.js";
import { typesOf, type HiddenType, type HideChoice } from "./layers.js";
import type { PositionOf } from "../location/places.js";
import { pointOf } from "../location/point.js";
import type { LayoutName } from "./layouts.js";

const NOTHING = "nothing worth hiding";
/** The settings the switch offers while located nodes are drawn: 2.5D and `hide` do nothing to them. */
const ON_THE_MAP: readonly Dimension[] = ["2d", "3d"];

export interface GraphStageProps {
  /** The graph's nodes, for whichever view shows; null or absent: nothing to show yet. */
  nodes?: NodeInput[] | null;
  /** Its relationships. Give `id` when edges carry a selection, as in GraphView. */
  edges?: EdgeInput[] | null;
  /** "2d" (default), "2.5d" (a type on a lower layer) or "3d". */
  dimension?: Dimension;
  /** With it, the 2D | 2.5D | 3D switch shows in the stage's tools. */
  onDimensionChange?(dimension: Dimension): void;
  /** The layout's 2D name in every dimension; a 3D name ("cone") is read as its 2D one ("tree"). */
  layout?: string;
  /**
   * The types on the lower layer in 2.5D, or behind in 3D, as GraphView's; not read in 2D. Left out, each dimension keeps its own: "auto"
   * in 2.5D, off (null) in 3D.
   */
  hide?: HideChoice | null;
  onHideChange?(hide: HideChoice | null): void;
  /** A line under a type in the hide menu, such as kosmeo's score for it. */
  hideHint?(kind: "node" | "edge", type: string): string | undefined;
  /** As the views': the path between nodes selected one by one follows relationships from source to target only. */
  directed?: boolean;
  /**
   * As the views': where each node is, on the map in 2D and the globe in 3D. While located nodes are drawn, the switch
   * offers 2D and 3D and the hide menu goes: located nodes take no `hide`.
   */
  positionOf?: PositionOf;
  /** As the views': the path's "Find in the database". */
  onFindPath?: GraphViewProps["onFindPath"];
  /** The 2D and 2.5D view's other props. */
  view?: Omit<GraphViewProps, "nodes" | "edges" | "layout" | "hide" | "onHideChange" | "positionOf">;
  /** The 3D view's other props. */
  view3d?: Omit<GraphView3DProps, "nodes" | "edges" | "layout" | "hide" | "positionOf">;
}

/** The first of these types, and how many more: the menu button keeps its width. */
const named = ([first, ...more]: HiddenType[]) => `${first.type}${more.length > 0 ? ` and ${more.length} more` : ""}`;
const choiceOf = (value: string): HideChoice | null =>
  value === "auto" ? "auto" : value.startsWith("node:") ? { node: value.slice(5) } : value.startsWith("edge:") ? { edge: value.slice(5) } : null;

/**
 * The graph in 2D, 2.5D or 3D: GraphView for the first two, GraphView3D for 3D, with the dimension switch and the hide
 * menu at the head of the view's tools. The layout keeps its pick across a switch ("tree" in 2D is "cone" in 3D).
 */
export function GraphStage({
  nodes,
  edges,
  dimension = "2d",
  onDimensionChange,
  layout,
  hide,
  onHideChange,
  hideHint,
  directed,
  positionOf,
  onFindPath,
  view,
  view3d,
}: GraphStageProps) {
  const mapped = positionOf !== undefined;
  // As the views read it: a node is located when its point reads; `.some` stops at the first
  const located = useMemo(
    () => mapped && graphData(nodes ?? [], []).nodes.some((node) => pointOf({ $point: positionOf(node) }) !== null),
    // Read with new nodes only, as the views do, so an inline positionOf doesn't rerun it on every render
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [nodes, mapped],
  );
  // How the app's selection was made, as a view reported it: nodes picked one by one draw a path, a box does not, and
  // 3D draws a 2D box's selection as its one selected node, as before 0.4.1
  const [by, setBy] = useState<"box" | "click" | "lasso">("click");
  const [own, setOwn] = useState<Record<"2.5d" | "3d", HideChoice | null>>({ "2.5d": "auto", "3d": null });
  const hiding = dimension === "2d" ? null : hide !== undefined ? hide : own[dimension];
  const setHide = (next: HideChoice | null) => {
    if (dimension === "2d") return;
    if (hide === undefined) setOwn((o) => ({ ...o, [dimension]: next }));
    onHideChange?.(next);
  };
  // What the last 2.5D or 3D layout hid, for this graph, dimension and choice only
  const [hid, setHid] = useState<{
    nodes: NodeInput[] | null | undefined;
    edges: EdgeInput[] | null | undefined;
    dimension: Dimension;
    hide: string;
    types: HiddenType[];
  } | null>(null);
  const hideKey = JSON.stringify(hiding);
  const types = hid !== null && hid.nodes === nodes && hid.edges === edges && hid.dimension === dimension && hid.hide === hideKey ? hid.types : undefined;
  const nothing = dimension !== "2d" && hiding === "auto" && types?.length === 0;
  const onHideResult = (r: { hidden: HiddenType | null; hiddenTypes: HiddenType[] }) => {
    setHid({ nodes, edges, dimension, hide: hideKey, types: r.hiddenTypes });
    (dimension === "3d" ? view3d : view)?.onHideResult?.(r);
  };

  // 2D and 3D are separate views, so the switch remounts in the other's tools: it takes focus back if it had it
  const [refocus, setRefocus] = useState(false);
  const pickDimension = (next: Dimension) => {
    setRefocus(document.activeElement?.closest(".gu-dimension-switch") != null);
    onDimensionChange?.(next);
  };

  const offered = useMemo(
    () => ({
      node: [...new Set((nodes ?? []).flatMap((n) => (n.labels ?? []).slice(0, 1)))].sort(),
      edge: [...new Set((edges ?? []).flatMap((e) => (e.type ? [e.type] : [])))].sort(),
    }),
    [nodes, edges],
  );
  const chosen = typesOf(hiding);
  const hideName = chosen.length > 0 ? named(chosen) : hiding !== "auto" ? "off" : nothing ? NOTHING : types ? `auto, ${named(types)}` : "auto";

  const hideMenu =
    dimension !== "2d" && !located ? (
      <Menu onAction={(key) => setHide(choiceOf(String(key)))}>
        <MenuButton size="sm">Hide: {hideName}</MenuButton>
        <MenuPopup>
          <MenuItem value="off">off</MenuItem>
          <MenuItem
            value="auto"
            description={
              nothing
                ? `Nothing worth hiding: drawn as ${dimension === "3d" ? "one layer" : "2D"}`
                : "kosmeo picks the type that takes out the most nodes and relationships"
            }
          >
            auto
          </MenuItem>
          {(["node", "edge"] as const).map((kind) =>
            offered[kind].length > 0 ? (
              <MenuGroup key={kind}>
                <MenuGroupLabel>{kind === "node" ? "Node labels" : "Relationship types"}</MenuGroupLabel>
                {offered[kind].map((t) => (
                  <MenuItem key={t} value={`${kind}:${t}`} description={hideHint?.(kind, t)}>
                    {t}
                  </MenuItem>
                ))}
              </MenuGroup>
            ) : null,
          )}
        </MenuPopup>
      </Menu>
    ) : null;

  const appTools = dimension === "3d" ? view3d?.tools : view?.tools;
  const tools =
    onDimensionChange || hideMenu ? (
      <>
        {onDimensionChange ? (
          <DimensionSwitch
            value={located && dimension === "2.5d" ? "2d" : dimension}
            dimensions={located ? ON_THE_MAP : undefined}
            onChange={pickDimension}
            focusOnMount={refocus}
            hints={nothing && dimension === "2.5d" ? { "2.5d": `${NOTHING[0].toUpperCase()}${NOTHING.slice(1)}: drawn as 2D` } : undefined}
          />
        ) : null}
        {hideMenu}
        {appTools}
      </>
    ) : (
      appTools
    );

  const name = layout === undefined ? undefined : twoDName(layout);
  if (dimension === "3d") {
    return (
      <GraphView3D
        {...view3d}
        nodes={nodes}
        edges={edges}
        layout={name}
        hide={hiding}
        positionOf={positionOf}
        tools={tools}
        onHideResult={onHideResult}
        directed={directed}
        onFindPath={onFindPath}
        selectedIds={by === "click" ? view3d?.selectedIds : undefined}
        onSelect={
          view3d?.onSelect
            ? (id) => {
                setBy("click");
                view3d.onSelect!(id);
              }
            : undefined
        }
        onSelectMany={
          view3d?.onSelectMany
            ? (ids, how, edges) => {
                setBy(how);
                view3d.onSelectMany!(ids, how, edges);
              }
            : undefined
        }
      />
    );
  }
  return (
    <GraphView
      {...view}
      nodes={nodes}
      edges={edges}
      layout={name as LayoutName | undefined}
      hide={hiding}
      positionOf={positionOf}
      tools={tools}
      onHideChange={setHide}
      onHideResult={onHideResult}
      directed={directed}
      onFindPath={onFindPath}
      // Wrapped only when given: an onSelect turns on picking relationships
      onSelect={
        view?.onSelect
          ? (id) => {
              setBy("click");
              view.onSelect!(id);
            }
          : undefined
      }
      onSelectMany={
        view?.onSelectMany
          ? (ids, how, edges) => {
              setBy(how);
              view.onSelectMany!(ids, how, edges);
            }
          : undefined
      }
    />
  );
}
