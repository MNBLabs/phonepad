/** One picture per stage, drawn from its state and nothing else. */
import { BTN, KEY_NAMES } from "../core/input.js";
import { clamp } from "../core/math.js";
import { GREEN, PATIENCE } from "../sim/hotwire.js";
import * as drive from "../sim/drive.js";
import * as gap from "../sim/gap.js";
import * as jam from "../sim/jam.js";
import { HALF, VIEW, project } from "../sim/road.js";
import { C, bars, canvas, flash, glow, hasBeacon, hash, mix, panel, pictures, sky, text } from "./gfx.js";
import { drawRoad, drawVan, layRoad, standOn } from "./road.js";

// --- buttons, as they look on whatever is being played on ------------------------

const LETTERS = { [BTN.A]: "A", [BTN.B]: "B", [BTN.X]: "X", [BTN.Y]: "Y" };
const ARROWS = { [BTN.UP]: "^", [BTN.DOWN]: "~", [BTN.LEFT]: "<", [BTN.RIGHT]: ">" };

export function button(g, b, x, y, { keys = false, on = false, size = 1, dim = false } = {}) {
  const edge = dim ? C.line : on ? C.ink : C.brand;
  const ink = dim ? C.ink3 : on ? C.night : C.ink;
  const fill = on ? C.ink : C.hi;
  const r = 8 * size;
  const word = keys ? KEY_NAMES[b] : null;
  const label = b in ARROWS ? ARROWS[b] : (word ?? LETTERS[b] ?? "");
  g.fillStyle = edge;
  if (b in LETTERS && !keys) {
    disc(g, x, y, r, edge);
    disc(g, x, y, r - size, fill);
  } else {
    const w = Math.max(r, label.length * 3 * size + 4 * size);
    g.fillRect(x - w + 1, y - r, w * 2 - 2, r * 2);
    g.fillRect(x - w, y - r + 1, w * 2, r * 2 - 2);
    g.fillStyle = fill;
    g.fillRect(x - w + size, y - r + size, w * 2 - 2 * size, r * 2 - 2 * size);
  }
  text(g, label, x + size / 2, y - 3.5 * size, { colour: ink, align: "center", size });
}

function disc(g, x, y, r, colour) {
  g.fillStyle = colour;
  for (let q = -r; q < r; q++) {
    const w = Math.floor(Math.sqrt(r * r - (q + 0.5) ** 2));
    g.fillRect(Math.round(x - w), Math.round(y + q), w * 2, 1);
  }
}

// --- 1. hotwire --------------------------------------------------------------------

