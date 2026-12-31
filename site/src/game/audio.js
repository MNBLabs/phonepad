/**
 * Every sound, made as it is needed from oscillators and noise, and one tune.
 * There are no recordings: nothing to download and nobody else's to credit.
 */
const NOTE = (n) => 440 * 2 ** ((n - 69) / 12);

export class Sound {
  ctx = null;
  music = 0.6;
  effects = 0.8;
  #song = null;
  #timer = 0;

  /**
   * Browsers only allow sound after a click or a key. A controller does not
   * count, so from one this is worth trying and often refused: see `awake`.
   */
  wake() {
    if (!this.ctx) {
      const Ctx = window.AudioContext ?? window.webkitAudioContext;
      if (!Ctx) return;
      const a = (this.ctx = new Ctx());
      this.out = a.createDynamicsCompressor();
      this.out.connect(a.destination);
      this.fx = a.createGain();
      this.fx.connect(this.out);
      this.tune = a.createGain();
      this.tune.connect(this.out);
      const n = a.sampleRate;
      this.noise = a.createBuffer(1, n, n);
      const d = this.noise.getChannelData(0);
      for (let i = 0; i < n; i++) d[i] = Math.random() * 2 - 1;
      this.levels();
    }
    if (this.ctx.state === "suspended") this.ctx.resume().catch(() => {});
  }

  get awake() {
    return this.ctx?.state === "running";
  }

  levels() {
    if (!this.ctx) return;
    this.fx.gain.value = this.effects * 0.55;
    this.tune.gain.value = this.music * 0.3;
  }

  tone(from, to, long, { type = "square", loud = 0.25, late = 0, into = this.fx } = {}) {
    if (!this.awake) return;
    const a = this.ctx;
    const t = a.currentTime + late;
    const o = a.createOscillator();
    const g = a.createGain();
    o.type = type;
    o.frequency.setValueAtTime(Math.max(20, from), t);
    o.frequency.exponentialRampToValueAtTime(Math.max(20, to), t + long);
    g.gain.setValueAtTime(loud, t);
    g.gain.exponentialRampToValueAtTime(0.0008, t + long);
    o.connect(g).connect(into);
    o.start(t);
    o.stop(t + long + 0.02);
  }

  hiss(long, { loud = 0.3, from = 4000, to = 300, late = 0, into = this.fx, kind = "lowpass" } = {}) {
    if (!this.awake) return;
    const a = this.ctx;
    const t = a.currentTime + late;
    const s = a.createBufferSource();
    const f = a.createBiquadFilter();
    const g = a.createGain();
    s.buffer = this.noise;
    f.type = kind;
    f.frequency.setValueAtTime(from, t);
    f.frequency.exponentialRampToValueAtTime(Math.max(40, to), t + long);
    g.gain.setValueAtTime(loud, t);
    g.gain.exponentialRampToValueAtTime(0.0008, t + long);
    s.connect(f).connect(g).connect(into);
    s.start(t, Math.random() * 0.5, long + 0.05);
  }

  play(name, e) {
    PLAY[name]?.(this, e);
  }

  /** The van, for as long as there is one: `revs` from 0 to 1, or null for off. */
  engine(revs) {
    if (!this.awake) return;
    if (!this.motor) {
      const a = this.ctx;
      const m = (this.motor = { o: a.createOscillator(), p: a.createOscillator(), f: a.createBiquadFilter(), g: a.createGain() });
      m.o.type = "sawtooth";
      m.p.type = "square";
      m.f.type = "lowpass";
      m.g.gain.value = 0;
      m.o.connect(m.f);
      m.p.connect(m.f);
      m.f.connect(m.g).connect(this.fx);
      m.o.start();
      m.p.start();
    }
    const t = this.ctx.currentTime;
    const m = this.motor;
    m.g.gain.setTargetAtTime(revs === null ? 0 : 0.055 + revs * 0.05, t, 0.06);
    if (revs === null) return;
    // It drops back at each change of gear, which is most of what makes a rising
    // note sound like something going faster.
    const gear = revs * 4;
    const hz = 44 + (gear - Math.floor(gear * 0.999)) * 34 + revs * 46;
    m.o.frequency.setTargetAtTime(hz, t, 0.05);
    m.p.frequency.setTargetAtTime(hz / 2, t, 0.05);
    m.f.frequency.setTargetAtTime(260 + revs * 900, t, 0.08);
  }

  // --- the tune ------------------------------------------------------------------

