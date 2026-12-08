import type { GraphEdge, GraphNode } from "./data.js";

const NAME_KEYS = ["name", "title", "label"];

/**
 * The first non-empty string among the name, title and label properties, else the id: for an http(s) IRI, its local
 * name (its fragment, else its path's last segment, never its query), the whole IRI when that is empty.
 */
export function displayName(node: GraphNode): string {
  for (const key of NAME_KEYS) {
    const v = node.properties[key];
    if (typeof v === "string" && v.trim() !== "") return v;
  }
  // Scheme and host, then the path, the query and the fragment; kept as written, where URL would percent-encode them
  const iri = /^https?:\/\/[^/?#]*([^?#]*)(?:\?[^#]*)?(?:#(.*))?$/i.exec(node.id);
  if (!iri) return node.id;
  const [, path, fragment] = iri;
  const local = fragment || path.slice(path.lastIndexOf("/") + 1);
  return local === "" ? node.id : local;
}

/**
 * A relationship as it is read out: its type and both ends, "WORKS_AT, Richard Hendricks to Pied Piper". An end
 * `nodeOf` does not find is named by its id, and a relationship without a type is "Relationship". The ends are named
 * by `caption` (default `displayName`).
 */
export function relationshipName(edge: GraphEdge, nodeOf: (id: string) => GraphNode | undefined, caption: CaptionOf = displayName): string {
  const end = (id: string) => {
    const node = nodeOf(id);
    return node ? caption(node) : id;
  };
  return `${edge.type || "Relationship"}, ${end(edge.source)} to ${end(edge.target)}`;
}

/** A node's caption, as the views draw and read it out. The default is `displayName`. */
export type CaptionOf = (node: GraphNode) => string;

/** A relationship as it is read out, given a lookup for its ends. The default is `relationshipName` with the provider's caption. */
export type RelationshipCaptionOf = (edge: GraphEdge, nodeOf: (id: string) => GraphNode | undefined) => string;

/** What puts a node in a category: a category name, or null for uncategorised (the "Other" category). */
export type CategoryOf = (node: GraphNode) => string | null;

/** The node's first label, or null when it has none (the "Other" category). The default `CategoryOf`. */
export function categoryOf(node: GraphNode): string | null {
  return node.labels[0] ?? null;
}
