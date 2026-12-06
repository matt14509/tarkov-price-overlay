import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const source = await readFile(new URL("../src/questArrowFocus.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
});
const mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);

test("filterQuestsForArrows shows all when unfocused and filters to 1 or multiple picked quests", () => {
  const quests = [
    { task: "q1", name: "Aquarius" },
    { task: "q2", name: "Golden Swag" },
    { task: "q2", name: "Golden Swag", objective: "key" },
    { task: "q3", name: "Bad Rep Evidence" },
  ];

  assert.equal(mod.filterQuestsForArrows(quests, new Set()).length, 4);
  assert.deepEqual(
    mod.filterQuestsForArrows(quests, new Set(["q2"])).map((q) => q.task),
    ["q2", "q2"]
  );
  assert.deepEqual(
    mod.filterQuestsForArrows(quests, new Set(["q1", "q3"])).map((q) => q.task),
    ["q1", "q3"]
  );
  assert.equal(mod.filterQuestsForArrows(quests, new Set(["completed-old"])).length, 4);
});

test("uniqueArrowQuests deduplicates multi-objective quests and toggles cleanly", () => {
  const quests = [
    { task: "q1", name: "Aquarius" },
    { task: "q1", name: "Aquarius" },
    { task: "q2", name: "Story A", story: "ch1" },
  ];
  assert.deepEqual(mod.uniqueArrowQuests(quests), [
    { id: "q1", name: "Aquarius", story: false },
    { id: "q2", name: "Story A", story: true },
  ]);

  let ids = [];
  ids = mod.toggleArrowFocusList(ids, "q1");
  ids = mod.toggleArrowFocusList(ids, "q2");
  assert.deepEqual(ids, ["q1", "q2"]);
  ids = mod.toggleArrowFocusList(ids, "q1");
  assert.deepEqual(ids, ["q2"]);

  const active = mod.activeArrowFocusSet(quests, ["q2", "stale"]);
  assert.deepEqual([...active], ["q2"]);
});

test("loadArrowFocusMap and saveArrowFocusMap handle valid and invalid storage safely", () => {
  const map = new Map();
  const storage = {
    getItem: (k) => (map.has(k) ? map.get(k) : null),
    setItem: (k, v) => map.set(k, v),
  };
  assert.deepEqual(mod.loadArrowFocusMap(storage), {});
  mod.saveArrowFocusMap(storage, { customs: ["q1", "q3"] });
  assert.deepEqual(mod.loadArrowFocusMap(storage), { customs: ["q1", "q3"] });
  storage.setItem(mod.ARROW_FOCUS_KEY, "broken-json");
  assert.deepEqual(mod.loadArrowFocusMap(storage), {});
});
