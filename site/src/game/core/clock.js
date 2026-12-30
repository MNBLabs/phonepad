/** Steps a second. The game advances in these whatever the screen does. */
export const STEP = 1 / 120;

/**
 * Turns uneven frames into even steps. A long gap (a hidden tab, a slow
 * moment) is dropped rather than caught up on: nobody wants to come back to a
 * game that has played on without them.
 */
export class Clock {
  left = 0;

  advance(seconds, step) {
    this.left += Math.min(seconds, 0.1);
    while (this.left >= STEP - 1e-9) {
      this.left -= STEP;
      step(STEP);
    }
  }
}
