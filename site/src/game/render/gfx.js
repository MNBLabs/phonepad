/** The pixel kit: colours, lettering and pictures, all drawn here in code. */

/** The site's own colours; see docs/design.md. The blues between are mixed. */
export const C = {
  night: "#0b0b14", hi: "#15152a", line: "#24243c", deep: "#1c1b36", dusk: "#2c2a55",
  haze: "#46427f", accent: "#5a4fe6", brand: "#8178ff", pale: "#b9b4ff", ink: "#f3f2ff",
  ink2: "#9b99b8", ink3: "#66648a", good: "#4fd38e", warn: "#f2b84b", bad: "#f4635f",
};

const hex = (c) => [1, 3, 5].map((i) => parseInt(c.slice(i, i + 2), 16));
const mixed = new Map();
/** Cached: this is asked for hundreds of times a frame. */
export function mix(a, b, t) {
  const q = Math.round(Math.max(0, Math.min(1, t)) * 16);
  const key = a + b + q;
  let v = mixed.get(key);
  if (!v) {
    const [p, r] = [hex(a), hex(b)];
    v = `rgb(${p.map((x, i) => Math.round(x + ((r[i] - x) * q) / 16)).join(",")})`;
    mixed.set(key, v);
  }
  return v;
}

/** A number from 0 to 1 that is always the same for the same place. */
export const hash = (n) => {
  const x = Math.sin(n * 127.1 + 311.7) * 43758.5453;
  return x - Math.floor(x);
};

// --- lettering ---------------------------------------------------------------
// Five wide, seven tall, one row per group.

const GLYPHS = {
  A: "01110 10001 10001 11111 10001 10001 10001", B: "11110 10001 10001 11110 10001 10001 11110",
  C: "01110 10001 10000 10000 10000 10001 01110", D: "11110 10001 10001 10001 10001 10001 11110",
  E: "11111 10000 10000 11110 10000 10000 11111", F: "11111 10000 10000 11110 10000 10000 10000",
  G: "01110 10001 10000 10111 10001 10001 01110", H: "10001 10001 10001 11111 10001 10001 10001",
  I: "11111 00100 00100 00100 00100 00100 11111", J: "00111 00010 00010 00010 00010 10010 01100",
  K: "10001 10010 10100 11000 10100 10010 10001", L: "10000 10000 10000 10000 10000 10000 11111",
  M: "10001 11011 10101 10101 10001 10001 10001", N: "10001 11001 11001 10101 10011 10011 10001",
  O: "01110 10001 10001 10001 10001 10001 01110", P: "11110 10001 10001 11110 10000 10000 10000",
  Q: "01110 10001 10001 10001 10101 10010 01101", R: "11110 10001 10001 11110 10100 10010 10001",
  S: "01111 10000 10000 01110 00001 00001 11110", T: "11111 00100 00100 00100 00100 00100 00100",
  U: "10001 10001 10001 10001 10001 10001 01110", V: "10001 10001 10001 10001 10001 01010 00100",
  W: "10001 10001 10001 10101 10101 11011 10001", X: "10001 10001 01010 00100 01010 10001 10001",
  Y: "10001 10001 01010 00100 00100 00100 00100", Z: "11111 00001 00010 00100 01000 10000 11111",
  0: "01110 10001 10011 10101 11001 10001 01110", 1: "00100 01100 00100 00100 00100 00100 01110",
  2: "01110 10001 00001 00110 01000 10000 11111", 3: "11110 00001 00001 01110 00001 00001 11110",
  4: "00010 00110 01010 10010 11111 00010 00010", 5: "11111 10000 11110 00001 00001 10001 01110",
  6: "01110 10000 10000 11110 10001 10001 01110", 7: "11111 00001 00010 00100 01000 01000 01000",
  8: "01110 10001 10001 01110 10001 10001 01110", 9: "01110 10001 10001 01111 00001 00001 01110",
  ".": "00000 00000 00000 00000 00000 01100 01100", ",": "00000 00000 00000 00000 00110 00100 01000",
  ":": "00000 01100 01100 00000 01100 01100 00000", "!": "00100 00100 00100 00100 00100 00000 00100",
  "?": "01110 10001 00001 00110 00100 00000 00100", "'": "00100 00100 01000 00000 00000 00000 00000",
  "-": "00000 00000 00000 11111 00000 00000 00000", "+": "00000 00100 00100 11111 00100 00100 00000",
  "/": "00001 00001 00010 00100 01000 10000 10000", "%": "11001 11001 00010 00100 01000 10011 10011",
  ">": "01000 00100 00010 00001 00010 00100 01000", "<": "00010 00100 01000 10000 01000 00100 00010",
  "(": "00010 00100 01000 01000 01000 00100 00010", ")": "01000 00100 00010 00010 00010 00100 01000",
  "^": "00100 01110 10101 00100 00100 00100 00100", "~": "00100 00100 00100 00100 10101 01110 00100",
  "&": "01100 10010 10100 01000 10101 10010 01101",
};