export function hotwire(g, s, v) {
  g.fillStyle = C.night;
  g.fillRect(0, 0, 480, 270);
  // The windscreen, and the dark city through it.
  g.save();
  g.beginPath();
  g.rect(30, 14, 420, 92);
  g.clip();
  sky(g, v.t, 40, 100);
  g.restore();
  g.fillStyle = C.dusk;
  g.fillRect(26, 104, 428, 5);
  g.fillRect(26, 12, 4, 94);
  g.fillRect(450, 12, 4, 94);
  g.fillStyle = C.deep;
  g.fillRect(0, 109, 480, 161);
  g.fillStyle = C.line;
  g.fillRect(0, 109, 480, 2);
  for (let i = 0; i < 24; i++) {
    g.fillStyle = "#19182f";
    g.fillRect(i * 20 + 3, 114, 1, 150);
  }

  if (s.phase === "wires") {
    text(g, "MATCH THE WIRES", 240, 124, { colour: C.ink2, align: "center" });
    s.order.forEach((b, i) => {
      const x = 72 + i * 48;
      const done = i < s.at;
      const now = i === s.at;
      const c = done ? C.good : now ? C.warn : C.haze;
      // Loose ends hang apart until they are joined.
      g.fillStyle = c;
      g.fillRect(x - 1, 140, 3, done ? 74 : 14);
      if (!done) {
        g.fillRect(x - 1, 204, 3, 10);
        const wag = now ? Math.round(Math.sin(v.t * 9) * 2) : 0;
        g.fillRect(x - 2 + wag, 153, 5, 3);
        g.fillRect(x - 2 - wag, 201, 5, 3);
      }
      button(g, b, x, 178, { keys: v.keys, on: done, dim: !done && !now, size: now ? 2 : 1 });
    });
    const left = clamp(1 - s.wait / PATIENCE, 0, 1);
    g.fillStyle = C.line;
    g.fillRect(140, 236, 200, 4);
    g.fillStyle = left > 0.35 ? C.good : left > 0 ? C.warn : C.bad;
    g.fillRect(140, 236, Math.round(200 * left), 4);
    if (s.spark > 0) {
      for (let i = 0; i < 14; i++) {
        const a = hash(i + Math.floor(v.t * 30)) * 6.28;
        const d = (1 - s.spark) * 46 * hash(i * 3);
        g.fillStyle = i % 2 ? C.warn : C.ink;
        g.fillRect(Math.round(72 + s.at * 48 + Math.cos(a) * d), Math.round(178 + Math.sin(a) * d), 2, 2);
      }
    }
    return;
  }

  text(g, "HOLD THE REVS IN THE GREEN", 240, 122, { align: "center" });
  text(g, v.keys ? "TAP UP TO FEATHER THE THROTTLE" : "SQUEEZE RT, OR TAP IT", 240, 134, { colour: C.ink2, align: "center" });
  const cx = 240;
  const cy = 232;
  const spoke = (a, r0, r1, c) => {
    g.fillStyle = c;
    for (let r = r0; r < r1; r++) g.fillRect(Math.round(cx + Math.cos(a) * r), Math.round(cy + Math.sin(a) * r), 2, 2);
  };
  for (let i = 0; i <= 60; i++) {
    const q = i / 60;
    const ok = q >= GREEN[0] && q <= GREEN[1];
    spoke(Math.PI * (1 + q), 62, ok ? 76 : i % 6 ? 66 : 70, ok ? C.good : q > GREEN[1] ? C.bad : C.haze);
  }
  const shake = s.rev > GREEN[1] ? Math.sin(v.t * 60) * 0.02 : 0;
  spoke(Math.PI * (1 + s.rev) + shake, 6, 58, C.ink);
  disc(g, cx, cy, 7, C.brand);
  g.fillStyle = C.line;
  g.fillRect(170, 248, 140, 6);
  g.fillStyle = C.good;
  g.fillRect(170, 248, Math.round(140 * (s.hold / 2)), 6);
}

// --- 2. the drive ---------------------------------------------------------------------

export function theDrive(g, s, v) {
  const c = s.car;
  v.pan = (v.pan ?? 0) + drive.track.at(c.z).curve * c.v * v.dt * 0.9;
  sky(g, v.t, v.pan, VIEW.horizon);
  if (hasBeacon()) glow(g, 240 - ((v.pan * 0.5) % 480), 84, 26, v.t, true);
  const road = layRoad(drive.track, c);
  drawRoad(g, road, v.t);

  const things = [];
  s.bits.forEach((on, i) => on && things.push([drive.bitAt(i).z, "bit", drive.bitAt(i)]));
  s.cars.forEach((o) => things.push([o.z, "car", o]));
  s.lifts.forEach((o) => o.on && things.push([o.z, "lift", o]));
  if (s.mode !== "stop") drive.SLITS.forEach((o, i) => i >= s.slit && things.push([o.z, "slit", o]));
  things
    .filter(([z]) => z > c.z - 5 && z < c.z + 330)
    .sort((a, b) => b[0] - a[0])
    .forEach(([z, kind, o]) => {
      const p = road.at(z, kind === "slit" ? 0 : o.x);
      if (!p) return;
      if (kind === "bit") bit(g, p, v.t + z);
      else if (kind === "lift") lift(g, p, v.t);
      else if (kind === "car") standOn(g, p, pictures().traffic[o.kind], 2.5);
      else slit(g, p, o, s, v);
    });

  if (s.zone === "bridge" && Math.abs(s.wind) > 0.05) gusts(g, s.wind, v.t);
  const lean = s.mode === "tilt" ? s.lean * 0.8 : 0;
  drawVan(g, c, road, { lean, braking: v.braking || s.mode === "stop", blink: blink(s, v), t: v.t });

  if (s.mode === "tilt") {
    leanGuide(g, s, v);
  } else if (s.zone === "brake") {
    caption(g, v, "TIGHT BEND", v.keys ? "HOLD DOWN TO BRAKE" : "LT TO BRAKE", C.warn);
  } else if (s.zone === "bridge") {
    caption(g, v, "CROSSWIND", "SMALL MOVES. KEEP TO THE MIDDLE", C.pale);
  } else if (s.zone === "works") {
    caption(g, v, "ROAD OUT", v.keys ? "HOLD DOWN TO STOP" : "LT TO STOP", C.bad, true);
  } else {
    v.said = "";
  }
  dial(g, c.v);
}

