import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

let mod;
try {
  const source = await readFile(new URL("../src/autoShot.ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2020 },
  });
  mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
} catch {
  mod = {};
}

test("sameAutoShot compares state fields safely", () => {
  const a = { enabled: true, in_game: true, count: 1, error: null };
  assert.equal(mod.sameAutoShot(null, null), true);
  assert.equal(mod.sameAutoShot(null, a), false);
  assert.equal(mod.sameAutoShot(a, { ...a }), true);
  assert.equal(mod.sameAutoShot(a, { ...a, count: 2 }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, in_game: false }), false);
  assert.equal(mod.sameAutoShot({ ...a, in_raid: true }, { ...a, in_raid: false }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, error: "uipi" }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, key: "F10" }), false);
  assert.equal(mod.sameAutoShot({ ...a, manual_key: null }, { ...a, manual_key: "F11" }), false);
});
