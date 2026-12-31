/** Stage 3. On foot, by rope. Pixels and seconds; y grows downwards. */
import { BTN, pressed, down, firing } from "../core/input.js";
import { clamp, ease } from "../core/math.js";
import { newState, say, checkpoint, fall, pick } from "../core/stage.js";

export const par = 95;

const G = 560;
const RUN = 118;
const JUMP = 235;
/** What a full tilt adds to the swing. On its own it only holds the rope 16
 * degrees out; in time with the swing it builds one. */
const PUMP = 165;
const DRAG = 0.14;
export const MAX_SWING = 1.32;
/** How near a rope has to be to be caught. Generous: missing by a pixel is
 * nobody's idea of fun. */
const GRAB = 24;
export const HOOK_RANGE = 235;
const REEL = 116;
export const HOOK_AIM = 32;

export const ROOFS = [
  { x: -120, w: 290, y: 190 },
  { x: 356, w: 118, y: 190 },
  { x: 716, w: 128, y: 184 },
  { x: 1300, w: 126, y: 188 },
  { x: 2090, w: 520, y: 186 },
];
/** One to learn on, one that needs a real swing, then two in a row. */
export const ROPES = [
  { x: 262, y: 48, len: 104 },
  { x: 575, y: 20, len: 130 },
  { x: 948, y: 34, len: 112 },
  { x: 1130, y: 24, len: 120 },
];
/** Points on the crane the courier's own line can catch. */
export const HOOKS = [
  { x: 1540, y: 42 },
  { x: 1736, y: 34 },
  { x: 1932, y: 44 },
];
/** The roof the line is thrown from. */
export const THROW_ROOF = 3;
/** Under the first rope only: the first fall costs nothing. */
export const AWNING = { x: 174, w: 178, y: 236 };
export const GOAL = 2300;

/** Laid along a good run, so following them is a lesson in where to let go. */
const BITS = [
  [188, 148], [218, 129], [263, 153], [297, 147], [330, 135], [364, 133],
  [486, 155], [513, 133], [547, 128], [576, 151], [610, 147], [641, 133],
  [674, 123], [710, 120], [746, 127], [861, 142], [891, 123], [949, 147],
  [982, 142], [1013, 126], [1043, 109], [1078, 100], [1131, 145], [1166, 140],
  [1198, 124], [1223, 101], [1257, 106], [1293, 105], [1478, 176], [1512, 178],
  [1547, 175], [1581, 164], [1611, 145], [1637, 123], [1702, 149], [1736, 153],
  [1770, 148], [1801, 132], [1828, 109], [1888, 142], [1921, 151], [1956, 149],
  [1989, 133], [2020, 116], [2054, 108], [2160, 170], [2196, 170], [2232, 170],
];
export const bitAt = (i) => BITS[i];

export function create(seed = 1) {
  const s = newState(seed, {
    who: { x: 30, y: 190, vx: 0, vy: 0, on: 0, face: 1, step: 0, free: 0 },
    rope: null,
    line: null,
    aim: { x: 330, y: 80 },
    aiming: false,
    slow: 1,
    held: 0,
    ropes: ROPES.map(() => ({ a: 0, w: 0 })),
    bits: BITS.map(() => true),
    cool: 0,
    roof: 0,
    cam: 0,
    farthest: 0,
  });
  s.stats.bitsMax = BITS.length;
  checkpoint(s);
  return s;
}

const hang = (r) => ({ x: r.x + Math.sin(r.a) * r.len, y: r.y + Math.cos(r.a) * r.len });
export const ropeEnd = (s) => s.rope && hang(s.rope);

function swing(r, tilt, dt) {
  r.w += ((-G * Math.sin(r.a) + PUMP * tilt * Math.cos(r.a)) / r.len - DRAG * r.w) * dt;
  r.a += r.w * dt;
  if (Math.abs(r.a) > MAX_SWING) {
    r.a = clamp(r.a, -MAX_SWING, MAX_SWING);
    r.w *= -0.1;
  }
}

function catchRope(s, r, i) {
  const p = s.who;
  // Keep the speed they arrived with, or a good jump would be wasted.
  const along = p.vx * Math.cos(r.a) - p.vy * Math.sin(r.a);
  s.rope = { x: r.x, y: r.y, len: r.len, a: r.a, w: clamp(along / r.len, -3, 3), i, best: 0 };
  p.on = -1;
  s.cool = 0;
  say(s, "grab");
}

/** Where they would be, and how fast, if they let go now. */
function release(r) {
  const v = r.w * r.len;
  const e = hang(r);
  return { x: e.x, y: e.y + 16, vx: v * Math.cos(r.a), vy: -v * Math.sin(r.a) - 70 };
}

