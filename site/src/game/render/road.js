/** The road, drawn a row at a time from the horizon to the bumper. */
import { SEG, HALF, VIEW } from "../sim/road.js";
import { lerp } from "../core/math.js";
import { C, mix, hash, pictures } from "./gfx.js";

const FAR = 72;
/** How far a curve carries the road sideways, in metres for each piece squared. */
const SWEEP = 0.055;

/** Works out where every piece of road is this frame. */
export function layRoad(track, car) {
  const base = Math.floor(car.z / SEG);
  const within = car.z / SEG - base;
  const here = track.at(car.z);
  const next = track.at(car.z + SEG);
  const y0 = lerp(here.y, next.y, within);
  const camX = car.x * HALF * 0.82;
  const rows = [];
  let across = 0;
  let lean = -here.curve * SWEEP * within;
  // A loop's height does not meet itself where it joins, so follow the slope
  // from piece to piece rather than trusting the numbers.
  let y = here.y - y0;
  let last = here.y;
  for (let i = -1; i < FAR; i++) {
    const z = (base + i) * SEG;
    const seg = track.at(z);
    if (i > 0) {
      const d = seg.y - last;
      y += Math.abs(d) > 4 ? 0 : d;
      lean += seg.curve * SWEEP;
      across += lean;
    }
    last = seg.y;
    const d = z - car.z + VIEW.back;
    if (d < 2.2) continue;
    const k = VIEW.focal / d;
    rows.push({
      i: base + i, seg, z, k,
      x: VIEW.w / 2 + (across - camX) * k,
      y: VIEW.horizon + (VIEW.height - y) * k,
      w: HALF * seg.width * k,
      fog: Math.min(1, Math.max(0, (d - 60) / 280)),
    });
  }
  const at = (z, x) => {
    const n = rows.findIndex((r) => r.z > z);
    if (n <= 0) return null;
    const [a, b] = [rows[n - 1], rows[n]];
    // Along the ground, distance is even in 1/k and not in screen rows.
    const t = (z - a.z) / SEG;
    const ik = lerp(1 / a.k, 1 / b.k, t);
    const k = 1 / ik;
    const u = (k - a.k) / (b.k - a.k || 1);
    return { x: lerp(a.x, b.x, u) + x * HALF * k, y: lerp(a.y, b.y, u), k, fog: a.fog };
  };
  return { rows, at, camX };
}

export function drawRoad(g, road, t) {
  const { rows } = road;
  let top = VIEW.h;
  // What is nearer hides what is behind a crest, so remember how high the
  // ground has reached while going out, then paint coming back.
  const seen = rows.map((r) => {
    const show = r.y < top;
    if (show) top = r.y;
    return show;
  });
  g.fillStyle = C.night;
  g.fillRect(0, Math.floor(top), VIEW.w, VIEW.h - Math.floor(top));
  for (let n = rows.length - 2; n >= 0; n--) {
    const a = rows[n];
    const b = rows[n + 1];
    if (!seen[n + 1] && a.y <= b.y) continue;
    const y0 = Math.max(0, Math.ceil(b.y));
    const y1 = Math.min(VIEW.h, Math.ceil(a.y));
    if (y1 <= y0) continue;
    const s = a.seg;
    const odd = Math.floor(a.i / 3) % 2 === 0;
    const f = a.fog;
    const ground = s.bridge || s.gone ? null : mix(odd ? "#12112a" : "#0f0e22", C.night, f);
    const tar = mix(s.gone ? C.night : odd ? "#24233f" : "#212039", C.night, f * 0.9);
    const edge = mix(s.bridge ? C.pale : odd ? C.brand : C.haze, C.night, f * 0.85);
    const dash = Math.floor(a.i / 2) % 2 === 0 && !s.gone;
    for (let y = y0; y < y1; y++) {
      const u = (y - b.y) / (a.y - b.y);
      const x = b.x + (a.x - b.x) * u;
      const w = b.w + (a.w - b.w) * u;
      if (ground) {
        g.fillStyle = ground;
        g.fillRect(0, y, VIEW.w, 1);
      }
      if (s.gone) continue;
      const e = Math.max(1, w * 0.07);
      g.fillStyle = edge;
      g.fillRect(Math.round(x - w - e), y, Math.round(2 * (w + e)), 1);
      g.fillStyle = tar;
      g.fillRect(Math.round(x - w), y, Math.round(2 * w), 1);
      if (dash && !s.bridge && !s.alley) {
        g.fillStyle = mix(C.ink2, C.night, f);
        const d = Math.max(1, w * 0.025);
        g.fillRect(Math.round(x - w / 3 - d / 2), y, Math.ceil(d), 1);
        g.fillRect(Math.round(x + w / 3 - d / 2), y, Math.ceil(d), 1);
      }
      if (s.ramp && y % 3 === 0) {
        g.fillStyle = C.warn;
        g.fillRect(Math.round(x), y, Math.round(w), 1);
      }
    }
    side(g, a, t, road);
  }
}

