/** Stage 2. The road, a bridge in the wind, and an alley on two wheels. */
import { clamp, ease } from "../core/math.js";
import { newState, say, checkpoint, hurt, fall, pick, BARS } from "../core/stage.js";
import { Track, newCar, driveCar, touching, SEG } from "./road.js";

export const par = 100;

/** Built once: the road does not change, only the van's place on it. */
export const track = new Track();
const mark = {};
const here = () => track.length;
track.add(34).add(38, 0.9, 10).add(8).add(38, -1.1, -14).add(10).add(30, 1.3, 6);
mark.traffic = here();
track.add(26, 0, 4).add(34, -1.2, -8).add(12);
mark.hairpin1 = here();
track.add(30, 3.3).add(24, 0, 8);
mark.hairpin2 = here();
track.add(30, -3.5, -8).add(22);
mark.bridge = here();
track.add(8, 0, 0, { width: 0.72 }).add(4, 0, 0, { width: 0.55 });
mark.deck = here();
track.add(26, 0, 0, { width: 0.42, bridge: true })
  .add(30, 0.35, 0, { width: 0.42, bridge: true })
  .add(30, -0.4, 0, { width: 0.42, bridge: true });
mark.land = here();
track.add(26);
mark.ramp = here();
track.add(6, 0, 3, { ramp: true });
mark.alley = here();
track.add(150, 0, -3, { alley: true });
mark.exit = here();
track.add(16).add(34, 1.2, 8).add(28, -1.3, -8).add(30, 0.8, 4).add(30, -0.9, -4);
mark.brake = here();
track.add(30, 0, 0, { works: true });
mark.edge = here();
track.add(40, 0, 0, { gone: true });
export const MARK = mark;

export const ALLEY_SPEED = 44;
/**
 * The slits, as the lean each one needs: 0.5 is the phone turned about 22
 * degrees. Three to the right, then the van drops onto its other wheels.
 */
export const SLITS = [0.5, 0.36, 0.64, -0.5, -0.36, -0.64].map((lean, i) => ({
  z: mark.alley + 135 + i * 96 + (i > 2 ? 34 : 0),
  lean,
}));
export const slack = (input) => (input.digital ? 0.36 : 0.22);

/** Trails of data to collect, laid along the line worth driving. */
const BITS = [];
const trail = (z, n, from, to = from) => {
  for (let i = 0; i < n; i++) BITS.push({ z: z + i * 11, x: from + ((to - from) * i) / Math.max(1, n - 1) });
};
trail(120, 8, 0, 0.5);
trail(330, 9, 0.5, -0.5);
trail(560, 8, -0.5, 0.45);
trail(mark.traffic + 60, 7, -0.45);
trail(mark.traffic + 200, 8, 0.4, -0.4);
trail(mark.hairpin1 + 40, 7, 0.6);
trail(mark.hairpin2 + 40, 7, -0.6);
trail(mark.deck + 40, 9, 0, 0);
trail(mark.deck + 240, 9, 0.1, -0.1);
trail(mark.exit + 90, 9, 0.5, -0.2);
trail(mark.exit + 330, 10, -0.5, 0.5);

const CARS = [
  [mark.traffic + 90, 0.45], [mark.traffic + 170, -0.5], [mark.traffic + 260, 0.1],
  [mark.hairpin1 + 175, -0.45], [mark.hairpin2 - 30, 0.4],
  [mark.exit + 150, -0.45], [mark.exit + 260, 0.45], [mark.exit + 380, 0], [mark.exit + 520, -0.5],
];

export function create(seed = 1) {
  const s = newState(seed, {
    car: newCar(),
    mode: "road",
    lean: 0,
    slit: 0,
    gust: 0,
    wind: 0,
    bits: BITS.map(() => true),
    cars: CARS.map(([z, x], i) => ({ z, x, v: 0, kind: i % 3, home: x })),
    lifts: [{ z: mark.hairpin2 + 190, x: 0, on: true }, { z: mark.exit + 40, x: 0, on: true }],
    zone: "",
  });
  s.stats.bitsMax = BITS.length + SLITS.length * 2;
  checkpoint(s);
  return s;
}

export const bitAt = (i) => BITS[i];

function enter(s, zone) {
  if (s.zone === zone) return;
  s.zone = zone;
  say(s, "zone", { zone });
}

