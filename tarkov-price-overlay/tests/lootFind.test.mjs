import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

let mod;
try {
  const source = await readFile(new URL("../src/lootFind.ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2020 },
  });
  mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
} catch {
  mod = {};
}

test("matchLootContainers indexes selected items by container kind and sorts by chance", () => {
  const picks = [
    {
      id: "thermite",
      name: "Thermite",
      containers: [
        { key: "technical-supply-crate", name: "Tech crate", pct: 1.24 },
        { key: "duffle-bag", name: "Duffle bag", pct: 0.01 },
      ],
    },
    {
      id: "eagle",
      name: "Eagle",
      containers: [
        { key: "toolbox", name: "Toolbox", pct: 0.65 },
        { key: "technical-supply-crate", name: "Tech crate", pct: 0.47 },
      ],
    },
  ];
  const res = mod.matchLootContainers(picks);
  assert.equal(res.matchedKinds.has("technical-supply-crate"), true);
  assert.equal(res.matchedKinds.has("toolbox"), true);
  assert.equal(res.matchedKinds.has("medbag"), false);
  assert.deepEqual(
    res.kindHits["technical-supply-crate"].map((x) => x.itemId),
    ["thermite", "eagle"]
  );
  assert.equal(mod.formatLootHitPct(1.243), "1.2%");
  assert.equal(mod.formatLootHitPct(0.008), "<0.01%");
});

test("CACHE_CONTAINER_KEYS excludes buried barrels and ground caches cleanly", () => {
  const picks = [
    {
      id: "thermite",
      name: "Thermite",
      containers: [
        { key: "duffle-bag", name: "Спортивная сумка", pct: 0.174 },
        { key: "buried-barrel-cache", name: "Закопанная бочка", pct: 0.133 },
        { key: "ground-cache", name: "Закопанный ящик", pct: 0.11 },
        { key: "dead-scav", name: "Труп дикого", pct: 0.095 },
      ],
    },
  ];
  const filtered = mod.filterVisibleLootContainers(
    picks[0].containers,
    new Set(["duffle-bag", "buried-barrel-cache", "ground-cache", "dead-scav"]),
    mod.CACHE_CONTAINER_KEYS
  );
  assert.deepEqual(filtered.map((c) => c.key), ["duffle-bag", "dead-scav"]);

  const matched = mod.matchLootContainers(picks, mod.CACHE_CONTAINER_KEYS);
  assert.equal(matched.matchedKinds.has("buried-barrel-cache"), false);
  assert.equal(matched.matchedKinds.has("ground-cache"), false);
  assert.equal(matched.matchedKinds.has("duffle-bag"), true);
  assert.equal(matched.matchedKinds.has("dead-scav"), true);
});

test("loot hit highlight outline does not animate pulse", async () => {
  const css = await readFile(new URL("../src/App.css", import.meta.url), "utf8");
  const m = css.match(/\.radar-loot-hit-ring\s*\{([^}]*)\}/);
  assert.ok(m, ".radar-loot-hit-ring rule should exist");
  assert.equal(/animation\s*:/.test(m[1]), false, ".radar-loot-hit-ring should not pulse");
});

test("minPct filters out low-chance containers cleanly", () => {
  const picks = [
    {
      id: "gpu",
      name: "GPU",
      containers: [
        { key: "pc-block", name: "PC block", pct: 1.27 },
        { key: "duffle-bag", name: "Duffle bag", pct: 0.077 },
        { key: "dead-scav", name: "Dead Scav", pct: 0.041 },
      ],
    },
  ];
  const filtered = mod.filterVisibleLootContainers(picks[0].containers, null, undefined, 0.2);
  assert.deepEqual(filtered.map((c) => c.key), ["pc-block"]);

  const matched = mod.matchLootContainers(picks, undefined, 0.2);
  assert.equal(matched.matchedKinds.has("pc-block"), true);
  assert.equal(matched.matchedKinds.has("duffle-bag"), false);
  assert.equal(matched.matchedKinds.has("dead-scav"), false);
  assert.ok(mod.FIND_LOOT_PCT_OPTIONS.includes(0.2));
  assert.ok(mod.FIND_LOOT_PCT_OPTIONS.includes(0.5));
  assert.ok(mod.FIND_LOOT_PCT_OPTIONS.includes(1));
});
