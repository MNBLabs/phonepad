import { test } from "node:test";
import assert from "node:assert/strict";

import { Clock, STEP } from "../core/clock.js";
import { BTN, InputMemory, idle, readKeys, readPad, stick } from "../core/input.js";
import { rand } from "../core/math.js";
import { BARS, advance, fall, hurt } from "../core/stage.js";
import * as drive from "../sim/drive.js";
import * as gap from "../sim/gap.js";
import * as jam from "../sim/jam.js";
import { STAGES, rank } from "../sim/index.js";
import { driveBot, gapBot, hotwireBot, jamBot, play } from "./bots.js";

const BOTS = { hotwire: hotwireBot, drive: driveBot, gap: gapBot, jam: jamBot };
const pad = (axes, buttons = {}) => ({
  axes,
  buttons: Array.from({ length: 17 }, (_, i) => ({ value: buttons[i] ?? 0, pressed: (buttons[i] ?? 0) > 0.5 })),
});

for (const stage of STAGES) {
  test(`${stage.id}: hands no quicker than a person's can finish it`, () => {
    for (const seed of [1, 2, 3, 4, 5]) {
      const s = play(stage, BOTS[stage.id], { seed, limit: stage.par * 2.5 });
      assert.ok(s.done, `seed ${seed} was not finished after ${s.t.toFixed(0)} s`);
      assert.equal(s.stats.drops, 0, `seed ${seed} lost the signal`);
      assert.ok(rank(stage, s) !== "C");
    }
  });

  test(`${stage.id}: doing nothing does not finish it`, () => {
    assert.equal(play(stage, () => idle(), { limit: 200 }).done, false);
  });

  test(`${stage.id}: a minute of nonsense leaves nobody stuck`, () => {
    const noise = { seed: 99 };
    const bot = (s, m, dt) => {
      if (s.t > 60) return BOTS[stage.id](s, m, dt);
      m.next = (m.next ?? 0) - dt;
      if (m.next <= 0) {
        m.next = 0.15 + rand(noise) * 0.5;
        const r = () => rand(noise) * 2 - 1;
        m.now = { x: r(), y: r(), ax: r(), ay: r(), gas: rand(noise), brake: rand(noise) > 0.8 ? 1 : 0, held: Math.floor(rand(noise) * 65536) };
      }
      return m.now;
    };
    const s = play(stage, bot, { limit: 60 + stage.par * 3 });
    assert.ok(s.done, `still going after ${s.t.toFixed(0)} s`);
    for (const v of Object.values(s.stats)) assert.ok(Number.isFinite(v));
  });
}

test("the screen's frame rate changes nothing", () => {
  const run = (fps) => {
    const s = drive.create(1);
    const clock = new Clock();
    let steps = 0;
    for (let f = 0; f < fps * 20; f++) {
      clock.advance(1 / fps, (dt) => {
        if (steps++ >= 2000) return;
        advance(drive, s, { ...idle(), ...driveBot(s) }, dt);
        s.events.length = 0;
      });
    }
    return s;
  };
  const at60 = run(60);
  assert.ok(at60.car.z > 500);
  assert.deepEqual(run(30), at60);
  assert.deepEqual(run(144), at60);
});

test("a long pause is not caught up on", () => {
  let steps = 0;
  new Clock().advance(30, () => steps++);
  assert.ok(steps <= 0.1 / STEP + 1);
});

test("a pad at rest is at rest, and PhonePad's first step is not a jolt", () => {
  assert.deepEqual(stick(0, 0), [0, 0]);
  // The phone starts just past the dead band on purpose; that has to come out
  // here as the beginning of the travel and not as a sixth of it.
  assert.ok(stick(0.16, 0)[0] < 0.02);
  assert.ok(Math.abs(stick(1, 0)[0] - 1) < 1e-9);
  assert.ok(Math.hypot(...stick(1, 1)) <= 1.0001);
  const i = readPad(pad([0.5, 0, 0, -1], { [BTN.A]: 1, [BTN.RT]: 0.4 }));
  assert.ok(i.x > 0.4 && i.ay > 0.99);
  assert.equal(i.held, 1 << BTN.A, "a half-pulled trigger is not a button");
  assert.equal(i.gas, 0.4);
});

test("a press is seen once, however long it is held", () => {
  const m = new InputMemory();
  const keys = new Set(["Space"]);
  assert.equal(m.next(readKeys(keys), STEP).hit, 1 << BTN.A);
  assert.equal(m.next(readKeys(keys), STEP).hit, 0);
  m.swallow({ held: 1 << BTN.B });
  assert.equal(m.next({ ...idle(), held: 1 << BTN.B }, STEP).hit, 0);
});

