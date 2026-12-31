/** What each moment feels like: how long in ms, the heavy motor, the light one. */
const FEEL = {
  hello: [320, 0.5, 0.8], spark: [90, 0, 0.7], wire: [40, 0, 0.35], engine: [420, 0.6, 0.4],
  hurt: [260, 0.9, 0.6], lost: [620, 0.7, 0.2], boom: [420, 1, 0.8], verge: [70, 0.25, 0.35],
  scrape: [200, 0.4, 1], through: [50, 0, 0.5], flip: [160, 0.8, 0.3], skid: [900, 0.5, 0.7],
  land: [60, 0.45, 0.1], grab: [70, 0.3, 0.4], hook: [80, 0.2, 0.7], bounce: [90, 0.5, 0.2],
  shot: [30, 0, 0.22], burst: [120, 0.4, 0.6], node: [500, 1, 1], boss: [900, 0.7, 0.3], check: [60, 0.1, 0.3],
};

export class Rumble {
  on = true;
  #until = 0;

  play(name, pad) {
    const f = FEEL[name];
    const motor = pad?.vibrationActuator;
    if (!f || !this.on || !motor?.playEffect) return;
    // A small thing must not cut short a big one that is still going.
    const now = performance.now();
    const big = f[1] + f[2];
    if (now < this.#until && big < 0.8) return;
    this.#until = now + f[0] * 0.8;
    motor
      .playEffect("dual-rumble", { duration: f[0], startDelay: 0, strongMagnitude: f[1], weakMagnitude: f[2] })
      ?.catch?.(() => {});
  }
}
