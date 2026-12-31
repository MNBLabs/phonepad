/** Stage 1. Match the prompts, then hold the revs in the green. */
import { BTN, pressed } from "../core/input.js";
import { clamp, ease, rand } from "../core/math.js";
import { newState, say, checkpoint } from "../core/stage.js";

const { A, B, X, Y, UP, DOWN, LEFT, RIGHT } = BTN;
export const WIRES = [UP, DOWN, LEFT, RIGHT, A, B, X, Y];
/** How long a prompt waits before it starts counting against you. */
export const PATIENCE = 2.2;
export const GREEN = [0.52, 0.78];
const HOLD = 2;

export const par = 18;

export function create(seed = 1) {
  const s = newState(seed, { phase: "wires", order: [], at: 0, wait: 0, spark: 0, slow: 0, rev: 0, hold: 0 });
  // Each one once, the D-pad and the letters turn about, so that every button
  // is proved and no thumb is asked twice running.
  const shuffle = (list) => {
    for (let i = list.length - 1; i > 0; i--) {
      const j = Math.floor(rand(s) * (i + 1));
      [list[i], list[j]] = [list[j], list[i]];
    }
    return list;
  };
  const pad = shuffle([UP, DOWN, LEFT, RIGHT]);
  const letters = shuffle([A, B, X, Y]);
  s.order = pad.flatMap((b, i) => [b, letters[i]]);
  checkpoint(s);
  return s;
}

export function step(s, input, dt) {
  s.spark = Math.max(0, s.spark - dt * 3);
  if (s.phase === "wires") {
    s.wait += dt;
    if (s.wait > PATIENCE) s.slow += dt;
    const want = s.order[s.at];
    if (pressed(input, want)) {
      say(s, "wire", { n: s.at });
      s.at++;
      s.wait = 0;
      if (s.at === s.order.length) {
        s.phase = "revs";
        say(s, "crank");
      }
    } else if (WIRES.some((b) => pressed(input, b))) {
      s.spark = 1;
      s.stats.lost++;
      say(s, "spark");
    }
    return;
  }
  // The needle is heavy on purpose. A trigger that is only ever on or off can
  // still be held in the green by feathering it.
  s.rev = ease(s.rev, input.gas, input.gas > s.rev ? 1.9 : 1.5, dt);
  const inGreen = s.rev >= GREEN[0] && s.rev <= GREEN[1];
  s.hold = clamp(s.hold + (inGreen ? dt : -dt * 0.6), 0, HOLD);
  s.revShare = s.hold / HOLD;
  if (s.hold >= HOLD) {
    s.done = true;
    say(s, "engine");
  }
}