/** The flight that letting go now would give, leaving the stick alone. */
export function flight(r, floor = 188, dt = 1 / 30) {
  const q = release(r);
  const path = [];
  while (q.y < floor || q.vy < 0) {
    path.push([q.x, q.y]);
    q.vy += G * dt;
    q.x += q.vx * dt;
    q.y += q.vy * dt;
  }
  path.push([q.x, floor]);
  return path;
}

function letGo(s) {
  const p = s.who;
  const r = s.rope;
  const v = r.w * r.len;
  Object.assign(p, release(r));
  if (r.i >= 0) s.ropes[r.i] = { a: r.a, w: r.w * 0.6 };
  s.rope = null;
  s.line = null;
  s.cool = 0.32;
  p.free = 0.5;
  p.on = -1;
  say(s, "release", { speed: Math.abs(v) });
}

export function step(s, input, dtReal) {
  const p = s.who;
  const gun = input.gunner ?? input;
  s.aiming = p.x > ROOFS[THROW_ROOF].x && (down(gun, BTN.LB) || !!input.point || Math.hypot(gun.ax, gun.ay) > 0);
  // In the air with a hook in reach, the world slows down by itself. Without
  // it the second throw is a test of nerves rather than of aim.
  const near = HOOKS.some((h) => h.x > p.x - 10 && Math.hypot(h.x - p.x, h.y - p.y + 16) < HOOK_RANGE);
  s.held = !s.rope && p.on < 0 && p.x > ROOFS[THROW_ROOF].x + 40 && near ? s.held + dtReal : 0;
  const wants = s.held > 0 && s.held < 2.6 ? 0.22 : 1;
  s.slow = ease(s.slow, wants, 14, dtReal);
  const dt = dtReal * s.slow;

  aim(s, input, gun, dtReal);
  s.cool = Math.max(0, s.cool - dt);
  if (Math.abs(input.x) > 0.1) p.face = Math.sign(input.x);

  s.ropes.forEach((r, i) => {
    if (s.rope?.i !== i) swing(Object.assign(r, { len: ROPES[i].len }), 0, dt);
  });

  if (s.rope) {
    // A line thrown from far away reels in as it swings.
    if (s.rope.i < 0) s.rope.len = ease(s.rope.len, Math.min(s.rope.len, REEL), 2.2, dt);
    swing(s.rope, input.x, dt);
    const e = hang(s.rope);
    p.x = e.x;
    p.y = e.y + 16;
    s.rope.best = Math.max(s.rope.best, Math.abs(s.rope.a));
    if (pressed(input, BTN.A)) letGo(s);
  } else if (p.on >= 0) {
    ground(s, input, dt);
  } else {
    air(s, input, dt);
  }

  if (s.aiming && firing(gun) && !s.trigger && !s.rope) throwLine(s);
  s.trigger = firing(gun);

  BITS.forEach(([x, y], i) => {
    if (s.bits[i] && Math.abs(x - p.x) < 15 && Math.abs(y - (p.y - 12)) < 20) {
      s.bits[i] = false;
      pick(s);
      say(s, "bit");
    }
  });
  s.farthest = Math.max(s.farthest, p.x);
  s.cam = ease(s.cam, clamp(p.x - 190 + p.face * 24, 0, GOAL - 330), 4, dtReal);
  if (p.x > GOAL) s.done = true;
}

function ground(s, input, dt) {
  const p = s.who;
  const roof = ROOFS[p.on];
  p.vx = ease(p.vx, input.x * RUN, 12, dt);
  // The edge of a roof is as far as walking goes. Only a jump leaves it: a
  // phone still tilted from the last swing used to walk them straight off.
  p.x = clamp(p.x + p.vx * dt, Math.max(roof.x + 2, 10), roof.x + roof.w - 2);
  p.step += Math.abs(p.vx) * dt;
  p.y = roof.y;
  p.vy = 0;
  if (pressed(input, BTN.A)) {
    p.vy = -JUMP;
    p.on = -1;
    say(s, "jump");
  }
}

