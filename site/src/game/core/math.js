export const clamp = (v, lo, hi) => (v < lo ? lo : v > hi ? hi : v);
export const lerp = (a, b, t) => a + (b - a) * t;
/** 0 at a, 1 at b, smooth at both ends. */
export const smooth = (a, b, v) => {
  const t = clamp((v - a) / (b - a), 0, 1);
  return t * t * (3 - 2 * t);
};
/** Move towards a target at the same pace whatever the frame rate. */
export const ease = (v, to, perSecond, dt) => to + (v - to) * Math.exp(-perSecond * dt);

/**
 * Random numbers that live in the state they are used from, so a run can be
 * rewound to a checkpoint, or replayed in a test, and come out the same.
 */
export function rand(s) {
  s.seed = (s.seed * 1664525 + 1013904223) >>> 0;
  return s.seed / 4294967296;
}
