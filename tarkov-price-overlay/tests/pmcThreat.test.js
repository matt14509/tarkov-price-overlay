import { assert, test } from "./harness.js";
import * as mod from "../src/pmcThreat.js";

test("computePmcThreats excludes own spawn, keeps every nearby candidate, and expires after window", () => {
  const spawns = [
    { p: [0, 0, 0], slots: 2 },
    { p: [20, 0, 0], slots: 1 },
    { p: [100, 0, 0], slots: 1 },
    { p: [0, 0, 200], slots: 1 },
    { p: [302, 0, 0], slots: 1 },
    { p: [303, 0, 0], slots: 1 },
    { p: [900, 0, 0], slots: 1 },
  ];
  const me = { x: 10, y: 0, z: 0 };
  const early = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 10,
  });
  assert.deepEqual(early.map(({ p }) => p), [
    [20, 0, 0], [100, 0, 0], [0, 0, 200], [302, 0, 0],
  ]);
  assert.equal(Math.round(early[1].distM), 90);
  assert.equal(early[1].reached, false);
  assert.ok(early[1].remainSec > 0);

  const rushed = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 20,
  });
  assert.equal(rushed[1].reached, true);
  assert.equal(rushed[1].remainSec, 0);

  assert.equal(mod.PMC_THREAT_MAX_WINDOW_SEC, 75);

  const late = mod.computePmcThreats({
    me,
    pmcSpawns: spawns,
    ownAnchor: { x: 2, y: 0, z: 0 },
    elapsedSec: 80,
  });
  assert.deepEqual(late, []);
});

test("a spawn on another floor remains visible and a late capture does not imply an own spawn", () => {
  const pmcSpawns = [
    { p: [0, 0, 0], slots: 1 },
    { p: [0, 4, 0], slots: 1 },
    { p: [8, 0, 0], slots: 1 },
  ];
  const me = { x: 0, y: 0, z: 0 };
  const early = mod.computePmcThreats({ me, pmcSpawns, ownAnchor: me, elapsedSec: 3 });
  assert.deepEqual(early.map(({ p }) => p), [[0, 4, 0], [8, 0, 0]]);
  const lateCapture = mod.computePmcThreats({ me, pmcSpawns, elapsedSec: 25 });
  assert.equal(lateCapture.length, 3);
});

test("the opposite end of a compact map is outside the nearby radius", () => {
  const pmcSpawns = [0, 15, 25, 45, 65, 95, 180].map((x) => ({ p: [x, 0, 0], slots: 1 }));
  const me = { x: 0, y: 0, z: 0 };
  const nearby = mod.computePmcThreats({ me, pmcSpawns, ownAnchor: me, elapsedSec: 3 });
  assert.deepEqual(nearby.map(({ p }) => p[0]), [15, 25, 45, 65]);
});