test("a tapped key steers a little and a held one steers fully", () => {
  const m = new InputMemory();
  const right = new Set(["ArrowRight"]);
  let i;
  for (let n = 0; n < 6; n++) i = m.next(readKeys(right), STEP);
  assert.ok(i.x > 0.05 && i.x < 0.4, `${i.x}`);
  for (let n = 0; n < 120; n++) i = m.next(readKeys(right), STEP);
  assert.ok(i.x > 0.95);
  for (let n = 0; n < 120; n++) i = m.next(readKeys(new Set()), STEP);
  assert.equal(i.x, 0);
});

test("losing the last bar rewinds to the checkpoint with all of them", () => {
  const s = drive.create(1);
  s.car.z = 900;
  for (let n = 0; n < BARS; n++) {
    s.safe = 0;
    hurt(s, "crash");
  }
  assert.equal(s.bars, 0);
  for (let t = 0; t < 2; t += STEP) advance(drive, s, idle(), STEP);
  assert.equal(s.bars, BARS);
  assert.equal(s.car.z, 0);
  assert.equal(s.stats.drops, 1, "what happened is still remembered");
});

test("a rewind takes back the data that is there to be picked up again", () => {
  const s = play(gap, (g, m, dt) => (g.t < 60 ? { x: Math.sin(g.t * 2), held: g.t % 1 > 0.9 ? 1 : 0 } : gapBot(g, m, dt)), { limit: 300 });
  assert.ok(s.done);
  assert.ok(s.stats.bits <= s.stats.bitsMax, `${s.stats.bits} of ${s.stats.bitsMax}`);
});

// From the first real play: 18 of 19 falls came after being put back on the lip
// of a roof with the phone still tilted, and walking straight off it again.
test("nobody walks off a roof, whichever way the phone is left tilted", () => {
  for (const x of [-1, 1]) {
    for (let roof = 0; roof < gap.ROOFS.length - 1; roof++) {
      const s = gap.create(1);
      Object.assign(s.who, { x: gap.ROOFS[roof].x + 40, y: gap.ROOFS[roof].y, on: roof });
      let landings = 0;
      for (let t = 0; t < 4; t += STEP) {
        advance(gap, s, { ...idle(), x }, STEP);
        landings += s.events.filter((e) => e.type === "land").length;
        s.events.length = 0;
      }
      assert.equal(s.who.on, roof);
      assert.equal(landings, 0);
    }
  }
});

test("turning the phone moves the crosshair the same way every time", () => {
  // What the Arcade layout sends for a turn of so many degrees a second.
  const turned = (degrees, perSecond) => {
    const s = jam.create(1);
    const m = (perSecond * Math.PI) / 180 / 3 * 1.6;
    for (let t = 0; t < degrees / perSecond; t += STEP) advance(jam, s, { ...idle(), held: 1 << BTN.LB, ax: m }, STEP);
    return s.aim.x - 240;
  };
  const slow = turned(10, 10);
  assert.ok(slow > 110 && slow < 150, `${slow.toFixed(0)} pixels for ten degrees`);
  assert.ok(Math.abs(turned(10, 40) - slow) < 12, "quick or slow, the same turn goes the same distance");
});

test("falling costs one bar, and a hit cannot cost two at once", () => {
  const s = gap.create(1);
  fall(s, "fell");
  assert.equal(s.bars, BARS - 1);
  assert.equal(hurt(s, "again"), false);
  assert.equal(s.bars, BARS - 1);
});

test("the alley wants the angle, not just the side", () => {
  const at = (lean) => {
    const s = play(drive, (g) => (g.mode === "tilt" ? { x: lean(g) } : driveBot(g)), { limit: 200 });
    return s.stats.lost;
  };
  assert.equal(at((g) => drive.SLITS[g.slit]?.lean ?? 0), 0);
  assert.ok(at(() => 0) >= 4, "flat on the road does not fit");
  assert.ok(at((g) => Math.sign(drive.SLITS[g.slit]?.lean ?? 0)) >= 2, "nor does flat out");
});

test("a rope is built up by tilting in time, and not by holding still", () => {
  const best = (bot) => {
    const s = gap.create(1);
    s.rope = { x: 0, y: 0, len: 120, a: 0, w: 0, i: -1, best: 0 };
    for (let t = 0; t < 8; t += STEP) gap.step(s, { ...idle(), ...bot(s) }, STEP);
    return s.rope.best;
  };
  assert.ok(best(() => ({ x: 1 })) < 0.65);
  assert.ok(best((s) => ({ x: Math.sign(s.rope.w || 1) })) > 1);
});

test("a second controller takes the gun and leaves the wheel", () => {
  const s = jam.create(1);
  const gunner = { ...idle(), ax: 1 };
  for (let n = 0; n < 60; n++) advance(jam, s, { ...idle(), x: -1, ax: -1, gunner }, STEP);
  assert.ok(s.aim.x > 300);
  assert.ok(s.car.x < 0);
});