export const canvas = (w, h) => Object.assign(document.createElement("canvas"), { width: w, height: h });

/** Lettering is tinted once per colour and then only copied. */
const sheets = new Map();
const ORDER = Object.keys(GLYPHS);
function sheet(colour) {
  let s = sheets.get(colour);
  if (s) return s;
  s = canvas(ORDER.length * 6, 7);
  const g = s.getContext("2d");
  g.fillStyle = colour;
  ORDER.forEach((ch, n) =>
    GLYPHS[ch].split(" ").forEach((row, y) => {
      for (let x = 0; x < 5; x++) if (row[x] === "1") g.fillRect(n * 6 + x, y, 1, 1);
    }),
  );
  sheets.set(colour, s);
  return s;
}

export const width = (str, size = 1) => String(str).length * 6 * size - size;

export function text(g, str, x, y, { colour = C.ink, size = 1, align = "left", under = null } = {}) {
  str = String(str).toUpperCase();
  const w = width(str, size);
  x = Math.round(align === "center" ? x - w / 2 : align === "right" ? x - w : x);
  y = Math.round(y);
  if (under) {
    const d = Math.max(1, Math.ceil(size / 2));
    text(g, str, x + d, y + d, { colour: under, size });
  }
  const s = sheet(colour);
  for (let i = 0; i < str.length; i++) {
    const n = ORDER.indexOf(str[i]);
    if (n >= 0) g.drawImage(s, n * 6, 0, 5, 7, x + i * 6 * size, y, 5 * size, 7 * size);
  }
  return w;
}

// --- pictures ------------------------------------------------------------------

export function picture(rows, colours) {
  const c = canvas(rows[0].length, rows.length);
  const g = c.getContext("2d");
  rows.forEach((row, y) => {
    for (let x = 0; x < row.length; x++) {
      const k = colours[row[x]];
      if (k) {
        g.fillStyle = k;
        g.fillRect(x, y, 1, 1);
      }
    }
  });
  return c;
}

function drawn(w, h, draw) {
  const c = canvas(w, h);
  const g = c.getContext("2d");
  draw((colour, x, y, ww, hh) => {
    g.fillStyle = colour;
    g.fillRect(x, y, ww, hh);
  }, g);
  return c;
}