const blink = (s, v) => s.safe > 0 && s.lost <= 0 && Math.floor(v.t * 14) % 2 === 0;

function bit(g, p, t) {
  const r = Math.max(1, Math.round(0.42 * p.k));
  const y = Math.round(p.y - 1.1 * p.k + Math.sin(t * 4) * 0.12 * p.k);
  const w = Math.max(1, Math.round(r * Math.abs(Math.cos(t * 3))));
  g.fillStyle = mix(C.good, C.night, p.fog * 0.7);
  g.fillRect(Math.round(p.x) - w, y - r, w * 2, r * 2);
  if (r > 3) {
    g.fillStyle = C.ink;
    g.fillRect(Math.round(p.x) - w + 1, y - r + 1, Math.max(1, w - 1), 1);
  }
}

function lift(g, p, t) {
  const w = Math.round(2.2 * p.k);
  const y = Math.round(p.y - 2.4 * p.k + Math.sin(t * 3) * 2);
  if (w < 6) return;
  panel(g, Math.round(p.x - w / 2), y - Math.round(w * 0.4), w, Math.round(w * 0.8), C.good);
  const q = Math.max(1, Math.floor(w / 22));
  bars(g, Math.round(p.x - 9.5 * q), y - 6 * q, 4, false, q);
}

function gusts(g, wind, t) {
  g.fillStyle = "rgba(185,180,255,.5)";
  for (let i = 0; i < 16; i++) {
    const x = (((hash(i) * 520 + Math.sign(wind) * t * (220 + 120 * hash(i + 9))) % 520) + 520) % 520;
    g.fillRect(Math.round(x - 20), Math.round(80 + hash(i + 30) * 170), Math.round(10 + Math.abs(wind) * 70), 1);
  }
}

/** A wall with one way through, at an angle. */
function slit(g, p, o, s, v) {
  const next = drive.SLITS[s.slit] === o;
  const ok = Math.abs(s.lean - o.lean) <= drive.slack({ digital: v.keys });
  const w = 16 * p.k;
  const h = 13 * p.k;
  const a = o.lean * 0.8;
  const hw = 1.75 * p.k;
  const hh = 4.4 * p.k;
  const foot = p.x + Math.sign(o.lean) * 0.76 * p.k;
  const hole = [[-hw, 0.3 * p.k], [hw, 0.3 * p.k], [hw, -hh], [-hw, -hh]].map(([x, y]) => {
    const q = x - Math.sign(o.lean) * 0.76 * p.k;
    return [foot + q * Math.cos(a) - y * Math.sin(a), p.y + q * Math.sin(a) + y * Math.cos(a)];
  });
  const trace = () => hole.forEach(([x, y], i) => (i ? g.lineTo(x, y) : g.moveTo(x, y)));
  g.beginPath();
  g.rect(p.x - w, p.y - h, w * 2, h + 1);
  trace();
  g.closePath();
  g.fillStyle = mix("#2b2856", C.night, p.fog);
  g.fill("evenodd");
  g.beginPath();
  trace();
  g.closePath();
  g.lineWidth = Math.max(1, 0.28 * p.k);
  g.strokeStyle = !next ? C.haze : ok ? C.good : C.warn;
  g.stroke();
}

/** Where the phone is, and where it should be. */
function leanGuide(g, s, v) {
  const next = drive.SLITS[s.slit];
  caption(g, v, "TWO WHEELS", v.keys ? "TAP LEFT AND RIGHT TO MATCH THE GAP" : "TILT TO MATCH THE GAP", C.warn);
  if (!next) return;
  const cx = 240;
  const cy = 108;
  const line = (lean, c, r0, r1) => {
    const a = -Math.PI / 2 + lean * 0.8;
    g.fillStyle = c;
    for (let r = r0; r < r1; r++) g.fillRect(Math.round(cx + Math.cos(a) * r), Math.round(cy + Math.sin(a) * r), 2, 2);
  };
  const room = drive.slack({ digital: v.keys });
  for (let q = -room; q <= room; q += 0.02) line(next.lean + q, "rgba(79,211,142,.55)", 27, 33);
  line(s.lean, Math.abs(s.lean - next.lean) <= room ? C.good : C.ink, 8, 34);
}

