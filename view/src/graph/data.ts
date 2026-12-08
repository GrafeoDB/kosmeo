/** A node as the views take it: an id, its labels and properties, and an optional position for a node new in an update. */
export interface GraphNode {
  id: string;
  labels: string[];
  properties: Record<string, unknown>;
  /** Where the graph view puts this node, in graph coordinates, when it is new in an update shown without a layout. */
  position?: { x: number; y: number };
}

/** A relationship as the views take it: an id, its type, both ends by node id, and its properties. */
export interface GraphEdge {
  id: string;
  type: string;
  source: string;
  target: string;
  properties: Record<string, unknown>;
}

/** The nodes and edges of one graph; a query result fits as it is. */
export interface GraphData {
  nodes: GraphNode[];
  edges: GraphEdge[];
}
