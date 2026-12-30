/**
 * Every way of playing, turned into one shape.
 *
 * The game reads the pad exactly as any other game would, through Windows and
 * the browser's Gamepad API, with an ordinary dead band. Nothing here knows
 * about PhonePad: if the phone works here, it works elsewhere.
 */
import { clamp, ease } from "./math.js";

/** Indices of the standard gamepad mapping. */
export const BTN = {
  A: 0, B: 1, X: 2, Y: 3, LB: 4, RB: 5, LT: 6, RT: 7,
  VIEW: 8, MENU: 9, LS: 10, RS: 11, UP: 12, DOWN: 13, LEFT: 14, RIGHT: 15,
};

export const DEAD_ZONE = 0.15;

/** A round dead band, rescaled so the travel starts from nothing at its edge. */
export function stick(x, y, dead = DEAD_ZONE) {
  const m = Math.hypot(x, y);
  if (!(m > dead)) return [0, 0];
  const k = Math.min(1, (m - dead) / (1 - dead)) / m;
  return [x * k, y * k];
}

/** What a stage is given each step. `ay` is positive upwards. */
export const idle = () => ({
  x: 0, y: 0, ax: 0, ay: 0, gas: 0, brake: 0, held: 0, hit: 0,
  /** Steering is on or off, so stages forgive more. */
  digital: false,
  /** Where a mouse points, in screen pixels, instead of `ax` and `ay`. */
  point: null,
  /** A second controller, which takes over the aiming where there is any. */
  gunner: null,
});

export const down = (i, b) => (i.held & (1 << b)) !== 0;
export const pressed = (i, b) => (i.hit & (1 << b)) !== 0;
export const firing = (i) => i.gas > 0.3 || down(i, BTN.RB);

export function readPad(pad) {
  const i = idle();
  const a = pad.axes;
  [i.x, i.y] = stick(a[0] ?? 0, a[1] ?? 0);
  const [rx, ry] = stick(a[2] ?? 0, a[3] ?? 0);
  i.ax = rx;
  i.ay = -ry;
  pad.buttons.forEach((b, n) => {
    if (n < 16 && (b.pressed || b.value > 0.5)) i.held |= 1 << n;
  });
  i.brake = pad.buttons[BTN.LT]?.value ?? 0;
  i.gas = pad.buttons[BTN.RT]?.value ?? 0;
  return i;
}

/** Keys by physical position, so the layout of the keyboard does not matter. */
const KEYS = {
  Space: BTN.A, KeyZ: BTN.A, KeyX: BTN.B, KeyC: BTN.X, KeyV: BTN.Y,
  ShiftLeft: BTN.LB, ShiftRight: BTN.LB, KeyF: BTN.RT,
  ArrowUp: BTN.UP, ArrowDown: BTN.DOWN, ArrowLeft: BTN.LEFT, ArrowRight: BTN.RIGHT,
  KeyW: BTN.UP, KeyS: BTN.DOWN, KeyA: BTN.LEFT, KeyD: BTN.RIGHT,
};
export const isGameKey = (code) => code in KEYS;

/** What to call each button when it is a keyboard being played. */
export const KEY_NAMES = {
  [BTN.A]: "Z", [BTN.B]: "X", [BTN.X]: "C", [BTN.Y]: "V", [BTN.LB]: "SHIFT",
  [BTN.RT]: "F", [BTN.LT]: "DOWN", [BTN.UP]: "UP", [BTN.DOWN]: "DOWN",
  [BTN.LEFT]: "LEFT", [BTN.RIGHT]: "RIGHT", [BTN.MENU]: "ESC",
};

export function readKeys(keys, mouse) {
  const i = idle();
  i.digital = true;
  for (const code of keys) if (code in KEYS) i.held |= 1 << KEYS[code];
  if (mouse?.down) i.held |= 1 << BTN.RT;
  if (mouse?.at) i.point = mouse.at;
  // Up and down are the pedals where there are pedals. Firing is the same
  // input as the throttle on a pad, so it is here too.
  i.gas = down(i, BTN.UP) || down(i, BTN.RT) ? 1 : 0;
  i.brake = down(i, BTN.DOWN) ? 1 : 0;
  return i;
}

/**
 * Adds what depends on the moment before: which buttons have just gone down,
 * and a D-pad or arrow key eased into something like a stick.
 */
export class InputMemory {
  held = 0;
  key = 0;

  next(i, dt) {
    i.hit = i.held & ~this.held;
    this.held = i.held;
    const way = (down(i, BTN.RIGHT) ? 1 : 0) - (down(i, BTN.LEFT) ? 1 : 0);
    // Letting go is quicker than pressing: that is what makes tapping useful.
    this.key = ease(this.key, way, way === 0 ? 11 : 5, dt);
    if (Math.abs(this.key) < 0.01) this.key = 0;
    if (Math.abs(i.x) < 0.01 && this.key !== 0) {
      i.x = clamp(this.key, -1, 1);
      i.digital = true;
    }
    return i;
  }

  /** So a button held through a menu is not a press in the game. */
  swallow(i) {
    this.held = i.held;
  }
}