  song(name) {
    if (this.#song?.name === name) return;
    this.#song = name ? { name, step: 0, at: 0, ...SONGS[name] } : null;
    clearInterval(this.#timer);
    if (name) this.#timer = setInterval(() => this.#ahead(), 60);
  }

  /** Notes are booked slightly ahead, so a slow frame is never heard. */
  #ahead() {
    const s = this.#song;
    if (!s || !this.awake) return;
    const now = this.ctx.currentTime;
    if (s.at < now) s.at = now + 0.05;
    const beat = 60 / s.pace / 4;
    while (s.at < now + 0.22) {
      this.#step(s, s.at - now, beat);
      s.at += beat;
      s.step++;
    }
  }

  #step(s, late, beat) {
    const into = this.tune;
    const n = s.step % 16;
    const bar = Math.floor(s.step / 16);
    const [root, shape] = CHORDS[s.chords[bar % s.chords.length]];
    const lead = s.lead[bar % s.lead.length];
    if (s.bass[n] !== ".") {
      const up = s.bass[n] === "8" ? 12 : s.bass[n] === "5" ? 7 : 0;
      this.tone(NOTE(root - 24 + up), NOTE(root - 24 + up), beat * 1.8, { type: "triangle", loud: 0.9, late, into });
    }
    if (s.arp && n % s.arp === 0) {
      const q = shape[(n / s.arp) % shape.length];
      this.tone(NOTE(root + q), NOTE(root + q), beat * 1.4, { type: "square", loud: 0.12, late, into });
    }
    const m = lead?.[n];
    if (m && m !== ".") {
      const p = 69 + SCALE[parseInt(m, 16)];
      this.tone(NOTE(p), NOTE(p), beat * 2.6, { type: "square", loud: 0.24, late, into });
    }
    if (s.drums) {
      const d = s.drums[n];
      if (d === "k") this.tone(130, 38, 0.13, { type: "sine", loud: 1.2, late, into });
      if (d === "s") this.hiss(0.12, { loud: 0.5, from: 5200, to: 900, late, into });
      if (d === "h") this.hiss(0.03, { loud: 0.16, from: 9000, to: 7000, late, into, kind: "highpass" });
    }
  }
}

/** D natural minor from the A below, enough for a tune to walk about in. */
const SCALE = [-7, -5, -4, -2, 0, 1, 3, 5, 7, 8, 10, 12, 13, 15, 17, 19];
const CHORDS = {
  d: [62, [0, 7, 12, 15]], f: [65, [0, 4, 7, 12]], g: [55, [0, 7, 10, 15]],
  a: [57, [0, 7, 12, 10]], b: [58, [0, 4, 7, 11]], c: [60, [0, 4, 7, 14]],
};
const SONGS = {
  title: {
    pace: 84, chords: "dbfc", bass: "0.......5.......", arp: 2, drums: null,
    lead: ["7.......6...5...", "4...........2...", "3.......5...7...", "6..............."],
  },
  drive: {
    pace: 126, chords: "ddbbffcc", bass: "0.0.8.0.0.0.8.5.", arp: 2, drums: "k.h.s.h.k.khs.h.",
    lead: ["7..7..6.5.......", "....4.5.7.......", "8..8..7.5.......", "....4...2.......", "9..9..8.7.......", "....5.7.8.......", "6...6.7.8.7.6...", "4..............."],
  },
  gap: {
    pace: 100, chords: "gdba", bass: "0..0..5.0..0..8.", arp: 4, drums: "k...h...s...h...",
    lead: ["....7...8...7...", "5...........4...", "....3...5...3...", "2..............."],
  },
  jam: {
    pace: 142, chords: "dddbggaa", bass: "0.00.0800.00.050", arp: 1, drums: "k.hks.h.k.hks.hh",
    lead: ["7...............", "", "b...a...8...7...", "", "8...............", "", "7...6...5...4...", ""],
  },
  end: {
    pace: 96, chords: "fcdb", bass: "0...5...8...5...", arp: 2, drums: "k...h...k...h...",
    lead: ["5...7...9...7...", "8.......6.......", "7...5...7...9...", "a...9...8...7..."],
  },
};