function air(s, input, dt) {
  const p = s.who;
  // Pulling back is stronger than pushing on: a long flight should be
  // something you can still land.
  // And for a moment after a rope, leaning on does nothing: the phone is
  // still tilted from building the swing, and that would carry them past
  // wherever they let go for.
  p.free = Math.max(0, p.free - dt);
  const push = input.x * p.vx < 0 ? 430 : p.free > 0 ? 0 : 230;
  p.vx = clamp(p.vx + input.x * push * dt, -330, 330);
  const was = p.y;
  p.vy += G * dt;
  p.x += p.vx * dt;
  p.y += p.vy * dt;

  if (s.cool <= 0) {
    for (let i = 0; i < ROPES.length; i++) {
      const r = { ...ROPES[i], ...s.ropes[i], len: ROPES[i].len };
      const e = hang(r);
      const reach = down(input, BTN.A) ? GRAB * 1.4 : GRAB;
      // Anywhere on the last third of the rope will do.
      const up = clamp((e.y - (p.y - 16)) / r.len, 0, 0.34);
      const gx = e.x - Math.sin(r.a) * r.len * up;
      const gy = e.y - Math.cos(r.a) * r.len * up;
      if (Math.hypot(gx - p.x, gy - (p.y - 16)) < reach) {
        catchRope(s, r, i);
        return;
      }
    }
  }

  for (let i = 0; i < ROOFS.length; i++) {
    const r = ROOFS[i];
    const over = p.x > r.x - 5 && p.x < r.x + r.w + 5;
    // Toes over the edge of a roof are pulled up onto it.
    if (over && p.vy >= 0 && was <= r.y + 12 && p.y >= r.y) {
      p.y = r.y;
      p.vy = 0;
      p.on = i;
      p.x = clamp(p.x, r.x + 1, r.x + r.w - 1);
      say(s, "land");
      if (i > s.roof) {
        s.roof = i;
        checkpoint(s);
        // Put back well clear of the edge, and standing still.
        Object.assign(s.cp.who, { x: r.x + 26, vx: 0 });
        say(s, "check");
      }
      return;
    }
  }
  if (s.roof === 0 && p.y > AWNING.y && p.x > AWNING.x && p.x < AWNING.x + AWNING.w) {
    // Bounced back to where they started.
    p.vy = -330;
    p.vx = -(p.x - 110) * 0.86;
    p.y = AWNING.y;
    s.cool = 0.9;
    say(s, "bounce");
  }
  if (p.y > 330) fall(s, "fell");
}

/** A mouse points; a stick, or a phone being turned, pushes. */
export function moveAim(aim, input, gun, dt, bounds, targets, speed = 1) {
  if (input.point && gun === input) {
    aim.x = input.point.x + (bounds.cam ?? 0);
    aim.y = input.point.y;
    return;
  }
  const m = Math.hypot(gun.ax, gun.ay);
  const mark = targets.find((t) => Math.hypot(t.x - aim.x, t.y - aim.y) < (t.r ?? 16) + 22);
  // Held on LB the stick is a phone being turned, and what matters is that the
  // same turn always moves the crosshair the same distance: about 13 pixels a
  // degree. At a thumb's speed it was 4, and nobody could tell what it was
  // answering to. A thumb gets a curve, and a little drag across a target.
  const hand = down(gun, BTN.LB);
  const v = (hand ? 1400 : 760 * (0.45 + 0.55 * m) * (mark ? 0.6 : 1)) * speed * dt;
  aim.x += gun.ax * v;
  aim.y -= gun.ay * v;
  // Nearly there and nearly still: finish the job.
  if (mark && m < 0.2) {
    aim.x = ease(aim.x, mark.x, 5, dt);
    aim.y = ease(aim.y, mark.y, 5, dt);
  }
  aim.x = clamp(aim.x, bounds.x0, bounds.x1);
  aim.y = clamp(aim.y, bounds.y0, bounds.y1);
}

function aim(s, input, gun, dt) {
  const cam = s.cam;
  if (!s.aiming) {
    // Waiting where the next hook is likely to be.
    s.aim.x = s.who.x + 80;
    s.aim.y = 90;
    return;
  }
  moveAim(s.aim, input, gun, dt, { cam, x0: cam + 8, x1: cam + 472, y0: 10, y1: 200 }, HOOKS, input.aimSpeed);
}

/** The hook the crosshair is on, if the line would reach it. */
export function target(s) {
  const p = s.who;
  const i = HOOKS.findIndex(
    (h) => Math.hypot(h.x - s.aim.x, h.y - s.aim.y) < HOOK_AIM && Math.hypot(h.x - p.x, h.y - p.y + 16) < HOOK_RANGE,
  );
  return i;
}

function throwLine(s) {
  const p = s.who;
  s.stats.shots++;
  const i = target(s);
  if (i < 0) {
    say(s, "miss");
    s.line = { x: s.aim.x, y: s.aim.y, t: 0.18 };
    return;
  }
  s.stats.hits++;
  const h = HOOKS[i];
  const dx = p.x - h.x;
  const dy = p.y - 16 - h.y;
  const len = Math.max(60, Math.hypot(dx, dy));
  s.rope = { x: h.x, y: h.y, len, a: 0, w: 0, i: -1, best: 0 };
  s.rope.a = clamp(Math.atan2(dx, dy), -MAX_SWING, MAX_SWING);
  const along = p.vx * Math.cos(s.rope.a) - p.vy * Math.sin(s.rope.a);
  s.rope.w = clamp(along / len, -3, 3);
  p.on = -1;
  say(s, "hook");
}