function dial(g, speed) {
  const n = Math.round(speed * 2.6);
  text(g, String(n), 462, 246, { align: "right", size: 2 });
  text(g, "KM/H", 462, 236, { align: "right", colour: C.ink3 });
}

/** Said when it is news, then out of the way. `stay` is for the ones that are
 * still true: a road that is out is still out. */
function caption(g, v, title, line, colour, stay = false, low = false) {
  if (v.quiet) return;
  if (v.said !== title) {
    v.said = title;
    v.saidAt = v.t;
  }
  if (!stay && v.t - v.saidAt > 4.5) return;
  let y = 34;
  if (low) {
    // The ropes and hooks need the sky, so this one speaks from the street.
    y = 222;
    g.fillStyle = "rgba(11,11,20,.82)";
    g.fillRect(0, y - 7, 480, 40);
  }
  text(g, title, 240, y, { align: "center", size: 2, colour, under: C.night });
  text(g, line, 240, y + 19, { align: "center", under: C.night });
}

// --- 3. the gap ------------------------------------------------------------------------

export function theGap(g, s, v) {
  const cam = Math.round(s.cam);
  sky(g, v.t, cam * 0.5, 170, 0);
  // The street, a long way down.
  g.fillStyle = "#0d0c1b";
  g.fillRect(0, 170, 480, 100);
  for (let i = 0; i < 26; i++) {
    const x = (((i * 47 - cam * 0.72) % 1222) + 1222) % 1222 - 60;
    const h = 40 + hash(i + 70) * 62;
    g.fillStyle = "#131227";
    g.fillRect(Math.round(x), Math.round(270 - h), 38, Math.ceil(h));
  }
  g.save();
  g.translate(-cam, 0);

  if (hasBeacon()) glow(g, gap.GOAL + 60, 84, 46, v.t, v.still);
  crane(g, v.t);
  gap.ROOFS.forEach((r, i) => building(g, r, i, s, v));
  awning(g);
  // Ropes that nobody is on.
  gap.ROPES.forEach((r, i) => {
    if (s.rope?.i === i) return;
    gantry(g, r);
    rope(g, r, s.ropes[i].a, r.len, false);
  });
  s.bits.forEach((on, i) => {
    if (!on) return;
    const [x, y] = gap.bitAt(i);
    const w = Math.max(1, Math.round(4 * Math.abs(Math.cos(v.t * 3 + i * 0.6))));
    g.fillStyle = C.good;
    g.fillRect(x - w, y - 4, w * 2, 7);
    g.fillStyle = C.ink;
    g.fillRect(x - w + 1, y - 3, Math.max(1, w - 1), 1);
  });
  gap.HOOKS.forEach((h, i) => hook(g, h, s.aiming && gap.target(s) === i, v.t));

  const p = s.who;
  if (s.rope) {
    const r = s.rope;
    if (r.i >= 0) gantry(g, gap.ROPES[r.i]);
    rope(g, r, r.a, r.len, true, r.i < 0);
    // On the first two ropes, a hint of where letting go would land.
    if (r.i >= 0 && r.i < 2 && r.w * Math.sign(r.a || 1) > 0.3) {
      gap.flight(r).forEach(([x, y], n) => {
        if (n % 3) return;
        g.fillStyle = "rgba(185,180,255,.6)";
        g.fillRect(Math.round(x), Math.round(y - 10), 2, 2);
      });
    }
  }
  if (s.line) {
    s.line.t -= v.dt;
    if (s.line.t > 0) thread(g, p.x, p.y - 22, s.line.x, s.line.y, C.ink3);
    else s.line = null;
  }
  if (!blink(s, v) && p.y < 320) courier(g, s, v);
  if (s.aiming && !s.rope) cross(g, Math.round(s.aim.x), Math.round(s.aim.y), gap.target(s) >= 0, false);
  g.restore();

  if (s.slow < 0.9) {
    g.fillStyle = "rgba(90,79,230,.13)";
    g.fillRect(0, 0, 480, 270);
  }
  const roof = p.on;
  const say = (a, b, c = C.pale) => caption(g, v, a, b, c, true, true);
  const tilt = v.keys ? "LEFT AND RIGHT" : "TILT";
  const jump = v.keys ? "SPACE" : "A";
  if (s.rope && s.rope.best < 0.55) say("SWING", `${tilt} IN TIME WITH THE ROPE`);
  else if (s.rope && s.rope.i < 2) say("LET GO", `${jump} ON THE WAY UP`);
  else if (roof === 0 && p.x < 172) say("THE ROAD IS OUT", `${tilt} TO RUN. ${jump} TO JUMP FOR THE ROPE`);
  else if (roof === gap.THROW_ROOF) say("MAKE YOUR OWN ROPE", v.keys ? "POINT AT A HOOK AND CLICK" : "HOLD LB, TURN THE PHONE TO AIM, RT TO THROW");
}

