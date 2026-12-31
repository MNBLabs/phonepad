/** One Bar Left: the loop, the menus, and everything between the stages. */
import { Clock } from "./core/clock.js";
import { BTN, InputMemory, down, idle, isGameKey, pressed, readKeys, readPad } from "./core/input.js";
import { advance } from "./core/stage.js";
import { STAGES, rank } from "./sim/index.js";
import { C, bars, beacon, glow, hash, panel, pictures, sky, text } from "./render/gfx.js";
import { SCENES, button } from "./render/scenes.js";
import { Rumble } from "./rumble.js";
import { load, store } from "./save.js";
import { Sound } from "./audio.js";

const W = 480;
const H = 270;
const RANKS = { S: C.good, A: C.pale, B: C.warn, C: C.ink2 };
const RANK_POINTS = { S: 3, A: 2, B: 1, C: 0 };

const clockText = (t) => {
  const s = Math.floor(t);
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, "0")}.${Math.floor((t % 1) * 10)}`;
};

/** What each stage asks of you, on a pad and on a keyboard. */
const LESSONS = {
  hotwire: {
    line: "THE VAN WILL NOT START BY ITSELF",
    pad: [["D-PAD AND A B X Y", "MATCH THE WIRES"], ["RT", "HOLD THE REVS IN THE GREEN"]],
    keys: [["ARROWS AND Z X C V", "MATCH THE WIRES"], ["UP", "HOLD THE REVS IN THE GREEN"]],
  },
  drive: {
    line: "FAST ROADS, A BRIDGE IN THE WIND, AND A SHORT CUT",
    pad: [["TILT OR LEFT STICK", "STEER"], ["RT", "GO"], ["LT", "BRAKE"]],
    keys: [["LEFT AND RIGHT", "STEER"], ["UP", "GO"], ["DOWN", "BRAKE"]],
  },
  gap: {
    line: "THE ROAD IS OUT. THE ROOFS ARE NOT",
    pad: [["TILT OR LEFT STICK", "RUN, AND SWING IN TIME"], ["A", "JUMP, AND LET GO"], ["HOLD LB, TURN THE PHONE", "AIM YOUR LINE. RT THROWS"]],
    keys: [["LEFT AND RIGHT", "RUN, AND SWING IN TIME"], ["SPACE", "JUMP, AND LET GO"], ["MOUSE", "AIM YOUR LINE, CLICK THROWS"]],
  },
  jam: {
    line: "SOMETHING UP THERE IS BLOCKING THE SIGNAL",
    pad: [["TILT OR LEFT STICK", "STEER ROUND THE MINES"], ["HOLD LB, TURN THE PHONE", "AIM INSTEAD. OR USE THE RIGHT STICK"], ["RT", "FIRE"]],
    keys: [["LEFT AND RIGHT", "STEER ROUND THE MINES"], ["MOUSE", "AIM"], ["CLICK", "FIRE"]],
  },
};
const STORY = [
  "THE NETWORK WENT DOWN AT MIDNIGHT.",
  "ONE COURIER. ONE BAR LEFT.",
  "GET THE SIGNAL ACROSS THE CITY.",
];

export class Game {
  constructor(el, { mark, onResult, onDevice, onSay } = {}) {
    this.el = el;
    this.g = el.getContext("2d", { alpha: false });
    this.g.imageSmoothingEnabled = false;
    this.mark = mark;
    this.onResult = onResult;
    this.onDevice = onDevice;
    this.onSay = onSay;
    this.save = load();
    this.sound = new Sound();
    this.rumble = new Rumble();
    this.still = matchMedia("(prefers-reduced-motion: reduce)").matches;
    this.keys = new Set();
    this.mouse = { at: null, down: false };
    this.device = "keys";
    this.padIndex = -1;
    this.awakePads = new Set();
    this.mem = new InputMemory();
    this.menuMem = new InputMemory();
    this.clock = new Clock();
    this.t = 0;
    this.shake = 0;
    this.ouch = 0;
    this.nav = { way: 0, wait: 0 };
    this.view = {};
    this.applyOptions();
    beacon(mark);
    pictures();
    this.title();
    this.listen();
  }

  start() {
    this.last = performance.now();
    const frame = (now) => {
      const dt = Math.min(0.1, (now - this.last) / 1000);
      this.last = now;
      this.frame(dt);
      this.raf = requestAnimationFrame(frame);
    };
    this.raf = requestAnimationFrame(frame);
  }

  // --- what is being pressed ------------------------------------------------------

  listen() {
    const typing = (e) => e.target instanceof HTMLElement && /^(INPUT|TEXTAREA|SELECT)$/.test(e.target.tagName);
    addEventListener("keydown", (e) => {
      if (typing(e) || e.ctrlKey || e.metaKey || e.altKey) return;
      this.sound.wake();
      const own = isGameKey(e.code) || ["Enter", "Escape", "KeyP"].includes(e.code);
      if (!own || !this.focused()) return;
      e.preventDefault();
      if (!e.repeat) {
        this.use("keys");
        this.keys.add(e.code);
      }
    });
    addEventListener("keyup", (e) => this.keys.delete(e.code));
    addEventListener("blur", () => {
      this.keys.clear();
      this.mouse.down = false;
      this.pauseIfPlaying();
    });
    document.addEventListener("visibilitychange", () => document.hidden && this.pauseIfPlaying());
    addEventListener("gamepaddisconnected", (e) => {
      this.awakePads.delete(e.gamepad.index);
      if (e.gamepad.index === this.padIndex) {
        this.padIndex = -1;
        this.pauseIfPlaying();
      }
    });
    const point = (e) => {
      const r = this.el.getBoundingClientRect();
      this.mouse.at = { x: ((e.clientX - r.left) / r.width) * W, y: ((e.clientY - r.top) / r.height) * H };
    };
    this.el.addEventListener("pointermove", (e) => {
      point(e);
      if (Math.hypot(e.movementX, e.movementY) > 2) this.use("keys");
    });
    this.el.addEventListener("pointerdown", (e) => {
      this.sound.wake();
      this.el.focus({ preventScroll: true });
      point(e);
      this.use("keys");
      this.mouse.down = true;
      this.clicked = { ...this.mouse.at };
    });
    addEventListener("pointerup", () => (this.mouse.down = false));
  }

  /** Keys belong to the game only while it has the page's attention. */
  focused() {
    const a = document.activeElement;
    return a === this.el || a === document.body || a === null || document.fullscreenElement?.contains(this.el);
  }

  use(device) {
    if (this.device === device) return;
    this.device = device;
    this.onDevice?.(device);
  }

  /** Read everything once a frame. */
  read() {
    if (this.bot) return this.bot(this);
    const pads = [...(navigator.getGamepads?.() ?? [])].filter((p) => p?.connected && p.axes.length >= 4);
    let mine = null;
    let gunner = null;
    for (const p of pads) {
      const i = readPad(p);
      const busy = i.held || i.gas > 0.3 || i.brake > 0.3 || Math.hypot(i.x, i.y) > 0.5 || Math.hypot(i.ax, i.ay) > 0.5;
      if (busy) {
        if (this.padIndex < 0) this.padIndex = p.index;
        if (p.index === this.padIndex) {
          this.use("pad");
          if (!this.askedPad) this.sound.wake();
          this.askedPad = true;
        }
        this.awakePads.add(p.index);
      }
      if (p.index === this.padIndex) [mine, this.pad] = [i, p];
      else if (this.awakePads.has(p.index)) gunner = i;
    }
    if (this.device === "keys" || !mine) {
      const i = readKeys(this.keys, this.mouse);
      if (this.keys.has("Enter")) i.held |= 1 << BTN.A;
      if (this.keys.has("Escape") || this.keys.has("KeyP")) i.held |= 1 << BTN.MENU;
      return i;
    }
    mine.gunner = gunner;
    return mine;
  }

  // --- the frame --------------------------------------------------------------------

  frame(dt) {
    this.t += dt;
    const raw = this.read();
    if (raw.gunner && this.save.options.flip) raw.gunner.ay *= -1;
    if (this.save.options.flip) raw.ay *= -1;
    raw.aimSpeed = 0.55 + this.save.options.aim * 0.15;
    this.shake = Math.max(0, this.shake - dt * 3);
    this.ouch = Math.max(0, this.ouch - dt * 3);

    if (this.mode === "play") this.playing(raw, dt);
    else this.menus(raw, dt);

    const g = this.g;
    g.setTransform(1, 0, 0, 1, 0, 0);
    if (this.shake > 0 && this.save.options.shake && !this.still && this.mode === "play") {
      const a = this.shake * 5;
      g.translate(Math.round(Math.sin(this.t * 71) * a), Math.round(Math.cos(this.t * 83) * a));
    }
    this.draw(g, dt);
    this.clicked = null;
  }

  playing(raw, dt) {
    const { stage, s } = this.now;
    this.view.braking = raw.brake > 0.2;
    this.clock.advance(dt, (step) => {
      if (this.mode !== "play") return;
      const i = this.mem.next({ ...raw }, step);
      if (pressed(i, BTN.MENU)) {
        this.pause();
        return;
      }
      advance(stage, s, i, step);
      this.react(s);
      if (s.done) this.finish();
    });
    const revs = stage.id === "drive" || stage.id === "jam" ? s.car.v / 62 : stage.id === "hotwire" && s.phase === "revs" ? 0.12 + s.rev * 0.7 : null;
    this.sound.engine(this.mode === "play" && !s.done ? revs : null);
  }

  react(s) {
    for (const e of s.events) {
      if (e.type === "verge") {
        if (this.t - (this.lastVerge ?? 0) < 0.12) continue;
        this.lastVerge = this.t;
        this.shake = Math.max(this.shake, 0.12);
      }
      if (e.type === "hurt") {
        this.ouch = 1;
        this.shake = Math.max(this.shake, 0.7);
      }
      if (e.type === "boom" || e.type === "node") this.shake = 1;
      if (e.type === "burst") this.shake = Math.max(this.shake, 0.3);
      this.sound.play(e.type === "back" ? "back2" : e.type, e);
      this.rumble.play(e.why === "scrape" ? "scrape" : e.type, this.pad);
    }
    s.events.length = 0;
  }

  // --- moving between screens -----------------------------------------------------------

  show(mode, menu = null, extra = {}) {
    this.mode = mode;
    this.menu = menu;
    this.at = 0;
    this.since = this.t;
    Object.assign(this, extra);
    // Whatever is held down now was for the screen before.
    this.menuMem.swallow({ held: 0xffff });
    if (menu) this.tell();
  }

  /** For anyone not looking at the canvas. */
  tell() {
    const m = this.menu?.[this.at];
    if (m) this.onSay?.(`${m.label}${m.value ? `, ${m.value()}` : ""}`.toLowerCase());
  }

  title() {
    this.now = null;
    this.sound.engine(null);
    this.sound.song("title");
    this.show("title", [
      { label: "PLAY", go: () => this.begin() },
      { label: "STAGE SELECT", go: () => this.select() },
      { label: "HOW TO PLAY", go: () => this.show("how") },
      { label: "PAD CHECK", go: () => this.padCheck() },
      { label: "OPTIONS", go: () => this.options(() => this.title()) },
    ]);
  }

  begin() {
    this.run = { results: [], t: 0 };
    this.show("story", null, { onDone: () => this.card(0) });
  }

  select() {
    this.run = null;
    this.now = null;
    this.show("select", [
      ...STAGES.map((st, i) => ({ label: st.name, stage: st, go: () => this.card(i) })),
      { label: "BACK", go: () => this.title() },
    ], { onBack: () => this.title() });
  }

  padCheck() {
    this.rumble.play("hello", this.pad);
    this.show("pad", null, { hold: 0, reach: [0, 0, 0, 0], tried: 0 });
  }

  options(back) {
    const o = this.save.options;
    const level = (label, key) => ({
      label,
      level: () => o[key],
      value: () => `${o[key]} of 5`,
      change: (d) => (o[key] = Math.max(0, Math.min(5, o[key] + d))),
    });
    const flag = (label, key) => ({ label, value: () => (o[key] ? "ON" : "OFF"), change: () => (o[key] = !o[key]) });
    this.show("options", [
      level("MUSIC", "music"),
      level("SOUND", "effects"),
      flag("RUMBLE", "rumble"),
      flag("SCREEN SHAKE", "shake"),
      level("AIM SPEED", "aim"),
      flag("INVERT AIM", "flip"),
      { label: "FULL SCREEN", value: () => (document.fullscreenElement ? "ON" : "OFF"), change: () => this.fullScreen() },
      {
        label: "ERASE SCORES",
        value: () => (this.sure ? "SURE?" : ""),
        go: () => {
          if (this.sure) {
            this.save.best = {};
            this.save.run = null;
          }
          this.sure = !this.sure;
          store(this.save);
        },
      },
      { label: "BACK", go: back },
    ], { onBack: back, sure: false });
  }

  applyOptions() {
    const o = this.save.options;
    this.sound.music = o.music / 5;
    this.sound.effects = o.effects / 5;
    this.sound.levels();
    this.rumble.on = o.rumble;
    store(this.save);
  }

  async fullScreen() {
    try {
      if (document.fullscreenElement) await document.exitFullscreen();
      else await this.el.parentElement.requestFullscreen();
    } catch {
      this.notice("CLICK THE BUTTON UNDER THE GAME", 2.5);
    }
  }

  notice(line, long = 2) {
    this.note = { line, until: this.t + long };
  }

  card(i) {
    this.now = null;
    this.sound.engine(null);
    this.show("card", null, { index: i });
  }

  play(i) {
    const stage = STAGES[i];
    this.view = {};
    this.now = { stage, i, s: stage.create(Math.floor(Math.random() * 1e9) + 1) };
    this.clock.left = 0;
    this.mem.swallow({ held: 0xffff });
    this.sound.song({ hotwire: "title", drive: "drive", gap: "gap", jam: "jam" }[stage.id]);
    this.mode = "play";
    this.menu = null;
    this.onSay?.(`${stage.name.toLowerCase()}. ${LESSONS[stage.id].line.toLowerCase()}`);
  }

  pauseIfPlaying() {
    if (this.mode === "play" && !this.bot) this.pause();
  }

  pause() {
    this.sound.engine(null);
    this.sound.play("back");
    const i = this.now.i;
    const resume = () => {
      this.mem.swallow({ held: 0xffff });
      this.mode = "play";
      this.menu = null;
    };
    this.show("pause", [
      { label: "RESUME", go: resume },
      { label: "RESTART STAGE", go: () => this.play(i) },
      { label: "OPTIONS", go: () => this.options(() => this.pause()) },
      { label: "QUIT TO TITLE", go: () => this.title() },
    ], { onBack: resume });
  }

  finish() {
    const { stage, i, s } = this.now;
    this.sound.engine(null);
    const r = rank(stage, s);
    const was = this.save.best[stage.id];
    const better = !was || RANK_POINTS[r] > RANK_POINTS[was.rank] || (r === was.rank && s.t < was.t);
    if (better) this.save.best[stage.id] = { t: s.t, rank: r };
    store(this.save);
    const result = { id: stage.id, name: stage.name, t: s.t, rank: r, stats: s.stats, best: better && !!was };
    this.run?.results.push(result);
    const last = i === STAGES.length - 1;
    const next = last ? (this.run?.results.length === STAGES.length ? () => this.ending() : () => this.title()) : () => this.card(i + 1);
    this.sound.play("bar");
    this.show("result", [
      { label: last ? "FINISH" : "NEXT", go: next },
      {
        label: "PLAY AGAIN",
        go: () => {
          this.run?.results.pop();
          this.play(i);
        },
      },
      { label: "TITLE", go: () => this.title() },
    ], { result });
  }

  ending() {
    const rs = this.run.results;
    const t = rs.reduce((a, r) => a + r.t, 0);
    const points = rs.reduce((a, r) => a + RANK_POINTS[r.rank], 0) / rs.length;
    const all = points >= 2.75 ? "S" : points >= 1.75 ? "A" : points >= 0.75 ? "B" : "C";
    const sum = (k) => rs.reduce((a, r) => a + r.stats[k], 0);
    const drive = rs.find((r) => r.id === "drive")?.stats;
    const total = {
      t, rank: all, lost: sum("lost"),
      hit: sum("shots") ? Math.round((100 * sum("hits")) / sum("shots")) : 0,
      bits: Math.round((100 * sum("bits")) / Math.max(1, sum("bitsMax"))),
      steady: drive?.steadyT ? Math.round(100 * (1 - drive.steady / drive.steadyT)) : 0,
    };
    total.best = !this.save.run || t < this.save.run.t;
    if (total.best) this.save.run = { t, rank: all };
    store(this.save);
    this.sound.song("end");
    this.onResult?.({ ...total, time: clockText(t) });
    this.show("ending", [{ label: "TITLE", go: () => this.title() }], { total });
  }

  // --- menus ------------------------------------------------------------------------------

  menus(raw, dt) {
    const i = this.menuMem.next({ ...raw }, dt);
    const yes = pressed(i, BTN.A) || pressed(i, BTN.MENU);
    const no = pressed(i, BTN.B) || (this.keys.has("Escape") && pressed(i, BTN.MENU));

    if (this.mode === "pad") {
      this.checking(i, dt);
      return;
    }
    if (this.mode === "how" && (yes || no || this.clicked)) {
      this.sound.play("back");
      this.title();
      return;
    }
    if (this.mode === "story" && (yes || no || this.clicked)) {
      this.sound.play("pick");
      this.onDone();
      return;
    }
    if (this.mode === "card") {
      if (no) {
        this.sound.play("back");
        if (this.run) this.title();
        else this.select();
      } else if (yes || this.clicked) {
        this.sound.play("pick");
        this.play(this.index);
      }
      return;
    }
    if (!this.menu) return;

    // The stick needs a real push, and only up and down: a tilted phone is a
    // stick held to one side, and must not spin through a menu.
    const stick = Math.abs(i.y) > 0.6 && !i.digital ? Math.sign(i.y) : 0;
    const way = (down(i, BTN.DOWN) ? 1 : 0) - (down(i, BTN.UP) ? 1 : 0) || stick;
    this.nav.wait -= dt;
    if (way !== this.nav.way || (way && this.nav.wait <= 0)) {
      this.nav.wait = way === this.nav.way ? 0.13 : 0.38;
      this.nav.way = way;
      if (way) {
        this.at = (this.at + way + this.menu.length) % this.menu.length;
        this.sound.play("move");
        this.tell();
      }
    }
    const spot = this.spots?.findIndex((r) => this.over(r)) ?? -1;
    if (this.device === "keys" && spot >= 0 && spot !== this.at && this.moved()) {
      this.at = spot;
      this.sound.play("move");
    }

    const item = this.menu[this.at];
    const side = (pressed(i, BTN.RIGHT) ? 1 : 0) - (pressed(i, BTN.LEFT) ? 1 : 0);
    const click = this.clicked && spot === this.at;
    if (item.change && (side || pressed(i, BTN.A) || click)) {
      // A click or A steps a level up and round again, so one button is enough.
      if (item.level && !side && item.level() >= 5) item.change(-5);
      else item.change(side || 1);
      this.applyOptions();
      this.sound.play("move");
      if (item.label === "RUMBLE") this.rumble.play("hello", this.pad);
      this.tell();
    } else if (item.go && (yes || click)) {
      this.sound.play("pick");
      item.go();
    } else if (no && this.onBack && ["select", "options", "pause"].includes(this.mode)) {
      this.sound.play("back");
      this.onBack();
    }
  }

  over(r) {
    const m = this.mouse.at;
    return !!m && m.x >= r[0] && m.x < r[0] + r[2] && m.y >= r[1] && m.y < r[1] + r[3];
  }

  moved() {
    const m = this.mouse.at;
    const k = m ? `${Math.round(m.x)},${Math.round(m.y)}` : "";
    const yes = k !== this.wasAt;
    this.wasAt = k;
    return yes;
  }

  checking(i, dt) {
    this.check = i;
    this.tried |= i.held;
    this.reach = [Math.min(this.reach[0], i.x), Math.max(this.reach[1], i.x), Math.min(this.reach[2], i.ax), Math.max(this.reach[3], i.ax)];
    if (i.brake > 0.9 && i.gas > 0.9) this.rumble.play("hello", this.pad);
    const leave = this.device === "keys" ? pressed(i, BTN.MENU) : down(i, BTN.B);
    this.hold = leave ? this.hold + dt : 0;
    if (this.hold > (this.device === "keys" ? 0 : 0.9)) {
      this.sound.play("back");
      this.title();
    }
  }

  // --- drawing ---------------------------------------------------------------------------

  draw(g, dt) {
    const v = this.view;
    Object.assign(v, { t: this.t, dt: this.mode === "play" ? dt : 0, keys: this.device === "keys", still: this.still, gunner: !!this.awakePads.size && this.awakePads.size > 1 });
    v.quiet = this.mode !== "play";
    const over = ["pause", "result"].includes(this.mode) || (this.mode === "options" && this.now);
    if (this.now && (this.mode === "play" || over)) {
      SCENES[this.now.stage.id](g, this.now.s, v);
      if (this.mode === "play") this.hud(g);
    } else {
      this.backdrop(g);
    }
    if (over) {
      g.fillStyle = this.mode === "options" ? "rgba(8,8,18,.92)" : "rgba(8,8,18,.72)";
      g.fillRect(0, 0, W, H);
    }
    if (this.device === "pad" && !this.sound.awake && this.mode !== "play") {
      g.fillStyle = C.warn;
      g.fillRect(0, 0, W, 13);
      text(g, "NO SOUND YET. YOUR BROWSER NEEDS ONE CLICK OR KEY PRESS FIRST", 240, 3, { align: "center", colour: C.night });
    }
    this.spots = null;
    this[`draw_${this.mode}`]?.(g);
    if (this.note && this.note.until > this.t) text(g, this.note.line, 240, 256, { align: "center", colour: C.warn, under: C.night });
  }

  /** The courier on a roof, the mast behind, and somewhere to get to. */
  backdrop(g) {
    const t = this.still ? 0 : this.t;
    const full = this.mode === "ending" ? Math.min(0.75, (this.t - this.since) * 0.2) : 0;
    sky(g, this.t, t * 5, 206, full);
    if (["title", "story", "ending"].includes(this.mode)) glow(g, 398, 92, this.mode === "ending" ? 72 : 44, this.t, this.still);
    g.fillStyle = "#0e0d1d";
    g.fillRect(0, 206, W, 40);
    for (let i = 0; i < 16; i++) {
      const h = 26 + hash(i + 7) * 46;
      const x = i * 32 - 6;
      g.fillStyle = "#121125";
      g.fillRect(x, 236 - h, 28, h + 40);
      if (full > 0) {
        for (let w = 0; w < 8; w++) {
          if (hash(i * 11 + w) > full) continue;
          g.fillStyle = hash(i + w * 5) > 0.4 ? C.warn : C.pale;
          g.fillRect(x + 4 + (w % 3) * 8, Math.round(242 - h + Math.floor(w / 3) * 9), 3, 4);
        }
      }
    }
    g.fillStyle = "#1c1a3a";
    g.fillRect(0, 238, W, 40);
    g.fillStyle = C.brand;
    g.fillRect(0, 238, W, 1);
    g.fillStyle = C.haze;
    g.fillRect(0, 239, W, 3);
    // The mast.
    g.fillStyle = C.haze;
    for (let y = 0; y < 84; y++) {
      const w = 1 + y * 0.13;
      g.fillRect(Math.round(40 - w), 154 + y, 1, 1);
      g.fillRect(Math.round(40 + w), 154 + y, 1, 1);
      if (y % 12 === 0) g.fillRect(Math.round(40 - w), 154 + y, Math.round(w * 2), 1);
    }
    g.fillStyle = Math.floor(this.t * 1.4) % 2 ? C.bad : C.line;
    g.fillRect(39, 150, 3, 3);
    const { who } = pictures();
    g.drawImage(who.stand, 62, 202, 28, 36);
  }

  hud(g) {
    const { s, stage } = this.now;
    const blink = Math.floor(this.t * 5) % 2 === 0;
    if (stage.id !== "hotwire") {
      bars(g, 12, 10, s.bars, blink, 1);
      if (s.stats.bitsMax) {
        g.fillStyle = C.good;
        g.fillRect(40, 13, 5, 7);
        text(g, s.stats.bits, 49, 13, { under: C.night });
      }
    }
    text(g, clockText(s.t), 468, 12, { align: "right", under: C.night });
    const far = stage.id === "drive" ? s.car.z / 3825 : stage.id === "gap" ? s.who.x / 2300 : null;
    if (far !== null) {
      g.fillStyle = C.line;
      g.fillRect(12, 262, 456, 2);
      g.fillStyle = C.brand;
      g.fillRect(12, 262, Math.round(456 * Math.max(0, Math.min(1, far))), 2);
    }
    if (this.ouch > 0) {
      g.globalAlpha = this.ouch * 0.8;
      g.fillStyle = C.bad;
      for (const r of [[0, 0, W, 4], [0, H - 4, W, 4], [0, 0, 4, H], [W - 4, 0, 4, H]]) g.fillRect(...r);
      g.globalAlpha = 1;
    }
    if (s.lost > 0) {
      g.fillStyle = "rgba(8,8,18,.8)";
      g.fillRect(0, 0, W, H);
      const roll = this.still ? 0 : Math.floor(this.t * 24);
      for (let i = 0; i < 60; i++) {
        g.fillStyle = hash(i + roll) > 0.5 ? C.line : C.dusk;
        g.fillRect(Math.round(hash(i * 3 + roll) * W), Math.round(hash(i * 7 + roll) * H), Math.round(8 + hash(i) * 50), 1);
      }
      text(g, "SIGNAL LOST", 240, 118, { align: "center", size: 3, colour: C.bad, under: C.night });
      text(g, "GOING BACK A LITTLE", 240, 148, { align: "center", colour: C.ink2 });
    }
  }

  list(g, x, y, step, w, draw) {
    this.spots = this.menu.map((_, i) => [x, y + i * step - 4, w, step]);
    this.menu.forEach((m, i) => {
      const on = i === this.at;
      if (on) {
        g.fillStyle = C.accent;
        g.fillRect(x, y + i * step - 4, w, 15);
      }
      text(g, m.label, x + 14, y + i * step, { colour: on ? C.ink : C.ink2 });
      if (on) text(g, ">", x + 5, y + i * step);
      draw?.(m, i, on, y + i * step);
    });
  }

  hint(g, line, y = 257) {
    text(g, line, 240, y, { align: "center", colour: C.ink3 });
  }

  draw_title(g) {
    const y = 34;
    text(g, "ONE BAR", 104, y, { size: 5, under: C.accent });
    text(g, "LEFT", 104, y + 42, { size: 5, under: C.accent });
    bars(g, 234, y + 38, 1, Math.floor(this.t * 2) % 2 === 0, 3);
    this.list(g, 104, 134, 16, 118);
    const best = this.save.run;
    if (best) text(g, `BEST RUN ${clockText(best.t)}  RANK ${best.rank}`, 240, 246, { align: "center", colour: C.ink2 });
    this.hint(g, this.device === "pad" ? "CONTROLLER READY" : "KEYBOARD AND MOUSE. OR PRESS ANY BUTTON ON A CONTROLLER");
  }

  draw_story(g) {
    g.fillStyle = "rgba(8,8,18,.55)";
    g.fillRect(0, 0, W, H);
    const n = (this.t - this.since) * 26;
    let used = 0;
    STORY.forEach((l, i) => {
      text(g, l.slice(0, Math.max(0, Math.floor(n - used))), 240 - (l.length * 6) / 2, 92 + i * 20, { under: C.night });
      used += l.length + 10;
    });
    if (n > used) this.hint(g, this.go("CARRY ON"), 180);
  }

  go(what) {
    return `${this.device === "keys" ? "SPACE" : "A"}: ${what}`;
  }

  draw_card(g) {
    const st = STAGES[this.index];
    const l = LESSONS[st.id];
    panel(g, 70, 40, 340, 188, C.haze);
    text(g, `STAGE ${this.index + 1}`, 90, 56, { colour: C.ink2 });
    text(g, st.name, 90, 70, { size: 3 });
    text(g, l.line, 90, 98, { colour: C.pale });
    l[this.device === "keys" ? "keys" : "pad"].forEach(([k, what], i) => {
      text(g, k, 90, 124 + i * 20, { colour: C.warn });
      text(g, what, 90, 134 + i * 20, { colour: C.ink });
    });
    const b = this.save.best[st.id];
    if (b) {
      text(g, "BEST", 390, 56, { align: "right", colour: C.ink2 });
      text(g, b.rank, 390, 68, { align: "right", size: 3, colour: RANKS[b.rank] });
      text(g, clockText(b.t), 390, 208, { align: "right", colour: C.ink2 });
    }
    text(g, this.go("START"), 90, 208, { colour: C.good });
  }

  draw_select(g) {
    text(g, "STAGE SELECT", 104, 44, { size: 2 });
    this.list(g, 104, 84, 22, 272, (m, i, on, y) => {
      if (!m.stage) return;
      const b = this.save.best[m.stage.id];
      text(g, b ? clockText(b.t) : "NOT FINISHED YET", 340, y, { align: "right", colour: on ? C.ink : C.ink3 });
      if (b) text(g, b.rank, 360, y, { align: "center", colour: RANKS[b.rank] });
    });
  }

  draw_how(g) {
    panel(g, 40, 22, 400, 226, C.haze);
    text(g, "HOW TO PLAY", 58, 36, { size: 2 });
    text(g, "PHONE OR CONTROLLER", 154, 64, { colour: C.warn });
    text(g, "KEYBOARD", 326, 64, { colour: C.warn });
    [
      ["STEER, SWING", "TILT, OR LEFT STICK", "LEFT RIGHT"],
      ["GO", "RT", "UP"],
      ["BRAKE", "LT", "DOWN"],
      ["JUMP, LET GO", "A", "SPACE"],
      ["AIM", "HOLD LB AND TURN IT,", "MOUSE"],
      ["", "OR RIGHT STICK", ""],
      ["FIRE, THROW", "RT", "CLICK"],
      ["PAUSE", "MENU", "ESC"],
    ].forEach(([a, b, c], i) => {
      text(g, a, 58, 80 + i * 14, { colour: C.ink2 });
      text(g, b, 154, 80 + i * 14);
      text(g, c, 326, 80 + i * 14);
    });
    text(g, "IN PHONEPAD, CHOOSE THE ARCADE LAYOUT.", 58, 202, { colour: C.pale });
    text(g, "IF IT PULLS TO ONE SIDE, HOLD THE PHONE", 58, 214, { colour: C.pale });
    text(g, "STRAIGHT AND PRESS AND HOLD TILT ON IT.", 58, 226, { colour: C.pale });
  }

  draw_options(g) {
    text(g, "OPTIONS", 104, 38, { size: 2, under: C.night });
    this.list(g, 104, 68, 19, 272, (m, i, on, y) => {
      if (m.level) {
        for (let q = 0; q < 5; q++) {
          g.fillStyle = q < m.level() ? (on ? C.ink : C.good) : C.line;
          g.fillRect(306 + q * 12, y + 5 - q, 9, 3 + q);
        }
      } else if (m.value) {
        text(g, m.value(), 362, y, { align: "right", colour: on ? C.ink : C.pale });
      }
    });
  }

  draw_pause(g) {
    text(g, "PAUSED", 240, 62, { align: "center", size: 3 });
    this.list(g, 170, 110, 20, 140);
  }

  draw_result(g) {
    const r = this.result;
    panel(g, 70, 34, 340, 200, C.haze);
    text(g, r.name, 90, 50, { size: 2 });
    text(g, "CLEAR", 90, 70, { colour: C.good });
    const grow = Math.min(1, (this.t - this.since) * 4);
    if (grow >= 1) text(g, r.rank, 382, 50, { align: "right", size: 6, colour: RANKS[r.rank], under: C.night });
    const s = r.stats;
    const rows = [["TIME", clockText(r.t) + (r.best ? "  NEW BEST" : "")], [r.id === "hotwire" ? "SPARKS" : "BARS LOST", s.lost]];
    if (s.bitsMax) rows.push(["DATA PICKED UP", `${Math.round((100 * s.bits) / s.bitsMax)}%`]);
    if (s.shots) rows.push(["ACCURACY", `${Math.round((100 * s.hits) / s.shots)}%`]);
    if (s.steadyT) rows.push(["STEADY ON THE BRIDGE", `${Math.round(100 * (1 - s.steady / s.steadyT))}%`]);
    rows.forEach(([a, b], i) => {
      text(g, a, 90, 92 + i * 14, { colour: C.ink2 });
      text(g, b, 226, 92 + i * 14);
    });
    this.list(g, 84, 176, 17, 130);
  }

  draw_ending(g) {
    const r = this.total;
    text(g, "SIGNAL DELIVERED", 40, 26, { size: 3, under: C.accent });
    text(g, "THE LIGHTS ARE COMING BACK ON.", 40, 54, { colour: C.pale, under: C.night });
    panel(g, 40, 72, 250, 116, C.haze);
    [["TIME", clockText(r.t)], ["BARS LOST", r.lost], ["DATA PICKED UP", `${r.bits}%`], ["ACCURACY", `${r.hit}%`], ["STEADY HANDS", `${r.steady}%`]].forEach(([a, b], i) => {
      text(g, a, 54, 86 + i * 15, { colour: C.ink2 });
      text(g, b, 160, 86 + i * 15);
    });
    text(g, "RANK", 268, 86, { align: "right", colour: C.ink2 });
    text(g, r.rank, 268, 100, { align: "right", size: 4, colour: RANKS[r.rank] });
    if (r.best) text(g, "BEST YET", 276, 172, { align: "right", colour: C.good });
    this.list(g, 40, 200, 18, 120);
  }

  /** The controller, lit by what it sends. Works for any pad, phone or not. */
  draw_pad(g) {
    const i = this.check ?? idle();
    const keys = this.device === "keys";
    panel(g, 40, 30, 400, 206, C.haze);
    text(g, "PAD CHECK", 58, 44, { size: 2 });
    text(g, keys ? "PRESS ANY BUTTON ON YOUR CONTROLLER" : "PRESS EVERYTHING ONCE", 58, 64, { colour: C.ink2 });
    const lit = (b) => ({ on: down(i, b), dim: !down(i, b) && !(this.tried & (1 << b)) });
    const wide = (label, b, x, y) => {
      const o = lit(b);
      g.fillStyle = o.on ? C.ink : o.dim ? C.line : C.brand;
      g.fillRect(x, y, 34, 13);
      g.fillStyle = o.on ? C.ink : C.hi;
      g.fillRect(x + 1, y + 1, 32, 11);
      text(g, label, x + 17, y + 3, { align: "center", colour: o.on ? C.night : o.dim ? C.ink3 : C.ink });
    };
    const pull = (label, v, x) => {
      g.fillStyle = C.line;
      g.fillRect(x, 84, 34, 22);
      g.fillStyle = C.brand;
      const h = Math.round(22 * v);
      g.fillRect(x, 106 - h, 34, h);
      text(g, label, x + 17, 91, { align: "center" });
    };
    pull("LT", i.brake, 76);
    pull("RT", i.gas, 370);
    wide("LB", BTN.LB, 116, 88);
    wide("RB", BTN.RB, 330, 88);
    wide("VIEW", BTN.VIEW, 196, 96);
    wide("MENU", BTN.MENU, 250, 96);
    const stick = (x, y, sx, sy) => {
      g.fillStyle = C.line;
      g.fillRect(x - 24, y - 24, 48, 48);
      g.fillStyle = C.night;
      g.fillRect(x - 23, y - 23, 46, 46);
      g.fillStyle = C.line;
      g.fillRect(x - 23, y, 46, 1);
      g.fillRect(x, y - 23, 1, 46);
      g.fillStyle = C.good;
      g.fillRect(Math.round(x + sx * 20) - 3, Math.round(y + sy * 20) - 3, 7, 7);
    };
    stick(112, 152, i.x, i.y);
    stick(300, 152, i.ax, -i.ay);
    for (const [b, x, y] of [[BTN.UP, 196, 134], [BTN.DOWN, 196, 170], [BTN.LEFT, 178, 152], [BTN.RIGHT, 214, 152], [BTN.Y, 378, 134], [BTN.A, 378, 170], [BTN.X, 358, 152], [BTN.B, 398, 152]]) {
      button(g, b, x, y, { ...lit(b), keys: false });
    }
    const [l, r, al, ar] = this.reach;
    const both = (a, b) => a < -0.5 && b > 0.5;
    const tick = (ok, line, y) => text(g, `${ok ? "OK" : "--"}  ${line}`, 58, y, { colour: ok ? C.good : C.ink2 });
    tick(both(l, r), "TILT LEFT AND RIGHT: THE LEFT BOX MOVES", 192);
    tick(both(al, ar), "HOLD LB AND TURN THE PHONE: THE RIGHT BOX MOVES", 204);
    text(g, keys ? "ESC: BACK" : "HOLD B: BACK      LT AND RT TOGETHER: RUMBLE", 58, 220, { colour: C.ink3 });
    if (this.hold > 0) {
      g.fillStyle = C.warn;
      g.fillRect(58, 230, Math.round(Math.min(1, this.hold / 0.9) * 364), 2);
    }
  }
}

