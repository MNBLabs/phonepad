import * as hotwire from "./hotwire.js";
import * as drive from "./drive.js";
import * as gap from "./gap.js";
import * as jam from "./jam.js";

export const STAGES = [
  { id: "hotwire", name: "HOTWIRE", ...hotwire },
  { id: "drive", name: "THE DRIVE", ...drive },
  { id: "gap", name: "THE GAP", ...gap },
  { id: "jam", name: "THE JAM", ...jam },
];

/** S for clean and quick; nobody who finishes gets worse than a C. */
export function rank(stage, s) {
  const time = s.t / stage.par;
  let points = time < 0.85 ? 3 : time < 1.05 ? 2 : time < 1.4 ? 1 : 0;
  points += s.stats.lost === 0 ? 3 : s.stats.lost <= 3 ? 2 : s.stats.lost <= 7 ? 1 : 0;
  return points >= 6 ? "S" : points >= 4 ? "A" : points >= 2 ? "B" : "C";
}
