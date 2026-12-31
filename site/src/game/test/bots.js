/**
 * Players that are no better than a person.
 *
 * They see the game 100 ms late and can only turn the phone as fast as the
 * hands in the first recorded test did, so a stage they can finish is one that
 * can be finished by tilting a phone.
 */
import { BTN, idle } from "../core/input.js";
import { clamp } from "../core/math.js";
import { advance } from "../core/stage.js";
import * as drive from "../sim/drive.js";
import * as gap from "../sim/gap.js";
import { LANES } from "../sim/jam.js";
import { VMAX } from "../sim/road.js";

/** Full lock to full lock in half a second. */
const TILT_RATE = 4;
const LATE = 0.1;

export function play(stage, bot, { dt = 1 / 120, limit = 400, seed = 1, watch } = {}) {
  const s = stage.create(seed);
  const queue = [];
  const mem = { held: 0, x: 0, t: 0 };
  while (!s.done && s.t < limit) {
    queue.push(bot(s, mem, dt));
    const want = queue.length > LATE / dt ? queue.shift() : idle();
    const i = { ...idle(), ...want };
    mem.x += clamp(i.x - mem.x, -TILT_RATE * dt, TILT_RATE * dt);
    i.x = mem.x;
    i.hit = i.held & ~mem.held;
    mem.held = i.held;
    advance(stage, s, i, dt);
    watch?.(s, i);
    s.events.length = 0;
  }
  return s;
}

export const hotwireBot = (s, m, dt) => {
  if (s.phase === "wires") {
    m.t += dt;
    // Press, let go, press the next.
    const on = m.t % 0.5 > 0.25;
    return { held: on ? 1 << s.order[s.at] : 0 };
  }
  return { gas: s.rev < 0.64 ? 1 : 0 };
};

const lane = (track, car, ahead) => {
  let c = 0;
  for (let i = 1; i <= 6; i++) c += track.at(car.z + (ahead * i) / 6).curve / 6;
  return c;
};

/** Hold a line: enough lock for the bend, and some for being off it. */
const steerTo = (track, car, x) => {
  const v = car.v / VMAX;
  return clamp((lane(track, car, 14) * v * v) / 1.95 + (x - car.x) * 1.5 - car.wheel * 0.05, -1, 1);
};

const dodge = (car, things, reach = 70) => {
  const near = things.filter((o) => o.z > car.z - 2 && o.z < car.z + reach);
  if (!near.length) return 0;
  const free = [-0.62, 0, 0.62].filter((x) => !near.some((o) => Math.abs(o.x - x) < 0.5));
  if (!free.length) return car.x;
  return free.sort((a, b) => Math.abs(a - car.x) - Math.abs(b - car.x))[0];
};

export const driveBot = (s) => {
  const c = s.car;
  if (s.mode === "tilt") return { x: drive.SLITS[s.slit]?.lean ?? 0 };
  const M = drive.MARK;
  if (c.z > M.brake + 20) return { brake: 1, x: steerTo(drive.track, c, 0) };
  const bend = Math.max(...[20, 50, 80, 110].map((d) => Math.abs(drive.track.at(c.z + d).curve)));
  const bridge = c.z > M.bridge - 60 && c.z < M.land;
  const top = bridge ? 34 : Math.min(VMAX, Math.sqrt(1.45 / Math.max(bend, 0.1)) * VMAX);
  const x = bridge ? 0 : dodge(c, s.cars);
  return { x: steerTo(drive.track, c, x), gas: c.v < top ? 1 : 0, brake: c.v > top + 4 ? 0.8 : 0 };
};

export const gapBot = (s, m) => {
  const p = s.who;
  if (s.rope) {
    const r = s.rope;
    m.from = p.x;
    // Let go when the flight ends somewhere worth being.
    const path = gap.flight(r, 184);
    const [x] = path.at(-1);
    const lands = gap.ROOFS.some((q) => q.x > r.x && x > q.x + 4 && x < q.x + q.w * 0.62);
    const meets = gap.ROPES.some(
      (q) => q.x > r.x + 30 && !gap.ROOFS.some((f) => f.x > r.x && f.x < q.x) && path.some(([px, py]) => Math.hypot(px - q.x, py - 16 - q.y - q.len) < 20),
    );
    const near = r.i < 0 && gap.HOOKS.some((h) => h.x > r.x + 30) && x > r.x + 150 && r.a > 0.4;
    return { x: Math.sign(r.w || 1), held: r.w > 0 && (lands || meets || near) ? 1 << BTN.A : 0 };
  }
  const roof = p.on >= 0 ? gap.ROOFS[p.on] : null;
  // The third roof: throw a line instead of jumping. In the air after it, again.
  const next = gap.HOOKS.find((h) => h.x > p.x + 20);
  const from = gap.ROOFS[gap.THROW_ROOF];
  if (p.x > from.x + 50 && next && p.x < gap.HOOKS.at(-1).x) {
    const dx = next.x - s.aim.x;
    const dy = next.y - s.aim.y;
    const on = gap.target(s) >= 0;
    const near = roof && p.x < roof.x + roof.w - 12;
    return {
      x: near ? 1 : 0,
      held: 1 << BTN.LB,
      ax: clamp(dx / 110, -0.35, 0.35),
      ay: clamp(-dy / 110, -0.35, 0.35),
      gas: on && !near ? 1 : 0,
    };
  }
  if (roof) {
    m.from = p.x;
    const edge = p.x > roof.x + roof.w - 14 && p.on < gap.THROW_ROOF;
    return { x: 1, held: edge ? 1 << BTN.A : 0 };
  }
  // In the air: lean if this is not going to come down in the right place.
  const to = [
    ...gap.ROPES.map((r) => [r.x - 8, r.y + r.len + 16]),
    ...gap.ROOFS.map((r) => [r.x + Math.min(48, r.w / 2), r.y]),
  ].filter(([x]) => x > (m.from ?? 0) + 40).sort((q, w) => q[0] - w[0])[0];
  const drop = Math.max(0, to[1] - p.y);
  const land = p.x + (p.vx * (-p.vy + Math.sqrt(p.vy * p.vy + 2 * 560 * drop))) / 560;
  return { x: clamp((to[0] - land) / 40, -1, 1) };
};

export const jamBot = (s) => {
  const c = s.car;
  const t = s.boss?.open ? s.boss.node : s.drones.filter((d) => d.in >= 1)[0];
  const x = s.mines.length ? dodge(c, s.mines, 95) : 0;
  // One job at a time, as the phone has it: steer clear first, then aim.
  const steer = Math.abs(x - c.x) > 0.12 && s.mines.length > 0;
  const out = { x: steer ? clamp((x - c.x) * 2.2, -1, 1) : 0, held: steer ? 0 : 1 << BTN.LB };
  if (t?.x && !steer) {
    out.ax = clamp((t.x - s.aim.x) / 110, -0.35, 0.35);
    out.ay = clamp(-(t.y - s.aim.y) / 110, -0.35, 0.35);
    out.gas = Math.hypot(t.x - s.aim.x, t.y - s.aim.y) < 26 ? 1 : 0;
  }
  return out;
};
export { LANES };
