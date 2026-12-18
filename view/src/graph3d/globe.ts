// The globe under located nodes in 3D: what hides its far side, its grid, and the room the other nodes get above it
import { BufferAttribute, BufferGeometry, LineBasicMaterial, LineSegments, Line3, Mesh, MeshBasicMaterial, SphereGeometry, Vector3 } from "three";
import type { Globe } from "../location/places.js";
import { toGlobe } from "../location/project.js";
import type { Point3 } from "./space.js";

/** The step between the meridians and parallels, and the length of a straight piece of one, in degrees. */
const GRID_STEP = 10;
const PIECE = 5;
/** The ball lies a little under the ground, so its flat faces never cover a node or the grid on it. */
const GROUND = 0.99;
/** How much of what is behind the ball it covers. */
const COVER = 0.75;

/** The globe's meshes: draw both. The ball hides what is drawn after it and fades the nodes behind it. */
export function drawGlobe({ centre, radius }: Globe): { ball: Mesh<SphereGeometry, MeshBasicMaterial>; grid: LineSegments<BufferGeometry, LineBasicMaterial> } {
  const points: number[] = [];
  for (let longitude = -180; longitude < 180; longitude += PIECE) {
    for (let latitude = -90; latitude < 90; latitude += PIECE) {
      const here = toGlobe(longitude, latitude);
      if (longitude % GRID_STEP === 0) points.push(...here, ...toGlobe(longitude, latitude + PIECE));
      if (latitude % GRID_STEP === 0) points.push(...here, ...toGlobe(longitude + PIECE, latitude));
    }
  }
  const lines = new BufferGeometry().setAttribute("position", new BufferAttribute(new Float32Array(points), 3));
  const ball = new Mesh(new SphereGeometry(GROUND, 96, 48), new MeshBasicMaterial({ transparent: true, opacity: COVER }));
  const grid = new LineSegments(lines, new LineBasicMaterial({ transparent: true }));
  for (const part of [ball, grid]) {
    part.position.set(...centre);
    part.scale.setScalar(radius);
  }
  // Before the relationships, which the ball then hides where they pass behind it
  [ball.renderOrder, grid.renderOrder] = [-2, -1];
  return { ball, grid };
}

const sight = new Line3();
const middle = new Vector3();
const nearest = new Vector3();

/** Whether the globe is between the camera and a point. */
export function isBehind({ centre, radius }: Globe, camera: Vector3, point: Vector3): boolean {
  middle.set(...centre);
  return sight.set(camera, point).closestPointToPoint(middle, true, nearest).distanceTo(middle) < radius * GROUND;
}

/** Where a node without a location goes: in its direction from the Earth's centre, at least `unit` above the ground. */
export function aboveGround(point: Point3, { centre, radius }: Globe, unit: number): Point3 {
  const from = nearest.set(...point).sub(middle.set(...centre));
  // As far from the ground as the layout put it, halved: below the ground counts as above it
  const height = unit + Math.abs(from.length() - radius) / 2;
  return from
    .setLength(radius + height)
    .add(middle)
    .toArray();
}