function building(g, r, i, s, v) {
  const x = Math.round(r.x);
  g.fillStyle = "#1c1a3a";
  g.fillRect(x, r.y, r.w, 270 - r.y);
  g.fillStyle = C.haze;
  g.fillRect(x - 3, r.y, r.w + 6, 4);
  g.fillStyle = C.brand;
  g.fillRect(x - 3, r.y, r.w + 6, 1);
  for (let wx = 8; wx < r.w - 8; wx += 14) {
    for (let wy = 14; wy < 80; wy += 15) {
      const at = r.x + wx;
      // The city comes back on behind them.
      const on = at < s.farthest - 20 && hash(wx * 3 + wy + i * 17) < 0.7;
      g.fillStyle = on ? (hash(wx + wy * 5 + i) > 0.3 ? C.warn : C.pale) : "#141329";
      g.fillRect(x + wx, r.y + wy, 6, 8);
    }
  }
  // Something to stand among: a tank, a vent, a mast.
  if (i === 1 || i === 4) {
    g.fillStyle = "#26244c";
    g.fillRect(x + r.w - 34, r.y - 26, 20, 16);
    g.fillRect(x + r.w - 32, r.y - 10, 2, 10);
    g.fillRect(x + r.w - 18, r.y - 10, 2, 10);
    g.fillStyle = C.haze;
    g.fillRect(x + r.w - 35, r.y - 27, 22, 2);
  }
  if (i === 2 || i === 0) {
    g.fillStyle = "#26244c";
    g.fillRect(x + (i ? 14 : 136), r.y - 12, 16, 12);
    g.fillStyle = C.haze;
    g.fillRect(x + (i ? 13 : 135), r.y - 13, 18, 2);
  }
  if (i === 0) {
    g.fillStyle = C.bad;
    if (Math.floor(v.t * 2) % 2) g.fillRect(x + r.w - 3, r.y - 8, 2, 8);
  }
}

function awning(g) {
  const a = gap.AWNING;
  for (let i = 0; i < a.w; i += 10) {
    g.fillStyle = (i / 10) % 2 ? C.accent : C.pale;
    g.fillRect(a.x + i, a.y, Math.min(10, a.w - i), 5);
  }
  g.fillStyle = C.haze;
  g.fillRect(a.x, a.y + 5, 2, 40);
  g.fillRect(a.x + a.w - 2, a.y + 5, 2, 40);
}

function gantry(g, r) {
  g.fillStyle = C.dusk;
  g.fillRect(r.x - 30, r.y - 9, 60, 5);
  g.fillStyle = C.haze;
  for (let i = -28; i < 28; i += 8) g.fillRect(r.x + i, r.y - 8, 4, 1);
  g.fillRect(r.x - 2, r.y - 5, 5, 5);
  g.fillStyle = "#1a1836";
  g.fillRect(r.x - 30, 0, 3, Math.max(0, r.y - 9));
  g.fillRect(r.x + 27, 0, 3, Math.max(0, r.y - 9));
}

function rope(g, r, a, len, held, own = false) {
  const bend = held ? 0 : Math.sin(a) * 3;
  g.fillStyle = own ? C.good : held ? C.ink : C.ink2;
  for (let q = 0; q <= len; q += 1.5) {
    const f = q / len;
    g.fillRect(Math.round(r.x + Math.sin(a) * q + bend * Math.sin(Math.PI * f)), Math.round(r.y + Math.cos(a) * q), held ? 2 : 1, 2);
  }
  if (!own) {
    g.fillStyle = held ? C.warn : C.pale;
    g.fillRect(Math.round(r.x + Math.sin(a) * len) - 2, Math.round(r.y + Math.cos(a) * len) - 1, 5, 4);
  }
}

