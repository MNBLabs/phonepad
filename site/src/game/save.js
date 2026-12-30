/** Scores and settings, in this browser and nowhere else. */
const KEY = "one-bar-left";
export const DEFAULTS = { music: 2, effects: 4, rumble: true, shake: true, aim: 3, flip: false };
const fresh = () => ({ v: 1, best: {}, run: null, options: { ...DEFAULTS } });

export function load() {
  try {
    const s = JSON.parse(localStorage.getItem(KEY));
    if (s?.v !== 1) return fresh();
    return { ...fresh(), ...s, options: { ...DEFAULTS, ...s.options } };
  } catch {
    return fresh(); // blocked, or not ours
  }
}

export function store(s) {
  try {
    localStorage.setItem(KEY, JSON.stringify(s));
  } catch {
    // Private windows may refuse. The game does not need it.
  }
}