/** What stands beside the road at this piece of it. */
function side(g, r, t) {
  const { seg: s, i, k } = r;
  if (s.gone) return;
  if (s.bridge) {
    if (i % 5) return;
    for (const e of [-1, 1]) {
      const x = Math.round(r.x + e * r.w * 1.25);
      const h = Math.round(9 * k);
      const w = Math.max(1, Math.round(0.35 * k));
      g.fillStyle = mix(C.haze, C.night, r.fog);
      g.fillRect(x - Math.floor(w / 2), Math.round(r.y) - h, w, h + Math.round(6 * k));
      g.fillStyle = Math.floor(t * 2 + i) % 2 ? C.bad : C.dusk;
      g.fillRect(x - 1, Math.round(r.y) - h - 1, 2, 2);
    }
    return;
  }
  if (s.alley) {
    // Two walls, close enough to touch.
    for (const e of [-1, 1]) {
      const x = r.x + e * r.w * 0.62;
      const h = 15 * k;
      const b = Math.max(1, SEG * k * k * 0.02 + 1.4 * k);
      g.fillStyle = mix(i % 2 ? "#1b1938" : "#161430", C.night, r.fog);
      const wx = e < 0 ? x - b * 3 : x;
      g.fillRect(Math.round(wx), Math.round(r.y - h), Math.ceil(b * 3), Math.ceil(h));
      if (i % 3 === 0 && k > 1.5) {
        g.fillStyle = mix(C.haze, C.night, r.fog);
        g.fillRect(Math.round(e < 0 ? x - k : x + 0.2 * k), Math.round(r.y - h * 0.6), Math.ceil(0.7 * k), Math.ceil(1.6 * k));
      }
    }
    return;
  }
  if (s.works) {
    if (i % 3) return;
    for (const e of [-1, 1]) {
      const x = r.x + e * r.w * 1.12;
      g.fillStyle = Math.floor(t * 4 + i) % 2 ? C.warn : C.dusk;
      g.fillRect(Math.round(x - 0.4 * k), Math.round(r.y - 1.6 * k), Math.ceil(0.8 * k), Math.ceil(1.6 * k));
    }
    return;
  }
  if (Math.abs(s.curve) > 2 && i % 3 === 0) {
    // Boards on the outside of a tight bend, pointing the way round it.
    const e = s.curve > 0 ? -1 : 1;
    const x = r.x + e * r.w * 1.35;
    const w = Math.ceil(2.6 * k);
    const h = Math.ceil(2 * k);
    g.fillStyle = mix(C.warn, C.night, r.fog * 0.8);
    g.fillRect(Math.round(x - w / 2), Math.round(r.y - h * 1.7), w, h);
    if (w > 6) {
      g.fillStyle = C.night;
      const d = s.curve > 0 ? 1 : -1;
      for (let q = 0; q < h; q++) {
        const o = (Math.abs(q - h / 2) / h) * w * 0.5;
        g.fillRect(Math.round(x + d * (w * 0.15 - o)), Math.round(r.y - h * 1.7) + q, Math.max(1, Math.round(w * 0.18)), 1);
      }
    }
    return;
  }
  if (i % 4) return;
  for (const e of [-1, 1]) {
    const n = i * 2 + e;
    if (hash(n) < 0.25) continue;
    const w = Math.round((7 + hash(n + 1) * 9) * k);
    const h = Math.round((9 + hash(n + 2) * 24) * k);
    const x = Math.round(r.x + e * (r.w * 1.45 + (2 + hash(n + 3) * 9) * k) - (e < 0 ? w : 0));
    if (x > VIEW.w || x + w < 0) continue;
    const y = Math.round(r.y);
    g.fillStyle = mix(hash(n + 4) > 0.5 ? "#1f1e40" : "#1a1937", C.night, r.fog);
    g.fillRect(x, y - h, w, h);
    g.fillStyle = mix(C.haze, C.night, Math.min(1, r.fog + 0.45));
    g.fillRect(x, y - h, w, Math.max(1, Math.round(0.25 * k)));
    // Windows come on as the signal goes by.
    const near = r.k > 2.2 ? Math.min(1, (r.k - 2.2) / 2.2) : 0;
    const step = Math.max(3, Math.round(2.6 * k));
    const size = Math.max(1, Math.round(1.1 * k));
    for (let wy = step; wy < h - 2 && wy < 190; wy += step) {
      for (let wx = Math.round(step * 0.6); wx < w - size; wx += step) {
        const on = hash(n * 13 + wx / step + (wy / step) * 7) < near * 0.6;
        if (!on && k < 1.2) continue;
        g.fillStyle = on ? (hash(n + wx + wy) > 0.35 ? C.warn : C.pale) : mix(C.night, C.dusk, 0.35);
        g.fillRect(x + wx, y - h + wy, size, size);
      }
    }
  }
}

/** Something standing on the road, scaled to its distance. */
export function standOn(g, p, img, metres, lift = 0) {
  if (!p || p.k < 0.6) return;
  const w = Math.max(2, Math.round(metres * p.k));
  const h = Math.max(2, Math.round((w * img.height) / img.width));
  g.drawImage(img, Math.round(p.x - w / 2), Math.round(p.y - h - lift * p.k), w, h);
}

/** The van, from just behind it. `lean` is in radians, on two wheels. */
export function drawVan(g, car, road, { lean = 0, braking = false, blink = false, t = 0 } = {}) {
  if (blink) return;
  const { van, brakes } = pictures();
  const k = VIEW.focal / VIEW.back;
  const x = VIEW.w / 2 + (car.x * HALF - road.camX) * k;
  const y = VIEW.horizon + VIEW.height * k - 2;
  const shake = car.v > 5 ? Math.round(Math.sin(t * 40) * Math.min(1, car.v / 60) * 0.7) : 0;
  g.save();
  g.translate(Math.round(x), Math.round(y) + 2);
  g.fillStyle = "rgba(5,5,12,.55)";
  g.fillRect(-31, -4, 62, 6);
  if (lean) {
    // It pivots on the wheels that are still down.
    const s = Math.sign(lean) * 22;
    g.translate(s, 0);
    g.rotate(lean);
    g.translate(-s, 0);
  } else {
    g.transform(1, 0, -car.wheel * 0.09, 1, 0, 0);
  }
  g.drawImage(van, -29, -58 + shake);
  if (braking) g.drawImage(brakes, -29, -58 + shake);
  g.restore();
}