function crane(g, t) {
  const from = gap.HOOKS[0].x - 90;
  const to = gap.HOOKS.at(-1).x + 60;
  g.fillStyle = C.dusk;
  g.fillRect(from, 14, to - from, 3);
  g.fillRect(from, 24, to - from, 2);
  for (let x = from; x < to; x += 12) {
    for (let q = 0; q < 8; q++) g.fillRect(x + q, 16 + ((x / 12) % 2 ? q : 8 - q), 2, 1);
  }
  const mast = (gap.HOOKS[1].x + gap.HOOKS[2].x) / 2;
  g.fillRect(mast - 9, 24, 3, 246);
  g.fillRect(mast + 7, 24, 3, 246);
  for (let y = 26; y < 268; y += 14) for (let q = 0; q < 14; q++) g.fillRect(mast - 7 + q, y + ((y / 14) % 2 > 1 ? q : 14 - q), 2, 1);
  g.fillStyle = Math.floor(t * 1.5) % 2 ? C.bad : C.line;
  g.fillRect(to - 3, 9, 3, 3);
}

function hook(g, h, on, t) {
  g.fillStyle = C.haze;
  g.fillRect(h.x, 26, 1, h.y - 32);
  const r = on ? 9 : 7 + Math.round(Math.sin(t * 4));
  g.strokeStyle = on ? C.good : C.warn;
  g.lineWidth = 2;
  g.strokeRect(h.x - r + 0.5, h.y - r + 0.5, r * 2, r * 2);
  g.fillStyle = on ? C.good : C.warn;
  g.fillRect(h.x - 2, h.y - 2, 5, 5);
}

function thread(g, x0, y0, x1, y1, c) {
  const n = Math.hypot(x1 - x0, y1 - y0);
  g.fillStyle = c;
  for (let q = 0; q < n; q += 3) g.fillRect(Math.round(x0 + ((x1 - x0) * q) / n), Math.round(y0 + ((y1 - y0) * q) / n), 1, 1);
}

function courier(g, s, v) {
  const p = s.who;
  const { who } = pictures();
  let img = who.air;
  let turn = 0;
  if (s.rope) {
    img = who.hang;
    turn = -s.rope.a * 0.8;
  } else if (p.on >= 0) {
    img = Math.abs(p.vx) < 12 ? who.stand : Math.floor(p.step / 11) % 2 ? who.runA : who.runB;
  }
  g.save();
  g.translate(Math.round(p.x), Math.round(p.y));
  if (s.rope) {
    g.translate(0, -16);
    g.rotate(turn);
    g.fillStyle = C.accent;
    g.fillRect(-3, -4, 3, 20);
    g.fillRect(3, -4, 3, 20);
    g.translate(0, 38);
  }
  // Drawn at twice the size of everything else: they are who this is about.
  g.scale(p.face * 2, 2);
  g.drawImage(img, -7, -18);
  g.restore();
}

export function cross(g, x, y, on, hot) {
  g.fillStyle = on ? C.good : C.ink;
  const o = hot ? 7 : 5;
  for (const [dx, dy, w, h] of [[-o - 5, -1, 5, 2], [o, -1, 5, 2], [-1, -o - 5, 2, 5], [-1, o, 2, 5], [-1, -1, 2, 2]]) {
    g.fillRect(x + dx, y + dy, w, h);
  }
}

// --- 4. the jam -----------------------------------------------------------------------------

let shade = null;

