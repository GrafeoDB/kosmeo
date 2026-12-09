// node --test scripts/orbit.test.ts
import { test } from "node:test";
import assert from "node:assert/strict";
// @ts-ignore: the site's 3D view is plain JavaScript in docs/, with no types of its own
import { VIEW, sphere, turn, drag, zoomBy, fitAt } from "../docs/assets/orbit.js";
import { oblique } from "./gallery.ts";

test("turn at VIEW matches the gallery's oblique", () => {
  const pos = new Float32Array([1, 2, 3, -1, 0, 2, 0, -2, -1]);
  const s = sphere(pos), out = turn(pos, { ...VIEW, zoom: 1 }, s, 200, 200, 0, new Float32Array(9));
  const k = 100 / s.r;
  for (let i = 0; i < 3; i++) {
    const [x, y, z] = oblique([pos[i * 3], pos[i * 3 + 1], pos[i * 3 + 2]], s.c);
    assert.ok(Math.abs(out[i * 3] - (100 + x * k)) < 1e-3, `x of ${i}`);
    assert.ok(Math.abs(out[i * 3 + 1] - (100 - y * k)) < 1e-3, `y of ${i}`);
    assert.ok(Math.abs(out[i * 3 + 2] - (z / s.r + 1) / 2) < 1e-6, `depth of ${i}`);
  }
});

test("the drawing stays inside its box at any turn", () => {
  const pos = new Float32Array([5, 0, 0, -5, 0, 0, 0, 5, 0, 0, -5, 0, 0, 0, 5, 0, 0, -5]);
  const s = sphere(pos);
  for (const yaw of [0, 0.7, 1.2, 3]) {
    const out = turn(pos, { yaw, pitch: 0.4, zoom: 1 }, s, 300, 200, 10, new Float32Array(18));
    for (let i = 0; i < 6; i++) {
      assert.ok(out[i * 3] >= 10 - 1e-3 && out[i * 3] <= 290 + 1e-3, `x of ${i} at yaw ${yaw}`);
      assert.ok(out[i * 3 + 1] >= 10 - 1e-3 && out[i * 3 + 1] <= 190 + 1e-3, `y of ${i} at yaw ${yaw}`);
    }
  }
});

test("a single point sits in the middle", () => {
  const out = turn(new Float32Array([4, 4, 4]), { ...VIEW, zoom: 1 }, sphere(new Float32Array([4, 4, 4])), 100, 60, 5, new Float32Array(3));
  assert.deepEqual(Array.from(out.slice(0, 2)), [50, 30]);
});

test("pitch and zoom clamp", () => {
  assert.ok(drag({ ...VIEW, zoom: 1 }, 0, 1e6).pitch <= (89 * Math.PI) / 180);
  assert.ok(drag({ ...VIEW, zoom: 1 }, 0, -1e6).pitch >= (-89 * Math.PI) / 180);
  assert.equal(drag({ yaw: 0, pitch: 0, zoom: 1 }, 10, 0).yaw, 0.1);
  assert.equal(zoomBy({ ...VIEW, zoom: 1 }, 100).zoom, 4);
  assert.equal(zoomBy({ ...VIEW, zoom: 1 }, 0.01).zoom, 0.5);
});

test("fill scales the drawing and leaves the depth", () => {
  const pos = new Float32Array([1, 2, 3, -1, 0, 2, 0, -2, -1]), s = sphere(pos);
  const one = turn(pos, { ...VIEW, zoom: 1 }, s, 200, 200, 0, new Float32Array(9));
  const two = turn(pos, { ...VIEW, zoom: 1 }, { ...s, fill: 2 }, 200, 200, 0, new Float32Array(9));
  for (let i = 0; i < 3; i++) {
    assert.ok(Math.abs(two[i * 3] - 100 - 2 * (one[i * 3] - 100)) < 1e-3);
    assert.equal(two[i * 3 + 2], one[i * 3 + 2]);
  }
});

test("fitAt fills the box at the view it is given", () => {
  const pos = new Float32Array([5, 0, 0, -5, 0, 0, 0, 1, 0, 0, -1, 0]), view = { yaw: 0, pitch: 0, zoom: 1 };
  const s = fitAt(pos, view, 300, 200, 10), out = turn(pos, view, s, 300, 200, 10, new Float32Array(12));
  let x0 = Infinity, x1 = -Infinity;
  for (let i = 0; i < 4; i++) { x0 = Math.min(x0, out[i * 3]); x1 = Math.max(x1, out[i * 3]); }
  // wide and flat: the width is the limit, and the drawing spans it
  assert.ok(Math.abs(x0 - 10) < 1e-3 && Math.abs(x1 - 290) < 1e-3, `${x0} ${x1}`);
});
