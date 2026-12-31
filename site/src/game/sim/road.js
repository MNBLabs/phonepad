/**
 * The road, and a van on it.
 *
 * Distances are metres along the road. Sideways is measured in half-widths of
 * an ordinary road: 0 is the middle, 1 the edge.
 */
import { clamp, ease } from "../core/math.js";

export const SEG = 5;
export const HALF = 7;
export const VMAX = 62;

/** The camera, shared with the picture so that aiming agrees with what is seen. */
export const VIEW = { w: 480, h: 270, horizon: 112, focal: 230, height: 4.4, back: 8 };

/** Where something `ahead` of the van is on the screen, on a straight road. */
export function project(across, up, ahead) {
  const d = Math.max(1, ahead + VIEW.back);
  const k = VIEW.focal / d;
  return { x: VIEW.w / 2 + across * k, y: VIEW.horizon + (VIEW.height - up) * k, k };
}

export class Track {
  segs = [];

  /** `n` pieces, easing into the curve and the hill and out again. */
  add(n, curve = 0, hill = 0, props = {}) {
    const from = this.segs.at(-1)?.y ?? 0;
    for (let i = 0; i < n; i++) {
      const t = (i + 0.5) / n;
      const bend = Math.min(1, Math.min(t, 1 - t) * 4);
      this.segs.push({
        curve: curve * bend * bend * (3 - 2 * bend),
        y: from + hill * (0.5 - 0.5 * Math.cos(Math.PI * t)),
        width: 1,
        ...props,
      });
    }
    return this;
  }

  get length() {
    return this.segs.length * SEG;
  }

  at(z) {
    const n = this.segs.length;
    const i = Math.floor(z / SEG);
    return this.loop ? this.segs[((i % n) + n) % n] : this.segs[clamp(i, 0, n - 1)];
  }
}

export const newCar = () => ({ z: 0, x: 0, v: 0, wheel: 0 });

/** How hard the van can turn, in half-widths a second. */
export const GRIP = 1.95;
/** How hard a curve of 1 throws it outwards at full speed. */
const THROW = 1;

export function driveCar(car, input, seg, dt, { cruise = null, wind = 0, grip = false } = {}) {
  if (cruise !== null) {
    car.v = ease(car.v, cruise, 1.5, dt);
  } else {
    const push = 19 * input.gas * (1 - car.v / (VMAX * 1.04));
    car.v += (push - 40 * input.brake - 2.2 - car.v * 0.035) * dt;
  }
  const off = Math.abs(car.x) > seg.width;
  if (off && car.v > 24) car.v = ease(car.v, 24, 1.8, dt);
  car.v = clamp(car.v, 0, VMAX);

  car.wheel = ease(car.wheel, input.x, 14, dt);
  const s = car.v / VMAX;
  const turn = car.wheel * GRIP * Math.min(1, car.v / 16);
  // With `grip` the van follows the bends itself and keeps the lane it is in.
  car.x += (turn - (grip ? 0 : seg.curve * THROW * s * s) + wind) * dt;
  car.z += car.v * dt;
  return off;
}

export const touching = (car, thing, reach = 0.36, length = 4.5) =>
  Math.abs(thing.z - car.z) < length && Math.abs(thing.x - car.x) < reach;
