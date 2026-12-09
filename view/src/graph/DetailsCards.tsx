import { AnchoredCard, type CardPlacement } from "../page/AnchoredCard.js";
import type { GraphNode } from "./data.js";
import { NodeLabels } from "./NodePopover.js";
import { PropertyList, type PropertyListProps } from "./PropertyList.js";

/** Where a details card opens and what it does on close, as for AnchoredCard. */
export type DetailsCardPlace = CardPlacement & {
  /** Called once it has closed: Escape, a click outside, focus leaving, or Close on a sheet. */
  onClose(): void;
  /** Where focus goes on close; default the element that opened the card, or when that is gone, the graph nearest the anchor. */
  returnFocus?: () => HTMLElement | null;
};

type Listed = Pick<PropertyListProps, "properties" | "hideUnderscored" | "formatCell">;

export type RelationshipCardProps = DetailsCardPlace &
  Listed & {
    /** The relationship type; empty names the card Relationship. */
    type: string;
    /** The ends, by the names the graph shows. */
    from: string;
    to: string;
  };

/**
 * A relationship's card: its type, "from A to B" and every property. Read only, so it takes focus itself and its
 * title is read out on arrival.
 */
export function RelationshipCard({ type, from, to, properties, hideUnderscored, formatCell, ...place }: RelationshipCardProps) {
  return (
    <AnchoredCard
      {...place}
      title={type || "Relationship"}
      header={<p className="gu-eyebrow">Relationship</p>}
      description={`from ${from} to ${to}`}
      className="gu-relationship-card"
      initialFocus="card"
    >
      <PropertyList properties={properties} hideUnderscored={hideUnderscored} formatCell={formatCell} />
    </AnchoredCard>
  );
}

export type DerivedRelationshipCardProps = DetailsCardPlace & {
  /** The ends and the node on the lower layer the relationship goes through, by the names the graph shows. */
  from: string;
  to: string;
  via: string;
};

/**
 * A derived relationship's card (2.5D, `derivedEdgeOf`): drawn thin and light where a path ran through a node on the lower
 * layer, it has no properties of its own, so the card names its ends and the node it goes through. Read only.
 */
export function DerivedRelationshipCard({ from, to, via, ...place }: DerivedRelationshipCardProps) {
  return (
    <AnchoredCard
      {...place}
      title={`Through ${via}`}
      header={<p className="gu-eyebrow">Derived relationship</p>}
      description={`from ${from} to ${to}, through ${via} on the lower layer`}
      className="gu-relationship-card"
      initialFocus="card"
    />
  );
}

export type NodeDetailsCardProps = DetailsCardPlace &
  Listed & {
    /** The node's name, as the graph shows it (`displayName`). */
    name: string;
    labels: string[];
    /** The node itself: its header then shows the node's category as the views do (the CategoryProvider's `categoryOf`). */
    node?: GraphNode;
  };

/** A node's full properties (NodePopover shows six), its label chips above its name. Read only, so it takes focus itself. */
export function NodeDetailsCard({ name, labels, node, properties, hideUnderscored, formatCell, ...place }: NodeDetailsCardProps) {
  return (
    <AnchoredCard {...place} title={name} header={<NodeLabels labels={labels} node={node} />} className="gu-node-details-card" initialFocus="card">
      <PropertyList properties={properties} hideUnderscored={hideUnderscored} formatCell={formatCell} />
    </AnchoredCard>
  );
}
