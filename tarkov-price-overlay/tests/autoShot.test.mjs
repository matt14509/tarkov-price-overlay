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

const strings = {
  radarAutoShotOff: "Auto shot [{key}]",
  radarAutoShotOn: "Auto-shot 3s",
  radarAutoShotWait: "Wait game ({key})",
  radarAutoShotErr: "Run as admin",
  radarAutoShotHint: "Press {key}",
};

test("autoShotView classifies off, firing, wait, and uipi error states", () => {
  assert.deepEqual(mod.autoShotView(null, strings), {
    state: "off",
    active: false,
    label: "Auto shot [Pause]",
    title: "Press Pause",
  });
  assert.equal(mod.autoShotView(null, {}).label, "Pause");
  assert.deepEqual(mod.autoShotView({ enabled: true, in_game: true, count: 4, error: null }, strings), {
    state: "on",
    active: true,
    label: "Auto-shot 3s",
    title: "Press Pause",
  });
  assert.deepEqual(mod.autoShotView({ enabled: true, in_game: false, count: 0, error: null }, strings), {
    state: "wait",
    active: true,
    label: "Wait game (Pause)",
    title: "Press Pause",
  });
  const rebound = { enabled: true, in_game: false, count: 0, error: null, key: "F10" };
  assert.equal(mod.autoShotView(rebound, strings).label, "Wait game (F10)");
  assert.equal(mod.autoShotView(rebound, strings).title, "Press F10");
  assert.deepEqual(mod.autoShotView({ enabled: true, in_game: true, count: 0, error: "uipi" }, strings), {
    state: "err",
    active: true,
    label: "Run as admin",
    title: "Run as admin",
  });
});

test("sameAutoShot compares state fields safely", () => {
  const a = { enabled: true, in_game: true, count: 1, error: null };
  assert.equal(mod.sameAutoShot(null, null), true);
  assert.equal(mod.sameAutoShot(null, a), false);
  assert.equal(mod.sameAutoShot(a, { ...a }), true);
  assert.equal(mod.sameAutoShot(a, { ...a, count: 2 }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, in_game: false }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, error: "uipi" }), false);
  assert.equal(mod.sameAutoShot(a, { ...a, key: "F10" }), false);
  assert.equal(mod.sameAutoShot({ ...a, manual_key: null }, { ...a, manual_key: "F11" }), false);
});