const PLAY = {
  move: (s) => s.tone(520, 620, 0.05, { loud: 0.12 }),
  pick: (s) => { s.tone(420, 420, 0.06); s.tone(840, 840, 0.12, { late: 0.06 }); },
  back: (s) => s.tone(420, 260, 0.1, { loud: 0.16 }),
  wire: (s, e) => { s.tone(300 + e.n * 60, 600 + e.n * 60, 0.12); s.hiss(0.05, { loud: 0.2 }); },
  spark: (s) => { s.hiss(0.2, { loud: 0.45, from: 7000, to: 1500 }); s.tone(160, 60, 0.2, { type: "sawtooth" }); },
  crank: (s) => { for (let i = 0; i < 4; i++) s.tone(90, 60, 0.12, { type: "sawtooth", late: i * 0.14 }); },
  engine: (s) => { s.tone(60, 180, 0.6, { type: "sawtooth", loud: 0.4 }); s.tone(660, 880, 0.25, { late: 0.35 }); },
  bit: (s) => { s.tone(880, 880, 0.04, { loud: 0.11 }); s.tone(1320, 1320, 0.09, { late: 0.04, loud: 0.11 }); },
  bar: (s) => [0, 4, 7, 12].forEach((n, i) => s.tone(NOTE(72 + n), NOTE(72 + n), 0.12, { late: i * 0.06, loud: 0.18 })),
  check: (s) => { s.tone(587, 587, 0.09, { loud: 0.16 }); s.tone(880, 880, 0.2, { late: 0.09, loud: 0.16 }); },
  hurt: (s) => { s.hiss(0.3, { loud: 0.6 }); s.tone(220, 55, 0.35, { type: "sawtooth", loud: 0.35 }); },
  lost: (s) => [440, 349, 262, 175].forEach((f, i) => s.tone(f, f * 0.94, 0.26, { late: i * 0.17, loud: 0.24 })),
  back2: (s) => s.tone(300, 900, 0.3, { loud: 0.14 }),
  skid: (s) => s.hiss(1, { loud: 0.4, from: 2600, to: 700, kind: "bandpass" }),
  stopped: (s) => s.hiss(0.4, { loud: 0.3, from: 1800, to: 600, kind: "bandpass" }),
  through: (s, e) => { s.hiss(0.18, { loud: 0.3, from: 900, to: 3000 }); s.tone(e.exact ? 990 : 660, e.exact ? 1320 : 700, 0.14, { loud: 0.17 }); },
  flip: (s) => { s.tone(140, 60, 0.18, { loud: 0.4 }); s.hiss(0.2, { loud: 0.4 }); },
  jump: (s) => s.tone(260, 520, 0.13, { loud: 0.16 }),
  land: (s) => { s.tone(150, 70, 0.09, { type: "triangle", loud: 0.5 }); s.hiss(0.05, { loud: 0.18 }); },
  grab: (s) => { s.tone(420, 300, 0.07, { loud: 0.18 }); s.hiss(0.09, { loud: 0.18, from: 1800, to: 500 }); },
  release: (s, e) => s.hiss(0.32, { loud: Math.min(0.4, e.speed / 700), from: 700, to: 2600, kind: "bandpass" }),
  bounce: (s) => s.tone(140, 560, 0.28, { type: "triangle", loud: 0.5 }),
  hook: (s) => { s.tone(1200, 500, 0.08, { loud: 0.17 }); s.tone(900, 920, 0.16, { late: 0.08, loud: 0.17 }); },
  miss: (s) => s.tone(900, 280, 0.12, { loud: 0.11 }),
  shot: (s) => s.tone(980, 260, 0.07, { loud: 0.12 }),
  ping: (s) => s.tone(1500, 1100, 0.05, { type: "triangle", loud: 0.3 }),
  burst: (s) => { s.hiss(0.4, { loud: 0.5 }); s.tone(300, 40, 0.35, { loud: 0.22 }); },
  boom: (s) => { s.hiss(0.6, { loud: 0.8, from: 2000, to: 60 }); s.tone(110, 28, 0.5, { type: "sine", loud: 0.9 }); },
  drop: (s) => s.tone(700, 240, 0.25, { type: "triangle", loud: 0.2 }),
  row: (s) => { s.tone(330, 330, 0.12, { loud: 0.18 }); s.tone(330, 330, 0.12, { late: 0.18, loud: 0.18 }); },
  open: (s) => s.tone(500, 1000, 0.16, { type: "triangle", loud: 0.3 }),
  wave: (s) => { s.tone(220, 220, 0.18, { type: "sawtooth", loud: 0.16 }); s.tone(294, 294, 0.3, { type: "sawtooth", late: 0.18, loud: 0.16 }); },
  boss: (s) => [98, 104, 98, 92].forEach((f, i) => s.tone(f, f, 0.32, { type: "sawtooth", late: i * 0.3, loud: 0.34 })),
  node: (s) => { s.hiss(0.9, { loud: 0.8 }); s.tone(500, 40, 0.8, { type: "sawtooth", loud: 0.34 }); },
  win: (s) => [0, 4, 7, 12, 16, 19].forEach((n, i) => s.tone(NOTE(65 + n), NOTE(65 + n), 0.4, { late: i * 0.1, loud: 0.17 })),
};