export function step(s, input, dt) {
  const c = s.car;
  const seg = track.at(c.z);

  if (s.mode === "stop") {
    // The road is out. Good brakes stop short of it; the van stops anyway.
    c.v = Math.max(0, c.v - 60 * dt);
    c.z += c.v * dt;
    c.wheel = ease(c.wheel, 0, 6, dt);
    if (c.v === 0) s.done = true;
    return;
  }

  if (s.mode === "tilt") {
    alley(s, input, dt);
    return;
  }

  if (c.z > mark.hairpin1 - 130 && c.z < mark.hairpin1) enter(s, "brake");
  else if (c.z >= mark.deck && c.z < mark.land) enter(s, "bridge");
  else if (c.z >= mark.brake) enter(s, "works");
  else if (seg.width === 1 && s.zone !== "brake") enter(s, "road");

  s.wind = 0;
  if (seg.bridge) {
    // Long slow gusts with a lull between, so there is a rhythm to lean into.
    s.gust += dt;
    const g = Math.sin(s.gust * 0.9) * 0.7 + Math.sin(s.gust * 2.3 + 1) * 0.3;
    s.wind = g * 0.34;
    s.stats.steadyT += dt;
    s.stats.steady += Math.min(1, Math.abs(c.x) / seg.width) * dt;
  }

  const off = driveCar(c, input, seg, dt, { wind: s.wind });
  if (seg.bridge && Math.abs(c.x) > seg.width + 0.07) {
    fall(s, "edge");
    return;
  }
  if (off) {
    say(s, "verge");
    if (Math.abs(c.x) > 1.55) {
      c.x = Math.sign(c.x) * 1.5;
      if (c.v > 30 && hurt(s, "rail")) c.v *= 0.5;
    }
  }

  if (s.cpAt !== "bridge" && c.z >= mark.bridge && c.z < mark.deck) {
    s.cpAt = "bridge";
    s.gust = 0;
    checkpoint(s);
    say(s, "check");
  }
  if (s.slit === 0 && c.z >= mark.ramp + SEG * 4) {
    s.mode = "tilt";
    s.cpAt = "alley";
    s.lean = 0;
    s.slit = 0;
    c.z = mark.alley;
    checkpoint(s);
    say(s, "check");
    enter(s, "alley");
    return;
  }

  for (const o of s.cars) {
    // They keep moving, or the road would be full of parked cars, but only
    // once they are near enough to be seen.
    if (o.z - c.z < 260 && o.z - c.z > -40) {
      o.v = ease(o.v, 24, 1, dt);
      o.z += o.v * dt;
      const t = track.at(o.z);
      o.x = clamp(o.home, -t.width * 0.7, t.width * 0.7);
      if (o.z > mark.bridge - 60 && o.z < mark.exit) o.z = -1e4;
      if (o.z > mark.brake - 40) o.z = -1e4;
    }
    if (touching(c, o) && s.safe <= 0) {
      hurt(s, "crash");
      c.v *= 0.42;
      c.x += c.x >= o.x ? 0.24 : -0.24;
      o.z += 12;
      o.v = 40;
    }
  }
  collect(s);

  if (c.z >= mark.brake && c.v < 1 && input.brake > 0) {
    say(s, "stopped");
    s.stoppedShort = true;
    s.done = true;
  } else if (c.z > mark.edge - 34) {
    s.mode = "stop";
    say(s, "skid");
  }
}

function collect(s) {
  const c = s.car;
  BITS.forEach((b, i) => {
    if (s.bits[i] && touching(c, b, 0.32, 3)) {
      s.bits[i] = false;
      pick(s);
      say(s, "bit");
    }
  });
  for (const l of s.lifts) {
    if (l.on && touching(c, l, 0.5, 3)) {
      l.on = false;
      s.bars = Math.min(BARS, s.bars + 1);
      say(s, "bar");
    }
  }
}

function alley(s, input, dt) {
  const c = s.car;
  c.v = ease(c.v, ALLEY_SPEED, 2, dt);
  c.x = ease(c.x, 0, 4, dt);
  c.wheel = ease(c.wheel, 0, 6, dt);
  c.z += c.v * dt;
  // The van leans exactly as far as the phone does, a moment later.
  s.lean = ease(s.lean, clamp(input.x, -1, 1), 11, dt);

  const next = SLITS[s.slit];
  if (next && c.z >= next.z) {
    s.slit++;
    if (Math.abs(s.lean - next.lean) > slack(input)) {
      hurt(s, "scrape");
    } else {
      pick(s, 2);
      say(s, "through", { exact: Math.abs(s.lean - next.lean) < 0.08 });
    }
    if (s.slit === 3) say(s, "flip");
  }
  if (c.z >= mark.exit) {
    s.mode = "road";
    s.cpAt = "exit";
    s.lean = 0;
    enter(s, "road");
    checkpoint(s);
    say(s, "check");
  }
}