let art = null;
/** Every picture in the game, made on first use. */
export function pictures() {
  if (art) return art;
  const suit = {
    a: C.good, l: C.ink3, h: C.pale, v: C.night, s: C.warn, p: C.haze, j: C.accent, g: C.ink, t: C.dusk, b: C.ink2,
  };
  const top = [
    "..a...........", "..l..hhhh.....", "..l.hhhhhh....", "..l.hhvvvv....", "..l.hhvvvv....", "..l..hhhh.....",
    ".pppsssss.....", ".pppjjjjj.....", "spppjjjjj.....", ".pppjjjjjj....", ".pppjjjjjg....", "....jjjjj.....",
  ];
  const legs = {
    stand: ["....ttttt.....", "....ttttt.....", "....tt.tt.....", "....tt.tt.....", "....tt.tt.....", "....bb.bbb...."],
    runA: ["....ttttt.....", "...ttttttt....", "..ttt..ttt....", ".btt....tt....", ".bb......tt...", ".........bbb.."],
    runB: ["....ttttt.....", "....ttttt.....", ".....tttt.....", "....btttt.....", "....bb.tt.....", ".......bbb...."],
    air: ["....tttttt....", "....ttttttt...", "...ttt..ttb...", "..tt.....bb...", ".bb...........", ".b............"],
    hang: ["....ttttt.....", "....ttttt.....", "...ttttt......", "...tt.tt......", "..ttt.tt......", "..bb.bb......."],
  };
  const who = Object.fromEntries(Object.entries(legs).map(([k, l]) => [k, picture([...top, ...l], suit)]));

  // The courier's van, from behind. Tall, square, and nobody's sports car.
  const van = drawn(58, 58, (r) => {
    r(C.night, 6, 50, 11, 8); r(C.night, 41, 50, 11, 8);
    r(C.dusk, 8, 52, 7, 6); r(C.dusk, 43, 52, 7, 6);
    r(C.haze, 5, 8, 48, 42); r(C.brand, 7, 6, 44, 42); r(C.pale, 9, 6, 40, 2);
    r(C.accent, 7, 36, 44, 12); r(C.haze, 28, 10, 2, 38);
    r(C.night, 11, 12, 15, 13); r(C.night, 32, 12, 15, 13);
    r(C.dusk, 12, 13, 13, 3); r(C.dusk, 33, 13, 13, 3);
    r(C.bad, 8, 38, 5, 7); r(C.bad, 45, 38, 5, 7);
    r(C.ink2, 20, 40, 18, 6); r(C.night, 22, 42, 14, 2);
    r(C.dusk, 4, 48, 50, 3);
    r(C.ink3, 44, 0, 1, 6); r(C.good, 43, 0, 3, 2);
  });
  const brakes = drawn(58, 58, (r) => {
    r("#ffb3ae", 8, 38, 5, 7); r("#ffb3ae", 45, 38, 5, 7);
    r("rgba(244,99,95,.35)", 5, 36, 11, 12); r("rgba(244,99,95,.35)", 42, 36, 11, 12);
  });
  const traffic = [C.ink3, C.haze, "#4b6f86"].map((body, i) =>
    drawn(48, 34 + i * 6, (r) => {
      const h = 34 + i * 6;
      r(C.night, 5, h - 7, 9, 7); r(C.night, 34, h - 7, 9, 7);
      r(body, 3, 12, 42, h - 16); r(body, 8, 2, 32, 12);
      r(C.night, 11, 4, 26, 9); r(C.dusk, 12, 5, 24, 2);
      r(C.bad, 4, h - 16, 7, 4); r(C.bad, 37, h - 16, 7, 4);
      r(C.ink2, 18, h - 13, 12, 4); r(C.night, 3, h - 7, 42, 2);
    }),
  );
  const drone = drawn(30, 18, (r) => {
    r(C.ink3, 1, 3, 11, 1); r(C.ink3, 18, 3, 11, 1);
    r(C.ink2, 6, 3, 1, 4); r(C.ink2, 23, 3, 1, 4); r(C.haze, 6, 6, 18, 2);
    r(C.dusk, 9, 5, 12, 10); r(C.haze, 10, 5, 10, 2); r(C.bad, 12, 9, 6, 4); r("#ffd0cd", 14, 10, 2, 2);
    r(C.ink3, 9, 15, 2, 3); r(C.ink3, 19, 15, 2, 3);
  });
  art = { who, van, brakes, traffic, drone };
  return art;
}

/** A picture all in white, for the moment something is hit. */
const flashes = new WeakMap();
export function flash(img) {
  let f = flashes.get(img);
  if (!f) {
    f = canvas(img.width, img.height);
    const g = f.getContext("2d");
    g.drawImage(img, 0, 0);
    g.globalCompositeOperation = "source-in";
    g.fillStyle = C.ink;
    g.fillRect(0, 0, f.width, f.height);
    flashes.set(img, f);
  }
  return f;
}

/**
 * The mark on its light: the signal the courier is carrying it to. The path is
 * brand/mark.svg itself, and this is the only place in the game with the
 * gradient, as everywhere else.
 */
