import { createRoot } from "react-dom/client";
import { GraphView } from "../src/index.ts";

// A ring of 30 nodes with five chords: fixed, so the screenshot test has one picture to hold
const nodes = Array.from({ length: 30 }, (_, i) => ({ id: `n${i}` }));
const ring = nodes.map((_, i) => ({ source: `n${i}`, target: `n${(i + 1) % 30}` }));
const chords = [0, 6, 12, 18, 24].map((i) => ({ source: `n${i}`, target: `n${(i + 15) % 30}` }));

createRoot(document.getElementById("root")!).render(<GraphView nodes={nodes} edges={[...ring, ...chords]} seed={7} />);
