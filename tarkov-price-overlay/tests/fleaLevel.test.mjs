import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const source = await readFile(new URL("../src/fleaLevel.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, {
  compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 },
});
const mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);

function makeStorage(initial = {}) {
  const map = new Map(Object.entries(initial));
  return {
    getItem(k) {
      return map.has(k) ? map.get(k) : null;
    },
    setItem(k, v) {
      map.set(k, String(v));
    },
    removeItem(k) {
      map.delete(k);
    },
  };
}

test("parsePlayerLevelInput handles blank, invalid, and clamped numbers", () => {
  assert.equal(mod.parsePlayerLevelInput(""), null);
  assert.equal(mod.parsePlayerLevelInput("   "), null);
  assert.equal(mod.parsePlayerLevelInput("abc"), null);
  assert.equal(mod.parsePlayerLevelInput("0"), null);
  assert.equal(mod.parsePlayerLevelInput("1"), 1);
  assert.equal(mod.parsePlayerLevelInput("25"), 25);
  assert.equal(mod.parsePlayerLevelInput("99"), 79);
});

test("loadPlayerLevel and savePlayerLevel persist and clear level cleanly", () => {
  const storage = makeStorage();
  assert.equal(mod.loadPlayerLevel(storage), null);
  mod.savePlayerLevel(storage, 22);
  assert.equal(mod.loadPlayerLevel(storage), 22);
  mod.savePlayerLevel(storage, 999);
  assert.equal(mod.loadPlayerLevel(storage), 79);
  mod.savePlayerLevel(storage, null);
  assert.equal(mod.loadPlayerLevel(storage), null);
});

test("isFleaUnlocked compares player level against item Flea unlock level", () => {
  assert.equal(mod.isFleaUnlocked(null, 25), null);
  assert.equal(mod.isFleaUnlocked(25, null), null);
  assert.equal(mod.isFleaUnlocked(24, 25), false);
  assert.equal(mod.isFleaUnlocked(25, 25), true);
  assert.equal(mod.isFleaUnlocked(40, 25), true);
  assert.equal(mod.isFleaUnlocked(15, 40), false);
});