let beaconArt = null;
export function beacon(paths) {
  if (beaconArt) return beaconArt;
  const n = 64;
  beaconArt = canvas(n, n);
  const g = beaconArt.getContext("2d");
  const light = (x, y, r, c) => {
    const f = g.createRadialGradient(x, y, 0, x, y, r);
    f.addColorStop(0, c);
    f.addColorStop(1, `${c}00`);
    g.fillStyle = f;
    g.fillRect(0, 0, n, n);
  };
  g.beginPath();
  g.arc(32, 32, 27, 0, 7);
  g.clip();
  g.fillStyle = "#8178ff";
  g.fillRect(0, 0, n, n);
  light(16, 14, 34, "#ffe99e");
  light(50, 50, 32, "#ff009b");
  g.translate(8, 8);
  g.scale(48 / 128, 48 / 128);
  g.lineWidth = 10.1935;
  g.strokeStyle = "#ffffff";
  for (const d of paths) g.stroke(new Path2D(d));
  return beaconArt;
}
export const hasBeacon = () => beaconArt;

/** Rings going out from the signal, for the places where it is close. */
export function glow(g, x, y, size, t, still) {
  if (!beaconArt) return;
  g.drawImage(beaconArt, Math.round(x - size / 2), Math.round(y - size / 2), size, size);
  if (still) return;
  g.strokeStyle = C.brand;
  g.lineWidth = 1;
  for (let i = 0; i < 2; i++) {
    const p = (t * 0.4 + i / 2) % 1;
    g.globalAlpha = 0.5 * (1 - p);
    g.beginPath();
    g.arc(x, y, size * (0.5 + p * 0.55), 0, 7);
    g.stroke();
  }
  g.globalAlpha = 1;
}

// --- shared furniture ------------------------------------------------------------

export function panel(g, x, y, w, h, edge = C.line) {
  g.fillStyle = "rgba(11,11,20,.9)";
  g.fillRect(x, y, w, h);
  g.fillStyle = edge;
  g.fillRect(x + 1, y, w - 2, 1);
  g.fillRect(x + 1, y + h - 1, w - 2, 1);
  g.fillRect(x, y + 1, 1, h - 2);
  g.fillRect(x + w - 1, y + 1, 1, h - 2);
}

export function bars(g, x, y, n, blink, size = 1) {
  for (let i = 0; i < 4; i++) {
    const h = (3 + i * 3) * size;
    g.fillStyle = i < n ? (n === 1 ? (blink ? C.bad : C.warn) : C.good) : C.line;
    g.fillRect(x + i * 5 * size, y + 12 * size - h, 4 * size, h);
  }
}

/** Night, stars, and a city with its lights off. */
export function sky(g, t, shift = 0, horizon = 112, lit = 0) {
  for (let i = 0; i < 6; i++) {
    g.fillStyle = mix(C.night, C.dusk, (i / 6) ** 2 * 0.9);
    g.fillRect(0, Math.floor((i * horizon) / 6), 480, Math.ceil(horizon / 6) + 1);
  }
  for (let i = 0; i < 46; i++) {
    const x = (((hash(i) * 560 - shift * 0.15) % 480) + 480) % 480;
    const on = hash(i + Math.floor(t * 1.5) * 0.013) > 0.12;
    g.fillStyle = on ? C.ink3 : C.line;
    g.fillRect(Math.floor(x), Math.floor(hash(i + 50) * horizon * 0.62), 1, 1);
  }
  for (const [n, base, far, colour] of [[26, 30, 0.35, "#17162e"], [20, 22, 0.7, "#121124"]]) {
    const step = 34;
    const off = shift * far;
    const first = Math.floor(off / step) - 1;
    for (let i = 0; i < n; i++) {
      const k = first + i;
      const h = base * (0.35 + hash(k + n) * 0.95);
      const x = Math.floor(k * step - off);
      g.fillStyle = colour;
      g.fillRect(x, Math.floor(horizon - h), step - 6 + Math.floor(hash(k) * 8), Math.ceil(h) + 1);
      if (lit > 0) {
        for (let w = 0; w < 5; w++) {
          if (hash(k * 9 + w) < lit) {
            g.fillStyle = hash(k + w * 3) > 0.5 ? C.warn : C.pale;
            g.fillRect(x + 4 + (w % 3) * 8, Math.floor(horizon - h + 4 + Math.floor(w / 3) * 6), 2, 2);
          }
        }
      }
    }
  }
}
