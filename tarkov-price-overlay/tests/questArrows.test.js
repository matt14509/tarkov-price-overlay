import { assert, test } from "./harness.js";
import * as mod from "../src/questArrows.js";

const identityToScreen = (gx, gz) => ({ x: 200 + gx, y: 200 - gz });

test("computeQuestArrows computes exact screen angles for cardinal directions", () => {
  const me = { x: 0, y: 0, z: 0 };
  const quests = [
    { name: "North", x: 0, z: 100 },
    { name: "East", x: 100, z: 0 },
    { name: "South", x: 0, z: -100 },
    { name: "West", x: -100, z: 0 },
  ];
  const out = mod.computeQuestArrows({ me, quests, toScreen: identityToScreen, baseRadius: 24 });
  const byName = Object.fromEntries(out.map((a) => [a.name, a]));
  assert.equal(Math.round(byName.North.angleDeg), 0);
  assert.equal(Math.round(byName.East.angleDeg), 90);
  assert.equal(Math.abs(Math.round(byName.South.angleDeg)), 180);
  assert.equal(Math.round(byName.West.angleDeg), -90);
});

test("computeQuestArrows follows rotated toScreen projection", () => {
  const me = { x: 10, y: 0, z: 20 };
  const rotated90 = (gx, gz) => {
    const dx = gx - 10;
    const dz = gz - 20;
    return { x: 200 - dz, y: 200 - dx };
  };
  const out = mod.computeQuestArrows({
    me,
    quests: [{ name: "Forward", x: 10, z: 120 }],
    toScreen: rotated90,
    baseRadius: 24,
  });
  assert.equal(out.length, 1);
  assert.equal(Math.round(out[0].angleDeg), -90);
  assert.equal(Math.round(out[0].distM), 100);
});

test("computeQuestArrows skips quests already inside player ring", () => {
  const me = { x: 0, y: 0, z: 0 };
  const out = mod.computeQuestArrows({
    me,
    quests: [
      { name: "Here", x: 5, z: 5 },
      { name: "Far", x: 0, z: 80 },
    ],
    toScreen: identityToScreen,
    baseRadius: 24,
  });
  assert.deepEqual(
    out.map((a) => a.name),
    ["Far"],
  );
});

test("computeQuestArrows orders closest first, staggers same-direction arrows radially, and caps narrow cone at 3", () => {
  const me = { x: 0, y: 0, z: 0 };
  const quests = [
    { name: "Q4", x: 0, z: 400 },
    { name: "Q2", x: 5, z: 200 },
    { name: "Q1", x: 0, z: 100 },
    { name: "Q3", x: -4, z: 300 },
  ];
  const out = mod.computeQuestArrows({ me, quests, toScreen: identityToScreen, baseRadius: 24 });
  assert.deepEqual(
    out.map((a) => [a.name, a.radius]),
    [
      ["Q1", 24],
      ["Q2", 32],
      ["Q3", 40],
    ],
  );
});
