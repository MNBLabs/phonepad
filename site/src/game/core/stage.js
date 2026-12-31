/**
 * What every stage has in common: signal bars, checkpoints, and a list of what
 * just happened for the sound and the picture to react to.
 *
 * A stage's state is plain data. A checkpoint is a copy of it, and losing the
 * signal puts the copy back, so nothing can be half restored.
 */
export const BARS = 4;

export const newState = (seed, extra) => ({
  t: 0,
  bars: BARS,
  /** Data picked up. Here and not in `stats`, so a rewind takes back what will
   * be picked up again. */
  got: 0,
  safe: 0,
  lost: 0,
  done: false,
  seed,
  events: [],
  cp: null,
  stats: { lost: 0, drops: 0, bits: 0, bitsMax: 0, shots: 0, hits: 0, steady: 0, steadyT: 0 },
  ...extra,
});

export function pick(s, n = 1) {
  s.got += n;
  s.stats.bits = s.got;
}

export const say = (s, type, data) => s.events.push({ type, ...data });

export function checkpoint(s) {
  const { cp, events, stats, t, ...rest } = s;
  s.cp = structuredClone(rest);
}

function restore(s, bars) {
  Object.assign(s, structuredClone(s.cp));
  s.stats.bits = s.got;
  s.bars = bars;
  s.safe = 1.6;
}

/** Lose a bar. The last one costs a rewind, never the run. */
export function hurt(s, why) {
  if (s.safe > 0 || s.lost > 0 || s.done) return false;
  s.bars--;
  s.stats.lost++;
  s.safe = 1.3;
  say(s, "hurt", { why });
  if (s.bars <= 0) {
    s.stats.drops++;
    s.lost = 1.4;
    say(s, "lost");
  }
  return true;
}

/** Lose a bar and be put back at the checkpoint, for falling off things. */
export function fall(s, why) {
  if (s.lost > 0 || s.done) return;
  s.safe = 0;
  const left = s.bars - 1;
  hurt(s, why);
  if (left > 0) restore(s, left);
}

/** Advance a stage by one step, unless it is showing that the signal went. */
export function advance(stage, s, input, dt) {
  s.t += dt;
  if (s.lost > 0) {
    s.lost -= dt;
    if (s.lost <= 0) {
      restore(s, BARS);
      s.lost = 0;
      say(s, "back");
    }
    return;
  }
  s.safe = Math.max(0, s.safe - dt);
  if (!s.done) stage.step(s, input, dt);
}