export function theJam(g, s, v) {
  const c = s.car;
  v.pan = (v.pan ?? 0) + jam.track.at(c.z).curve * c.v * v.dt * 0.9;
  const home = s.phase === "home";
  sky(g, v.t, v.pan, VIEW.horizon, home ? Math.min(0.7, s.clock * 0.25) : 0);
  if (home && hasBeacon()) glow(g, 240, 104, 24 + s.clock * 11, v.t, v.still);
  const road = layRoad(jam.track, c);
  drawRoad(g, road, v.t);

  for (const d of [...s.drones].sort((a, b) => b.ahead - a.ahead)) if (d.t >= 0) drone(g, d, v);
  if (s.boss && s.phase === "boss") boss(g, s, v);

  if (s.dark > 0.02) {
    // The lights are out: only what you are pointing at can be seen.
    shade ??= canvas(480, 270);
    const q = shade.getContext("2d");
    q.globalCompositeOperation = "source-over";
    q.clearRect(0, 0, 480, 270);
    q.fillStyle = `rgba(5,5,13,${0.94 * s.dark})`;
    q.fillRect(0, 0, 480, 270);
    q.globalCompositeOperation = "destination-out";
    for (const [r, a] of [[jam.LAMP + 14, 0.35], [jam.LAMP, 0.6], [jam.LAMP - 16, 1]]) {
      q.fillStyle = `rgba(0,0,0,${a})`;
      q.beginPath();
      q.arc(s.aim.x, s.aim.y, r, 0, 7);
      q.fill();
    }
    // And a little of the road ahead, or steering would be luck.
    q.fillStyle = "rgba(0,0,0,.5)";
    q.beginPath();
    q.moveTo(180, 270);
    q.lineTo(222, 128);
    q.lineTo(258, 128);
    q.lineTo(300, 270);
    q.fill();
    g.drawImage(shade, 0, 0);
    // Eyes in the dark, so there is something to go looking for.
    for (const d of s.drones) {
      if (d.t < 0 || d.in < 1) continue;
      g.fillStyle = Math.floor(v.t * 3 + d.p) % 3 ? C.bad : "#5a2230";
      g.fillRect(Math.round(d.x) - 1, Math.round(d.y), 2, 2);
    }
  }
  for (const m of s.mines) {
    const p = road.at(m.z, m.x);
    if (p) mine(g, p, v.t);
  }
  for (const l of s.lifts) {
    const p = road.at(l.z, l.x);
    if (p) lift(g, p, v.t);
  }
  drawVan(g, c, road, { blink: blink(s, v), t: v.t });
  if (s.flash > 0.4) {
    g.fillStyle = C.ink;
    const vx = VIEW.w / 2 + (c.x * HALF - road.camX) * 28;
    thread(g, vx + 14, 180, s.aim.x, s.aim.y, C.good);
    g.fillRect(Math.round(vx + 12), 176, 5, 5);
  }
  if (s.phase !== "home") {
    const live = [...s.drones.filter((d) => d.in >= 1), ...(s.boss?.open && s.boss.node ? [s.boss.node] : [])];
    const on = live.some((t) => Math.hypot(t.x - s.aim.x, t.y - s.aim.y) < t.r + 7);
    cross(g, Math.round(s.aim.x), Math.round(s.aim.y), on, s.flash > 0);
  }

  const aim = v.gunner ? "PLAYER 2: AIM, AND RT TO FIRE" : v.keys ? "POINT AND CLICK TO FIRE. LEFT AND RIGHT STEER" : "HOLD LB AND TURN THE PHONE TO AIM. RT FIRES";
  if (s.phase === "intro") caption(g, v, "THE VAN DRIVES ITSELF", aim, C.pale);
  else if (s.phase === "dark" && s.clock < 3) caption(g, v, `WAVE ${s.wave + 1} OF 3`, s.wave ? (v.keys ? "DODGE THE MINES" : "LET GO OF LB TO DODGE THE MINES") : aim, C.warn);
  else if (s.phase === "boss" && s.boss.t < 3.4) caption(g, v, "THE JAMMER", "DODGE, THEN HIT IT WHEN IT OPENS", C.bad);
  else if (home) caption(g, v, "SIGNAL CLEAR", "TAKE IT HOME", C.good);
  if (s.phase === "boss") {
    const b = s.boss;
    for (let i = 0; i < 3; i++) {
      const hp = i < b.left - 1 ? 1 : i === b.left - 1 ? (b.node ? b.node.hp / jam.NODE_HP : 1) : 0;
      g.fillStyle = C.line;
      g.fillRect(174 + i * 46, 14, 40, 5);
      g.fillStyle = C.bad;
      g.fillRect(174 + i * 46, 14, Math.round(40 * hp), 5);
    }
  }
}

function drone(g, d, v) {
  const { drone: img } = pictures();
  const w = Math.max(10, Math.round(4.4 * project(0, 0, d.ahead).k * d.in));
  const h = Math.round((w * 18) / 30);
  const x = Math.round(d.x - w / 2);
  const y = Math.round(d.y - h / 2);
  g.drawImage(d.hurt > 0.4 ? flash(img) : img, x, y, w, h);
  g.fillStyle = C.ink2;
  if (Math.floor(v.t * 30) % 2) {
    g.fillRect(x, y + 2, Math.round(w * 0.42), 1);
    g.fillRect(x + Math.round(w * 0.58), y + 2, Math.round(w * 0.42), 1);
  }
}

