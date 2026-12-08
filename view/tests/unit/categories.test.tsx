import { act, cleanup, render } from "@testing-library/react";
import { readFileSync } from "node:fs";
import path from "node:path";
import { useEffect } from "react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { CategoryProvider, useCategories, type GraphData, type LabelStyles } from "../../src/index.js";
import { useAssignFrom } from "../../src/colour/CategoryProvider.js";
import { DARK } from "../../src/theme/palette.js";

afterEach(cleanup);

const res = (labels: string[]): GraphData => ({
  edges: [],
  nodes: labels.map((l, i) => ({ id: `${l}${i}`, labels: [l], properties: {} })),
});

describe("CategoryProvider", () => {
  it("an app's own part feeds and reads the categories the views use, through the entry's hooks", async () => {
    const entry = await import("../../src/index.js");
    let views!: ReturnType<typeof useCategories>;
    let part: ReturnType<typeof entry.useOptionalCategories> = null;
    // As a results table does: its result's categories in, then read back
    function Table({ result }: { result: GraphData }) {
      entry.useAssignFrom(result);
      part = entry.useOptionalCategories();
      return null;
    }
    // As the graph views read them
    function View() {
      views = useCategories();
      return null;
    }
    render(
      <CategoryProvider>
        <Table result={res(["Person", "Paper", "Paper"])} />
        <View />
      </CategoryProvider>,
    );
    expect(part).toBe(views);
    expect([views.registry.slot("Paper"), views.registry.slot("Person")]).toEqual([0, 1]);
    cleanup();
    // Without a provider: null, and feeding a result is no change
    render(<Table result={res(["Person"])} />);
    expect(part).toBeNull();
  });

  it("assignFrom keeps colours stable across reruns", () => {
    let api!: ReturnType<typeof useCategories>;
    function Probe() {
      api = useCategories();
      return null;
    }
    render(
      <CategoryProvider>
        <Probe />
      </CategoryProvider>,
    );
    const v0 = api.version;
    act(() => api.assignFrom(res(["A", "A", "B"])));
    const a = api.registry.slot("A");
    const b = api.registry.slot("B");
    expect(a).toBe(0);
    expect(b).toBe(1);
    act(() => api.assignFrom(res(["C", "C", "C", "C", "B"])));
    expect(api.registry.slot("A")).toBe(a);
    expect(api.registry.slot("B")).toBe(b);
    expect(api.registry.slot("C")).toBe(2);
    expect(api.version).toBe(v0 + 2);
  });

  it("assignFrom with the same result again changes nothing, so version moves once", () => {
    let api!: ReturnType<typeof useCategories>;
    function Probe() {
      api = useCategories();
      return null;
    }
    render(
      <CategoryProvider>
        <Probe />
      </CategoryProvider>,
    );
    const v0 = api.version;
    const r = res(["A", "B"]);
    act(() => api.assignFrom(r));
    act(() => api.assignFrom(r));
    act(() => api.assignFrom(res(["A", "B"])));
    expect(api.version).toBe(v0 + 1);
  });

  it("assignFrom moves version for a new property key on a known category", () => {
    let api!: ReturnType<typeof useCategories>;
    function Probe() {
      api = useCategories();
      return null;
    }
    render(
      <CategoryProvider>
        <Probe />
      </CategoryProvider>,
    );
    act(() => api.assignFrom(res(["A"])));
    const v1 = api.version;
    act(() => api.assignFrom({ edges: [], nodes: [{ id: "a", labels: ["A"], properties: { age: 3 } }] }));
    expect(api.version).toBe(v1 + 1);
    expect(api.propertyKeys("A")).toEqual(["age"]);
  });

  it("a new scope loads its styles and starts a fresh registry, without remounting the subtree", () => {
    const mounts = vi.fn();
    const onStylesChange = vi.fn();
    const seen: { api?: ReturnType<typeof useCategories> } = {};
    function Probe() {
      seen.api = useCategories();
      useEffect(() => mounts(), []);
      return null;
    }
    const ui = (scope: string, initialStyles: LabelStyles) => (
      <CategoryProvider scope={scope} initialStyles={initialStyles} onStylesChange={onStylesChange}>
        <Probe />
      </CategoryProvider>
    );
    const { rerender } = render(ui("movies", { Person: { slot: 3, caption: "name" } }));
    act(() => seen.api!.assignFrom(res(["Movie", "Person"])));
    expect(seen.api!.registry.slot("Person")).toBe(3);
    expect(seen.api!.registry.slot("Movie")).not.toBeNull();

    rerender(ui("social", { Person: { slot: 5 } }));
    expect(seen.api!.styles).toEqual({ Person: { slot: 5 } });
    expect(seen.api!.registry.slot("Person")).toBe(5);
    // The other database's labels are gone with its registry
    expect(seen.api!.registry.slot("Movie")).toBeNull();
    expect(mounts).toHaveBeenCalledTimes(1);
    // Loading a scope is not a change the app needs to store
    expect(onStylesChange).not.toHaveBeenCalled();

    // The same scope with another styles object changes nothing: initialStyles is read when the scope starts
    rerender(ui("social", { Person: { slot: 1 } }));
    expect(seen.api!.registry.slot("Person")).toBe(5);
  });

  it("a style set after a scope change builds on the new scope's styles and registry, not the old one's", () => {
    const onStylesChange = vi.fn();
    const seen: { api?: ReturnType<typeof useCategories> } = {};
    function Probe() {
      seen.api = useCategories();
      return null;
    }
    const ui = (scope: string, initialStyles: LabelStyles) => (
      <CategoryProvider scope={scope} initialStyles={initialStyles} onStylesChange={onStylesChange}>
        <Probe />
      </CategoryProvider>
    );
    const { rerender } = render(ui("movies", { Person: { slot: 3, caption: "name" }, Movie: { size: "large" } }));
    act(() => seen.api!.assignFrom(res(["Movie", "Person"])));
    rerender(ui("social", { Person: { slot: 5 } }));
    act(() => seen.api!.assignFrom(res(["Person", "Post"])));

    act(() => seen.api!.setStyle("Person", { caption: "handle" }));
    // The old scope's Person caption and Movie size are not carried over
    expect(onStylesChange).toHaveBeenLastCalledWith({ Person: { slot: 5, caption: "handle" } });
    expect(seen.api!.styles).toEqual({ Person: { slot: 5, caption: "handle" } });

    // A colour change swaps within the new registry: Post takes Person's slot 5 and Person Post's old one
    const postSlot = seen.api!.registry.slot("Post");
    act(() => seen.api!.setStyle("Post", { slot: 5 }));
    expect(seen.api!.registry.slot("Post")).toBe(5);
    expect(seen.api!.registry.slot("Person")).toBe(postSlot);
    expect(seen.api!.registry.slot("Movie")).toBeNull();
  });

  it("a new scope ignores the result still on screen from the old one", () => {
    // The parts colour from their result as it renders; the scope changes before the new database's result arrives
    function Part({ result }: { result: GraphData }) {
      useAssignFrom(result);
      return null;
    }
    const seen: { api?: ReturnType<typeof useCategories> } = {};
    function Probe() {
      seen.api = useCategories();
      return null;
    }
    const movies = res(["Movie", "Movie", "Person"]);
    const social = res(["Person", "Company", "Company", "Company"]);
    const ui = (scope: string, result: GraphData) => (
      <CategoryProvider scope={scope}>
        <Part result={result} />
        <Probe />
      </CategoryProvider>
    );
    const { rerender } = render(ui("movies", movies));
    expect(seen.api!.registry.slot("Movie")).toBe(0);
    rerender(ui("social", movies));
    // The old database's labels take no slot in the new scope
    expect(seen.api!.registry.slot("Movie")).toBeNull();
    expect(seen.api!.registry.slot("Person")).toBeNull();
    rerender(ui("social", social));
    // The new database's own result colours from the first slot, largest first
    expect(seen.api!.registry.slot("Company")).toBe(0);
    expect(seen.api!.registry.slot("Person")).toBe(1);
    // Back on movies, the result kept for it (a tab's cached result) colours again
    rerender(ui("movies", movies));
    expect(seen.api!.registry.slot("Movie")).toBe(0);
    expect(seen.api!.registry.slot("Company")).toBeNull();
  });

  it("a reset after a reload (stored slot, every slot handed out) gives the label a real slot, not Other", () => {
    let api!: ReturnType<typeof useCategories>;
    function Probe() {
      api = useCategories();
      return null;
    }
    // Eight labels, as Pied Piper has; Person's slot came back from storage
    const labels = ["Person", "Company", "Product", "Investor", "Event", "Place", "Device", "Repo"];
    render(
      <CategoryProvider initialStyles={{ Person: { slot: 3 } }}>
        <Probe />
      </CategoryProvider>,
    );
    act(() => api.assignFrom(res(labels.flatMap((l, i) => Array<string>(10 - i).fill(l)))));
    expect(api.registry.slot("Person")).toBe(3);
    const others = labels.slice(1);
    const before = others.map((l) => api.registry.slot(l));
    act(() => api.resetStyle("Person"));
    const slot = api.registry.slot("Person");
    expect(slot).not.toBeNull();
    expect(api.registry.colorFor("Person", DARK)).toBe(DARK.data[slot!]);
    expect(api.registry.colorFor("Person", DARK)).not.toBe(DARK.other);
    expect(api.styles.Person).toBeUndefined();
    // Every other label keeps its own slot, and Person takes the one they leave free
    expect(others.map((l) => api.registry.slot(l))).toEqual(before);
    expect(before).not.toContain(null);
    expect([...before, slot].sort()).toEqual([0, 1, 2, 3, 4, 5, 6, 7]);
  });

  it("throws without a provider", () => {
    function Bad() {
      useCategories();
      return null;
    }
    expect(() => render(<Bad />)).toThrow();
  });
});

describe("CategoryProvider docs", () => {
  // The doc block right above a declaration is the one the published types carry
  const source = readFileSync(path.resolve(import.meta.dirname, "../../src/colour/CategoryProvider.tsx"), "utf8");
  const docOf = (declaration: string) => new RegExp(String.raw`/\*\*((?:(?!\*/)[\s\S])*)\*/\s*` + declaration + String.raw`\b`).exec(source)?.[1] ?? "";

  it("the component carries its own doc, and start() its own", () => {
    expect(docOf("export function CategoryProvider")).toMatch(/Holds one registry/);
    expect(docOf("function start")).toMatch(/stored slots applied/);
    expect(docOf("function start")).not.toMatch(/Holds one registry/);
  });
});
