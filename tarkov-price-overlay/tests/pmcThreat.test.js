import { assert, test } from "./harness.js";
import * as mod from "../src/pmcThreat.js";

test("computePmcThreats excludes own spawn, picks closest enemies, and expires after window", () => {
  const spawns = [
    { p: [0, 0, 0], slots: 2 },
    { p: [100, 0, 0], slots: 1 },
    { p: [0, 0, 200], slots: 1 },
    { p: [600, 0, 0], slots: 1 },
  ];
  const me = { x: 10, y: 0, z: 0 };
  const early = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 10,
  });
  assert.equal(early.length, 2);
  assert.deepEqual(early[0].p, [100, 0, 0]);
  assert.equal(Math.round(early[0].distM), 90);
  assert.equal(early[0].reached, false);
  assert.ok(early[0].remainSec > 0);

  const rushed = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 20,
  });
  assert.equal(rushed[0].reached, true);
  assert.equal(rushed[0].remainSec, 0);

  assert.equal(mod.PMC_THREAT_MAX_WINDOW_SEC, 75);

  const late = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 80,
  });
  assert.deepEqual(late, []);
});