function mine(g, p, t) {
  const r = Math.max(2, Math.round(1.05 * p.k));
  const x = Math.round(p.x);
  const y = Math.round(p.y);
  const on = Math.floor(t * 8) % 2;
  g.fillStyle = on ? "rgba(244,99,95,.35)" : "rgba(244,99,95,.16)";
  g.fillRect(x - r * 2, y - Math.round(r * 0.5), r * 4, Math.max(1, r));
  g.fillStyle = C.dusk;
  g.fillRect(x - r, y - r, r * 2, r);
  g.fillStyle = on ? C.bad : "#8a2f3a";
  g.fillRect(x - Math.ceil(r / 2), y - Math.round(r * 1.4), r, Math.max(1, Math.round(r * 0.6)));
}

function boss(g, s, v) {
  const b = s.boss;
  if (!b.k) return;
  const k = b.k;
  const x = Math.round(b.x);
  const y = Math.round(b.y);
  const hit = b.hurt > 0.4;
  const box = (c, bx, by, w, h) => {
    g.fillStyle = hit ? C.ink : c;
    g.fillRect(Math.round(x + bx * k), Math.round(y + by * k), Math.ceil(w * k), Math.ceil(h * k));
  };
  // Four rotors, a slab of a body, and a dish pointed at everybody.
  for (const e of [-1, 1]) {
    box(C.haze, e < 0 ? -9 : 3, -1.6, 6, 0.5);
    box(C.ink3, e * 8.2 - 0.2, -3, 0.4, 1.5);
    g.fillStyle = Math.floor(v.t * 24) % 2 ? C.ink2 : C.ink3;
    g.fillRect(Math.round(x + (e * 8.2 - 2.6) * k), Math.round(y - 3.1 * k), Math.round(5.2 * k), 1);
  }
  box(C.dusk, -4, -2.2, 8, 3.6);
  box(C.haze, -4, -2.2, 8, 0.4);
  box("#1a1836", -3.2, -1.2, 6.4, 1.8);
  for (let i = 0; i < 5; i++) box(Math.floor(v.t * 6 + i) % 5 === 0 ? C.warn : C.line, -2.9 + i * 1.25, -0.7, 0.7, 0.7);
  box(C.ink3, -0.3, -4, 0.6, 2);
  g.strokeStyle = hit ? C.ink : C.pale;
  g.lineWidth = 2;
  g.beginPath();
  g.arc(x, y - 5 * k, 2.2 * k, 0.15 * Math.PI, 0.85 * Math.PI);
  g.stroke();
  for (let i = 0; i < 3; i++) {
    const q = (v.t * 0.8 + i / 3) % 1;
    g.globalAlpha = (1 - q) * 0.7;
    g.strokeStyle = C.bad;
    g.lineWidth = 1;
    g.beginPath();
    g.arc(x, y - 5 * k, (1 + q * 7) * k, 1.15 * Math.PI, 1.85 * Math.PI);
    g.stroke();
  }
  g.globalAlpha = 1;

  jam.NODES.forEach(([dx, dy], i) => {
    const gone = i < 3 - b.left;
    const now = i === 3 - b.left;
    const nx = Math.round(x + dx * k);
    const ny = Math.round(y - dy * k);
    const r = 8;
    g.fillStyle = C.ink3;
    g.fillRect(nx - r, ny - r, r * 2, r * 2);
    g.fillStyle = gone ? C.night : C.dusk;
    g.fillRect(nx - r + 1, ny - r + 1, r * 2 - 2, r * 2 - 2);
    if (gone) return;
    if (now && b.open && b.node) {
      g.fillStyle = b.node.hurt > 0.4 ? C.ink : Math.floor(v.t * 10) % 2 ? C.warn : C.bad;
      g.fillRect(nx - 5, ny - 5, 10, 10);
      g.fillStyle = C.ink;
      g.fillRect(nx - 2, ny - 2, 4, 4);
    } else {
      g.fillStyle = C.haze;
      g.fillRect(nx - 5, ny - 1, 10, 2);
    }
  });
}

export const SCENES = { hotwire, drive: theDrive, gap: theGap, jam: theJam };
