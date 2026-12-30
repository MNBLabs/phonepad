/** Stage 4. The van drives itself; you steer, aim and fire. */
import { BTN, down, firing } from "../core/input.js";
import { clamp, ease, rand } from "../core/math.js";
import { newState, say, checkpoint, hurt, BARS } from "../core/stage.js";
import { Track, newCar, driveCar, touching, project } from "./road.js";
import { moveAim } from "./gap.js";

export const par = 110;
export const CRUISE = 47;
export const LAMP = 66;
const RATE = 0.14;

export const track = new Track();
track.loop = true;
track.add(30).add(40, 0.8, 8).add(20).add(44, -1, -8).add(24).add(36, 1.1, 6).add(16).add(40, -0.8, -6).add(20);

const WAVES = [3, 4, 5];
/** Drones that have not been shot by now give up, so nobody is stuck. */
const PATIENCE = 17;
export const NODE_HP = 20;
export const LANES = [-0.62, 0, 0.62];

export function create(seed = 1) {
  const s = newState(seed, {
    car: { ...newCar(), v: 30 },
    phase: "intro",
    clock: 0,
    wave: 0,
    dark: 0,
    aim: { x: 240, y: 90 },
    heat: 0,
    drones: [],
    mines: [],
    lifts: [],
    boss: null,
    flash: 0,
    lb: false,
    home: false,
  });
  checkpoint(s);
  return s;
}

const place = (d, t) => {
  d.across = d.cx + Math.sin(t * d.sx + d.p) * d.rx;
  d.up = d.cy + Math.sin(t * d.sy + d.p * 1.7) * d.ry;
  const q = project(d.across, d.up, d.ahead);
  d.x = q.x;
  d.y = q.y;
  d.r = Math.max(9, 2.1 * q.k);
};

function launch(s) {
  const n = WAVES[s.wave];
  s.drones = Array.from({ length: n }, (_, i) => {
    const side = i % 2 ? 1 : -1;
    const d = {
      id: `${s.wave}-${i}`, hp: 4, t: -i * 0.5, in: 0,
      cx: side * (4 + rand(s) * 7), cy: 7 + rand(s) * 5,
      rx: 3 + rand(s) * 4, ry: 1 + rand(s) * 2,
      sx: 0.6 + rand(s) * 0.5 + s.wave * 0.12, sy: 0.9 + rand(s) * 0.7, p: rand(s) * 6.28,
      ahead: 34 + rand(s) * 14, drop: 1.4 + rand(s) * 2.6, hurt: 0,
    };
    place(d, 0);
    return d;
  });
  s.clock = 0;
  checkpoint(s);
  say(s, "wave", { n: s.wave + 1 });
}

const mine = (s, lane, ahead = 120) => s.mines.push({ z: s.car.z + ahead, x: LANES[lane], lane });

export function step(s, input, dt) {
  const gun = input.gunner ?? input;
  s.clock += dt;
  s.flash = Math.max(0, s.flash - dt * 8);
  driveCar(s.car, input, track.at(s.car.z), dt, { cruise: CRUISE, grip: true });
  if (Math.abs(s.car.x) > 1.2) {
    s.car.x = Math.sign(s.car.x) * 1.2;
    say(s, "verge");
  }

  const targets = [...s.drones.filter((d) => d.in >= 1), ...(s.boss?.open ? [s.boss.node] : [])];
  moveAim(s.aim, input, gun, dt, { x0: 10, x1: 470, y0: 12, y1: 176 }, targets, input.aimSpeed);
  // Let go of LB and the crosshair comes home, so that every time it is held
  // the middle is wherever the phone is pointing.
  const lb = down(gun, BTN.LB);
  if (s.lb && !lb) s.home = true;
  if (lb || Math.hypot(gun.ax, gun.ay) > 0 || firing(gun)) s.home = false;
  s.lb = lb;
  if (s.home) {
    s.aim.x = ease(s.aim.x, 240, 5, dt);
    s.aim.y = ease(s.aim.y, 84, 5, dt);
  }
  shoot(s, gun, targets, dt);

  if (s.phase === "intro") {
    if (s.clock > 3) {
      s.phase = "dark";
      launch(s);
    }
  } else if (s.phase === "dark") {
    s.dark = ease(s.dark, 1, 2, dt);
    waves(s, dt);
  } else if (s.phase === "boss") {
    s.dark = ease(s.dark, 0.35, 1.5, dt);
    boss(s, dt);
  } else if (s.phase === "home") {
    s.dark = ease(s.dark, 0, 2, dt);
    if (s.clock > 4.5) s.done = true;
  }

  for (const m of s.mines) {
    if (!m.gone && touching(s.car, m, 0.33, 3)) {
      m.gone = true;
      say(s, "boom");
      hurt(s, "mine");
    }
  }
  s.mines = s.mines.filter((m) => !m.gone && m.z > s.car.z - 12);
  for (const l of s.lifts) {
    if (!l.gone && touching(s.car, l, 0.45, 3)) {
      l.gone = true;
      s.bars = Math.min(BARS, s.bars + 1);
      say(s, "bar");
    }
  }
  s.lifts = s.lifts.filter((l) => !l.gone && l.z > s.car.z - 12);
}

