import { createRoot } from "react-dom/client";
import { GraphView } from "../src/index.ts";

// A ring of 30 nodes with five chords: fixed, so a test has one picture to hold
const nodes = Array.from({ length: 30 }, (_, i) => ({ id: `n${i}`, labels: [i % 2 ? "Even" : "Odd"], properties: { name: `Node ${i}` } }));
const ring = nodes.map((_, i) => ({ id: `r${i}`, type: "NEXT", source: `n${i}`, target: `n${(i + 1) % 30}`, properties: {} }));
const chords = [0, 6, 12, 18, 24].map((i) => ({ id: `c${i}`, type: "ACROSS", source: `n${i}`, target: `n${(i + 15) % 30}`, properties: {} }));

createRoot(document.getElementById("root")!).render(<GraphView nodes={nodes} edges={[...ring, ...chords]} />);
