import { StrictMode, useEffect, useMemo, useState, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import {
  CategoryProvider,
  DIMENSIONS,
  displayName,
  GraphStage,
  GraphView,
  GraphView3D,
  Menu,
  MenuButton,
  MenuItem,
  MenuPopup,
  NodeDetailsCard,
  pca3,
  PresetPicker,
  PRESETS,
  RelationshipCard,
  ThemeProvider,
  ThemeSwitch,
  ViewCoverContext,
  ViewNote,
  ViewSwitch,
  type Dimension,
  type GraphData,
  type GraphStageProps,
  type GraphView3DApi,
  type GraphView3DProps,
  type GraphViewApi,
  type GraphViewProps,
  type LayoutName,
  type MainView,
  type Point3,
  type CustomPreset,
} from "../src/index.ts";
import { useAssignFrom } from "../src/colour/CategoryProvider.tsx";
import { engineStart, lastEngineTiming, type EngineTiming } from "../src/graph/layout.ts";
// The plain-JS build for a page that refuses WebAssembly, as an app opts into it: the CSP spec lays out on it
import "../src/js-engine.ts";
import { researchGraph } from "../tests/fixtures/research.ts";
import { boxGraph, communitiesGraph, largeGraph, oneGraph, starGraph } from "./graphs.ts";
import "./demo.css";
import { CitiesPart } from "./cities.tsx";
import { PathPart } from "./path.tsx";
import { SelectPart } from "./select.tsx";
import { TimelinePart } from "./timeline.tsx";

// The kit's test page. It routes by query string, so the end-to-end tests open one case at a time:
//   ?part=graph            (default) GraphView on the research fixture (48 nodes), kosmeo classic, with a view switch
//                          (Graph, Table); &dimension=2d|2.5d|3d puts it on GraphStage, writing a switch back to the URL
//   ?part=graph3d          the same, opening on 3D, under StrictMode; window.__gu.workers counts the web workers started
//                          and still running, window.__gu.remount() mounts the 3D view afresh; &given=1 places the nodes
//                          at a PCA of made-up vectors; &toggles=1 adds the Edges and Labels switches (in 2D: Labels)
//   ?part=details          the first relationship's card, or with &node=1 the hub's full properties; &sheet=1 as a sheet
//   ?part=plain            GraphView on a plain graph: 12 nodes by id alone, 14 edges by their ends alone (one pair twice)
//   ?part=path             the path between nodes selected one by one (path.tsx)
//   ?part=cities           nodes at their location, on the map and the globe (cities.tsx)
//   ?part=timeline         the timeline under the stage, over the dated research graph (timeline.tsx)
//   ?part=presets          the default graph with a PresetPicker in the header driving the ThemeProvider, its list
//                          the kit's five presets and an app's own (Reversed: kosmeo's category colours the other way)
//   ?part=select           the kit's Select inside a UI SDK Field without its own label, disabled, and by aria-label (select.tsx)
//   &theme=dark|light      the theme when none is stored
//   &preset=<name>         one of the kit's presets on the ThemeProvider (default kosmeo)
//   &nodes=N&edges=M       a generated clustered graph (&gen=communities: a planted partition) instead of the fixture
//   &sample=star           a lab and ten people in a star; &home=1 the home look (surface, sans captions, no arrows)
//   &sample=box            six nodes given in a 620 by 400 viewBox, filling it to its corners (layout given)
//   &arrive=1              the running note first, then the graph arrives: the view's renderer starts with it
//   &layout=NAME           a kosmeo preset, circular, random or given; any other name is sent to kosmeo, which refuses it
//   &cap=MS                the layout time limit (0: none); &natural=0 stretches a small graph to the stage;
//                          &earlystart=0 starts kosmeo after the renderer took the graph in
//   &interact=1            box select, pinning, context menu, double click and connect, each pushed to window.__gu.events;
//                          &highlight=TEXT, &hide=Label (comma-separated, null for Other) and &connect=<node id>
//   &legend=1              the legend's hide toggles and fold, held here; &hide= and &folded=1 their first state
//   &tools=1, &note=TEXT   the app's tools float (Find and Layout) and its note float
//   &meter=1               the line at the stage's foot on how the layout ran
//   &cover=N               N pixels at the bottom of the stage covered, as by a drawer; window.__gu.cover(n) changes it
//   &layers=Types|auto     the 2.5D view: those node types, comma-separated (or kosmeo's pick), on the lower layer
//   &flat=1                the view in a container with no height, as an app that gives it none
// window.__gu.rerun() shows a fresh copy of the graph, run() does so after a running note, show("one" | "star" |
// "research") swaps that graph in, expand(id, n) adds n new neighbours around a node, edit(id) adds one without a layout

declare global {
  interface Window {
    /** Demo only: the views' APIs and what they reported, for the end-to-end tests. */
    __gu?: Partial<GraphViewApi> & {
      selected?: string | null;
      events?: unknown[];
      rerun?(): void;
      run?(): void;
      show?(answer: Answer): void;
      expand?(id: string, count?: number): void;
      edit?(id: string): void;
      three?: GraphView3DApi;
      /** The positions the 3D view had when it called onReady. */
      firstPositions?: [string, Point3][];
      remount?(): void;
      workers?: { created: number; live: number };
      /** Covers n pixels at the bottom of the stage, as a drawer that opens (n > 0) or folds (0). */
      cover?(n: number): void;
      /** Where the last kosmeo run's time went, and on which backend. */
      engineTiming?(): EngineTiming | null;
    };
  }
}

type Answer = "one" | "star" | "research";

const params = new URLSearchParams(location.search);
const part = params.get("part") ?? "graph";
const flat = params.get("flat") === "1";
const theme = params.get("theme") === "light" ? "light" : "dark";
const preset = (Object.keys(PRESETS) as (keyof typeof PRESETS)[]).find((name) => name === params.get("preset")) ?? "kosmeo";
const cover = Number(params.get("cover")) || 0;
const nodes = Number(params.get("nodes") ?? 0);
const edges = Number(params.get("edges") ?? 0);
const capMs = params.has("cap") ? Number(params.get("cap")) : undefined;
const boxed = params.get("sample") === "box";
const layout = (params.get("layout") ?? (boxed ? "given" : undefined)) as LayoutName | undefined;
const hidden = params
  .get("hide")
  ?.split(",")
  .map((h) => (h === "null" ? null : h));
if (params.get("earlystart") === "0") engineStart.early = false;

window.__gu = { engineTiming: () => lastEngineTiming };

const report = (event: unknown) => {
  window.__gu = { ...window.__gu, events: [...(window.__gu?.events ?? []), event] };
};
const select = (id: string | null) => {
  window.__gu = { ...window.__gu, selected: id };
};

const ANSWERS: Record<Answer, () => GraphData> = { one: oneGraph, star: starGraph, research: researchGraph };
const firstGraph = (): GraphData =>
  nodes > 0
    ? params.get("gen") === "communities"
      ? communitiesGraph(nodes, edges)
      : largeGraph(nodes, edges)
    : params.get("sample") === "star"
      ? starGraph()
      : boxed
        ? boxGraph()
        : researchGraph();

/** ?tools=1, ?note= and ?meter=1: the app's tools float and note, and the meter. */
const floats: { tools?: ReactNode; note?: ReactNode; meter?: boolean } = {
  tools: params.has("tools") ? (
    <>
      <input className="demo-find" aria-label="Find" placeholder="Find" />
      <Menu>
        <MenuButton size="sm">Layout</MenuButton>
        <MenuPopup>
          <MenuItem>Force</MenuItem>
          <MenuItem>Circle</MenuItem>
        </MenuPopup>
      </Menu>
    </>
  ) : undefined,
  note: params.get("note") ?? undefined,
  meter: params.has("meter"),
};

/** The interaction props of ?interact=1, each reporting to window.__gu.events. */
function useInteraction(): Partial<GraphViewProps> {
  const [connectFrom, setConnectFrom] = useState(params.get("connect"));
  if (!params.has("interact")) return {};
  return {
    onSelectMany: (ids, by, edges) => report({ type: "selectMany", ids, by, edges }),
    onPin: (id) => report({ type: "pin", id }),
    onContextMenu: (target, point) => report({ type: "contextMenu", target, point }),
    onDoubleClick: (target) => report({ type: "doubleClick", target }),
    highlight: params.get("highlight") ?? undefined,
    hiddenCategories: hidden,
    connectFrom,
    onConnect: (source, target) => {
      report({ type: "connect", source, target });
      setConnectFrom(null);
    },
    onConnectCancel: () => {
      report({ type: "connectCancel" });
      setConnectFrom(null);
    },
  };
}

/** The graph with `count` new papers the node `id` authored. */
function grow(graph: GraphData, id: string, count: number): GraphData {
  const ids = Array.from({ length: count }, (_, k) => `${id}-${graph.nodes.length + k}`);
  return {
    nodes: [...graph.nodes, ...ids.map((n) => ({ id: n, labels: ["Paper"], properties: { title: n } }))],
    edges: [...graph.edges, ...ids.map((n) => ({ id: `${n}-authored`, type: "AUTHORED", source: id, target: n, properties: {} }))],
  };
}

/** The graph with the node `id` marked as edited, as a property change. */
function edited(graph: GraphData, id: string): GraphData {
  return { ...graph, nodes: graph.nodes.map((n) => (n.id === id ? { ...n, properties: { ...n.properties, edited: true } } : n)) };
}

/** ?given=1: each node at the PCA of a made-up 8-dimensional vector, as a vector space would place it. */
function givenPositions(graph: GraphData): Map<string, Point3> {
  const vectors = graph.nodes.map((_, i) => Array.from({ length: 8 }, (_, d) => Math.sin(i * 1.7 + d * 0.9) * (8 - d)));
  const points = pca3(vectors);
  return new Map(graph.nodes.map((n, i) => [n.id, points[i]]));
}

type Shown = { graph: GraphData; anchorId: string | null; relayout: "auto" | "none" };

function Main() {
  const [{ graph, anchorId, relayout }, setShown] = useState<Shown>(() => ({ graph: firstGraph(), anchorId: null, relayout: "auto" }));
  const [running, setRunning] = useState(params.has("arrive"));
  useEffect(() => {
    if (!params.has("arrive")) return;
    const arrive = setTimeout(() => setRunning(false), 50);
    return () => clearTimeout(arrive);
  }, []);
  const [view, setView] = useState<MainView>(part === "graph3d" ? "3d" : "graph");
  const [mount, setMount] = useState(0);
  const interaction = useInteraction();
  // ?legend=1: the legend's hide toggles and fold, held here as an app would
  const [hiddenNow, setHiddenNow] = useState(hidden ?? []);
  const [folded, setFolded] = useState(params.has("folded"));
  // ?toggles=1: the 3D view's Edges and Labels switches and the 2D view's Labels switch, held here as an app would
  const [showEdges, setShowEdges] = useState(true);
  const [showLabels, setShowLabels] = useState(true);
  const [dimension, setDimension] = useState(() => DIMENSIONS.find((d) => d === params.get("dimension")) ?? null);
  const given = useMemo(() => (params.has("given") ? givenPositions(graph) : undefined), [graph]);

  useEffect(() => {
    const fresh = (): Shown => ({ graph: firstGraph(), anchorId: null, relayout: "auto" });
    window.__gu = {
      ...window.__gu,
      rerun: () => setShown(fresh()),
      run: () => {
        setRunning(true);
        setTimeout(() => {
          setShown(fresh());
          setRunning(false);
        }, 0);
      },
      show: (answer) => setShown({ graph: ANSWERS[answer](), anchorId: null, relayout: "auto" }),
      expand: (id, count = 6) => setShown((s) => ({ graph: grow(s.graph, id, count), anchorId: id, relayout: "auto" })),
      edit: (id) => setShown((s) => ({ graph: edited(grow(s.graph, id, 1), id), anchorId: null, relayout: "none" })),
      remount: () => setMount((m) => m + 1),
    };
  }, []);

  const legend: Partial<GraphViewProps> = params.has("legend")
    ? {
        hiddenCategories: hiddenNow,
        onToggleCategory: (c) => setHiddenNow((h) => (h.includes(c) ? h.filter((x) => x !== c) : [...h, c])),
        legendFolded: folded,
        onLegendFoldChange: setFolded,
      }
    : {};
  const shared: GraphStageProps["view"] = {
    placeholder: running ? <ViewNote kind="note" message="Running the query." /> : null,
    layoutCapMs: capMs,
    ...(params.get("natural") === "0" ? { fitNatural: false } : {}),
    anchorId,
    relayout,
    ...interaction,
    ...legend,
    ...floats,
    ...(params.has("home") ? { stage: "surface" as const, labelFont: "sans" as const, arrows: false } : {}),
    ...(boxed ? { viewBox: { width: 620, height: 400 } } : {}),
    ...(params.has("toggles") ? { showLabels, onShowLabelsChange: setShowLabels } : {}),
    onReady: (api) => {
      window.__gu = {
        ...window.__gu,
        graph: api?.graph,
        sigma: api?.sigma,
        focusTarget: api?.focusTarget,
        settled: api?.settled,
        layoutState: api?.layoutState,
        screenOf: api?.screenOf,
        drawing: api?.drawing,
        unpin: api?.unpin,
        fit: api?.fit,
      };
    },
    onSelect: select,
  };
  const shared3d: Omit<GraphView3DProps, "nodes" | "edges" | "layout" | "hide"> = {
    ...floats,
    ...(params.has("toggles") ? { showEdges, showLabels, onShowEdgesChange: setShowEdges, onShowLabelsChange: setShowLabels } : {}),
    onReady: (api) => {
      window.__gu = { ...window.__gu, three: api, firstPositions: [...api.positions()] };
    },
    onSelect: select,
  };
  const pickDimension = (d: Dimension) => {
    setDimension(d);
    params.set("dimension", d);
    history.replaceState(null, "", `?${params}`);
  };
  // &flat=1: every view, the dimension switch too, in a container with no height
  const frame = (node: ReactNode) => (flat ? <div className="demo-flat">{node}</div> : node);
  const hide = params.has("layers") ? (params.get("layers") === "auto" ? ("auto" as const) : { node: params.get("layers")!.split(",") }) : undefined;

  return (
    <div className={`demo-canvas demo-main demo-main-${view}`}>
      {view === "table" ? (
        <p className="demo-table">
          {graph.nodes.length} nodes, {graph.edges.length} relationships
        </p>
      ) : view === "3d" ? (
        frame(<GraphView3D key={mount} nodes={graph.nodes} edges={graph.edges} positions={given} {...shared3d} />)
      ) : dimension ? (
        frame(
          <GraphStage
            nodes={graph.nodes}
            edges={graph.edges}
            dimension={dimension}
            onDimensionChange={pickDimension}
            layout={layout}
            view={shared}
            view3d={shared3d}
          />,
        )
      ) : (
        frame(<GraphView nodes={graph.nodes} edges={graph.edges} layout={layout} hide={hide} {...shared} />)
      )}
      {/* 3D is a view of its own on ?part=graph3d only: on ?part=graph the dimension switch (&dimension=) offers it */}
      <ViewSwitch value={view} onChange={setView} views={part === "graph3d" ? ["graph", "3d", "table"] : ["graph", "table"]} />
    </div>
  );
}

// ?part=graph3d: count the workers, so the tests can tell that a StrictMode mount starts one layout, and that it ends
if (part === "graph3d" && typeof Worker === "function") {
  const counts = { created: 0, live: 0 };
  window.__gu.workers = counts;
  window.Worker = class extends Worker {
    #done = false;
    constructor(...args: ConstructorParameters<typeof Worker>) {
      super(...args);
      counts.created++;
      counts.live++;
    }
    terminate() {
      if (!this.#done) counts.live--;
      this.#done = true;
      super.terminate();
    }
  };
}

/** ?part=details: the first relationship's card, or with &node=1 the hub's full properties; &sheet=1 as on a phone. */
function Details() {
  const graph = useMemo(() => researchGraph(), []);
  useAssignFrom(graph);
  const [open, setOpen] = useState(true);
  const name = (id: string) => displayName(graph.nodes.find((n) => n.id === id)!);
  const [hub] = graph.nodes;
  const [edge] = graph.edges;
  const place = { anchor: { x: 120, y: 140 }, sheet: params.has("sheet"), onClose: () => setOpen(false) };
  return (
    <div className="demo-canvas gu-graph">
      {/* A stand-in for GraphView's focus target, where the card returns focus */}
      <div className="gu-graph-focus" tabIndex={0} role="group" aria-label="Graph canvas" />
      <button type="button" className="gu-button gu-button-secondary" onClick={() => setOpen(true)}>
        Open the card
      </button>
      {open &&
        (params.has("node") ? (
          <NodeDetailsCard
            {...place}
            name={displayName(hub)}
            labels={hub.labels}
            node={hub}
            properties={{ ...hub.properties, _schema: true, city: "Rotterdam", a_longer_property_key: "kept whole in the sheet" }}
            hideUnderscored
          />
        ) : (
          <RelationshipCard
            {...place}
            type={edge.type}
            from={name(edge.source)}
            to={name(edge.target)}
            properties={{ since: 2018, order: 1, share: 0.42, _internal: "hidden" }}
            hideUnderscored
          />
        ))}
    </div>
  );
}

// ?part=plain: no labels, properties, ids or types, as an app may give a graph
const PLAIN_NODES = Array.from({ length: 12 }, (_, i) => ({ id: `v${i}` }));
const PLAIN_EDGES = [
  ...PLAIN_NODES.map((n, i) => ({ source: n.id, target: PLAIN_NODES[(i + 1) % 12].id })),
  { source: "v0", target: "v6" },
  { source: "v0", target: "v6" },
];

function Plain() {
  return (
    <div className="demo-canvas demo-main">
      <GraphView
        nodes={PLAIN_NODES}
        edges={PLAIN_EDGES}
        onReady={(api) => {
          window.__gu = { ...window.__gu, graph: api?.graph, sigma: api?.sigma, settled: api?.settled };
        }}
      />
    </div>
  );
}

/** ?part=presets: an app's own preset, listed after the kit's five. */
const APP_PRESETS: Record<string, CustomPreset> = {
  Reversed: {
    name: "Reversed",
    dark: { data: [...PRESETS.kosmeo.dark.data].reverse() as typeof PRESETS.kosmeo.dark.data },
    light: { data: [...PRESETS.kosmeo.light.data].reverse() as typeof PRESETS.kosmeo.dark.data },
  },
};

function Demo({ picker }: { picker?: ReactNode }) {
  return (
    <div className="gu-root demo">
      <header className="demo-top">
        <span className="demo-name">kosmeo-view</span>
        <span className="demo-part">{part}</span>
        <span className="demo-spacer" />
        {picker}
        <ThemeSwitch />
      </header>
      {part === "details" ? (
        <Details />
      ) : part === "plain" ? (
        <Plain />
      ) : part === "path" ? (
        <PathPart />
      ) : part === "cities" ? (
        <CitiesPart />
      ) : part === "timeline" ? (
        <TimelinePart />
      ) : part === "select" ? (
        <SelectPart />
      ) : part === "graph3d" ? (
        <StrictMode>
          <Main />
        </StrictMode>
      ) : (
        <Main />
      )}
    </div>
  );
}

function Covered({ children }: { children: ReactNode }) {
  const [covered, setCovered] = useState(cover);
  useEffect(() => void (window.__gu = { ...window.__gu, cover: setCovered }), []);
  return <ViewCoverContext.Provider value={covered}>{children}</ViewCoverContext.Provider>;
}

/** The page's ThemeProvider, its preset held here: the URL's, or (?part=presets) the one the picker chose. */
function Root() {
  const [chosen, setChosen] = useState<string>(preset);
  const picker = part === "presets" ? <PresetPicker value={chosen} onChange={setChosen} presets={APP_PRESETS} size="sm" /> : null;
  return (
    <ThemeProvider defaultTheme={theme} preset={APP_PRESETS[chosen] ?? (chosen as keyof typeof PRESETS)}>
      <CategoryProvider>
        <Covered>
          <Demo picker={picker} />
        </Covered>
      </CategoryProvider>
    </ThemeProvider>
  );
}

createRoot(document.getElementById("root")!).render(<Root />);
