import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Button } from "../page/Button.js";
import type { ViewNotes } from "../graph/texts.js";
import { findPath, pathEdges, withAnswer, type FindPathAnswer, type FindPathRequest, type PathEdge, type PathNode } from "./index.js";

// The database, asked through onFindPath for this selection: pending, its answer (legs not connected at all), or why not
type Asked = { key: string; before: (number | null)[] } & ({ state: "pending" } | { state: "done"; none: boolean[] } | { state: "failed"; message: string });

export interface PathOf {
  /** The graph the path searches: the nodes and relationships the view shows. */
  searched: { nodes: readonly PathNode[]; edges: readonly (PathEdge & { id: string })[] };
  /** The nodes selected one by one, in selection order; a path needs 2 or more. */
  picked: readonly string[];
  directed: boolean;
  /** Whether the view's graph holds every picked node: a graph without one aborts the question. */
  present: boolean;
  onFindPath?(request: FindPathRequest): Promise<FindPathAnswer>;
  nameOf(id: string): string;
  texts: ViewNotes;
}

/**
 * The path between nodes selected one by one, as both views draw it: the legs that connect lit (`match`), the note's
 * lines and its "Find in the database" button, the nodes in order for P and Shift+P (`walk`), and each picked node's
 * badge. One search for 2D and 3D, so a selection lights the same nodes and relationships in either.
 */
export function usePath({ searched, picked, directed, present, onFindPath, nameOf, texts }: PathOf) {
  const pickedKey = picked.length >= 2 ? JSON.stringify([picked, directed]) : null;
  const loaded = useMemo(
    () => (pickedKey === null ? null : findPath(searched, picked, { directed })),
    // eslint-disable-next-line react-hooks/exhaustive-deps -- pickedKey is picked's content and directed
    [searched, pickedKey],
  );
  const [asked, setAsked] = useState<Asked | null>(null);
  const ask = asked !== null && asked.key === pickedKey ? asked : null;
  const asking = useRef<AbortController | null>(null);
  // A new selection, a graph without one of its nodes, or unmount aborts the question; a late answer is dropped
  useEffect(() => () => asking.current?.abort(), [pickedKey, present]);
  const askDatabase = () => {
    if (!onFindPath || loaded === null || pickedKey === null) return;
    asking.current?.abort();
    const controller = new AbortController();
    asking.current = controller;
    const [key, before] = [pickedKey, loaded.legs.map((one) => one.hops)];
    setAsked({ key, before, state: "pending" });
    onFindPath({ ids: [...picked], directed, signal: controller.signal }).then(
      (answer) => {
        if (!controller.signal.aborted) setAsked({ key, before, state: "done", none: before.map((_, i) => answer.legs[i] === null) });
      },
      (error: unknown) => {
        if (!controller.signal.aborted) setAsked({ key, before, state: "failed", message: error instanceof Error ? error.message : String(error) });
      },
    );
  };
  const path = loaded !== null && ask?.state === "done" ? withAnswer(loaded, ask.none) : loaded;
  // The legs that connect are lit, the rest fades
  const match = useMemo(() => {
    const legs = path?.legs.filter((one) => one.status === "connected") ?? [];
    if (legs.length === 0) return null;
    return {
      nodes: [...new Set(legs.flatMap((one) => one.path))],
      edges: [...new Set(legs.flatMap((one) => pathEdges(searched.edges, one.path, directed)))],
    };
  }, [path, searched, directed]);
  // The path's nodes in order, for the screen reader and for P and Shift+P: the legs that connect, one after the other
  const walk = useMemo(() => {
    const ids: string[] = [];
    for (const one of path?.legs ?? []) for (const id of one.status === "connected" ? one.path : []) if (ids[ids.length - 1] !== id) ids.push(id);
    return ids;
  }, [path]);
  // What the note says of the path, leg by leg, and of the database's answer
  const lines =
    path === null
      ? []
      : [
          path.legs
            .map((one, i) => {
              const [from, to] = [nameOf(one.from), nameOf(one.to)];
              if (one.status === "not-connected") return texts.pathNotConnected(from, to);
              if (one.status !== "connected") return texts.pathNotLoaded(from, to);
              if (ask?.state !== "done") return texts.pathHops(one.hops!, from, to);
              const said = texts.pathDatabase(one.hops!, ask.before[i]);
              return path.legs.length > 1 ? `${from} to ${to}: ${said}` : said;
            })
            .join("; "),
          ...(ask?.state === "pending" ? [texts.pathPending] : ask?.state === "failed" ? [texts.pathFailed(ask.message)] : []),
        ];
  const badges =
    path === null
      ? []
      : picked.map((id, i) => {
          const one = path.legs[i - 1];
          return { id, text: i === 0 ? texts.pathStart : one.status === "connected" ? texts.pathBadge(one.hops!) : texts.pathNone };
        });
  // The note's lines, the first with the path's nodes for a screen reader, for the view's live region
  const note: ReactNode = lines.map((line, i) => (
    <p key={i} className="gu-float gu-graph-path-note">
      {line}
      {i === 0 && walk.length > 1 ? <span className="gu-sr-only"> {texts.pathNodes(walk.map(nameOf))}</span> : null}
    </p>
  ));
  // Beside the note, not in it: the live region says what changed, not the button
  const askButton: ReactNode =
    onFindPath && path !== null && ask?.state !== "pending" && ask?.state !== "done" ? (
      <div className="gu-float gu-graph-path-ask">
        <Button size="sm" variant="ghost" onClick={askDatabase}>
          {texts.pathFind}
        </Button>
      </div>
    ) : null;
  return { path, match, walk, lines, badges, note, askButton };
}