function shoot(s, gun, targets, dt) {
  s.heat = Math.max(0, s.heat - dt);
  const on = firing(gun);
  if (!on || s.heat > 0 || s.phase === "intro" || s.phase === "home") return;
  s.heat = RATE;
  s.flash = 1;
  s.stats.shots++;
  say(s, "shot");
  const hit = targets.find((t) => Math.hypot(t.x - s.aim.x, t.y - s.aim.y) < t.r + 7);
  if (!hit) return;
  s.stats.hits++;
  hit.hp--;
  hit.hurt = 1;
  say(s, hit.hp > 0 ? "ping" : "burst", { x: hit.x, y: hit.y });
}

function waves(s, dt) {
  for (const d of s.drones) {
    d.t += dt;
    d.hurt = Math.max(0, d.hurt - dt * 6);
    if (d.t < 0) continue;
    d.in = Math.min(1, d.in + dt * 1.4);
    place(d, d.t);
    d.drop -= dt;
    if (d.drop <= 0 && s.mines.filter((m) => m.z > s.car.z + 60).length < 2) {
      d.drop = 3.6 - s.wave * 0.5 + rand(s) * 1.6;
      mine(s, Math.floor(rand(s) * 3));
      say(s, "drop");
    }
  }
  s.drones = s.drones.filter((d) => d.hp > 0);
  if (s.drones.length > 0 && s.clock < PATIENCE) return;
  s.drones = [];
  s.wave++;
  s.clock = 0;
  if (s.wave < WAVES.length) {
    s.lifts.push({ z: s.car.z + 110, x: LANES[Math.floor(rand(s) * 3)] });
    launch(s);
  } else {
    s.phase = "boss";
    s.mines = [];
    s.lifts.push({ z: s.car.z + 110, x: 0 });
    s.boss = { left: 3, open: false, fired: false, clock: 0, t: 0, across: 0, up: 26, ahead: 44, x: 240, y: -60, node: null, hurt: 0, sink: 0 };
    checkpoint(s);
    say(s, "boss");
  }
}

/** Which way each weak point sits from the middle, in metres. */
export const NODES = [[-6.4, 0.4], [6.4, 0.4], [0, -2.6]];
export const SHUT = 2.6;

function boss(s, dt) {
  const b = s.boss;
  b.t += dt;
  b.clock += dt;
  b.hurt = Math.max(0, b.hurt - dt * 6);
  const angry = 3 - b.left;
  b.across = Math.sin(b.t * (0.55 + angry * 0.14)) * (7 + angry * 1.5);
  b.up = ease(b.up, 10.5 + Math.sin(b.t * 0.9) * 1.6, 1.6, dt);
  Object.assign(b, (({ x, y, k }) => ({ x, y, k }))(project(b.across, b.up, b.ahead)));
  if (b.t < 2.4) return;

  const open = 4.6 - angry * 0.5;
  if (!b.open && b.clock > SHUT) {
    b.open = true;
    b.clock = 0;
    b.node ??= { hp: NODE_HP, hurt: 0 };
    say(s, "open");
  } else if (b.open && b.clock > open) {
    b.open = false;
    b.clock = 0;
    b.fired = false;
  } else if (!b.open && !b.fired && b.clock > 0.5) {
    // Before it opens, always: two lanes mined, one clear. Angrier, two rows.
    b.fired = true;
    const rows = angry > 0 ? 2 : 1;
    for (let r = 0; r < rows; r++) {
      const clear = Math.floor(rand(s) * 3);
      for (let i = 0; i < 3; i++) if (i !== clear) mine(s, i, 118 + r * 62);
    }
    say(s, "row");
  }
  if (b.node) {
    const [dx, dy] = NODES[3 - b.left];
    b.node.x = b.x + dx * b.k;
    b.node.y = b.y - dy * b.k;
    b.node.r = 11;
    b.node.hurt = Math.max(0, b.node.hurt - dt * 6);
    if (b.node.hp <= 0) {
      b.left--;
      b.node = null;
      b.open = false;
      b.fired = false;
      b.clock = 0;
      b.hurt = 1;
      say(s, "node", { x: b.x, y: b.y });
      if (b.left === 0) {
        s.phase = "home";
        s.clock = 0;
        s.mines = [];
        say(s, "win");
      } else {
        s.lifts.push({ z: s.car.z + 130, x: LANES[Math.floor(rand(s) * 3)] });
        checkpoint(s);
      }
    }
  }
}

export const aimAt = (s) => clamp((s.aim.x - 240) / 240, -1, 1);
