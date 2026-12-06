import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

let mod;
try {
  const source = await readFile(new URL("../src/extractIcon.ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2020 },
  });
  mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
} catch {
  mod = {};
}

test("extractFactionTheme maps pmc, scav, and shared to distinct tarkov.dev colors", () => {
  const pmc = mod.extractFactionTheme("pmc");
  const scav = mod.extractFactionTheme("scav");
  const shared = mod.extractFactionTheme("shared");
  const fallback = mod.extractFactionTheme("");

  assert.equal(pmc.faction, "pmc");
  assert.equal(pmc.labelClass, "ex-pmc");
  assert.match(pmc.badge, /^#[0-9a-f]{6}$/i);
  assert.match(pmc.text, /^#[0-9a-f]{6}$/i);
  assert.notEqual(pmc.badge, scav.badge);
  assert.notEqual(pmc.text, scav.text);

  assert.equal(scav.faction, "scav");
  assert.equal(scav.labelClass, "ex-scav");
  assert.notEqual(scav.badge, "#f0f0f0");

  assert.equal(shared.faction, "shared");
  assert.equal(shared.labelClass, "ex-shared");
  assert.notEqual(shared.badge, pmc.badge);
  assert.notEqual(shared.badge, scav.badge);
  assert.deepEqual(fallback, shared);
});

test("extractBadgeSize scales down in mini mode and returns integer pixel sizes", () => {
  const full = mod.extractBadgeSize(false);
  const mini = mod.extractBadgeSize(true);
  assert.ok(full.w >= 14 && full.h >= 18);
  assert.ok(mini.w < full.w && mini.h < full.h);
  assert.ok(full.h > full.w);
  assert.ok(mini.h > mini.w);
});

test("EXTRACT_SHIELD defines shield outline, inner path, and runner strokes", () => {
  const s = mod.EXTRACT_SHIELD;
  assert.ok(s.viewBox);
  assert.match(s.outerPath, /^M\s/);
  assert.match(s.innerPath, /^M\s/);
  assert.equal(s.outerFill, "#ffffff");
  assert.equal(s.runnerFill, "#0b0e12");
  assert.ok(Array.isArray(s.runnerStrokes) && s.runnerStrokes.length >= 3);
  assert.ok(s.head && s.head.r > 1);
});

test("isExtractVisible shows shared extracts when either pmc or scav layer is enabled", () => {
  assert.equal(mod.isExtractVisible("pmc", true, false), true);
  assert.equal(mod.isExtractVisible("pmc", false, true), false);
  assert.equal(mod.isExtractVisible("pmc", false, false), false);

  assert.equal(mod.isExtractVisible("scav", false, true), true);
  assert.equal(mod.isExtractVisible("scav", true, false), false);
  assert.equal(mod.isExtractVisible("scav", false, false), false);

  assert.equal(mod.isExtractVisible("shared", true, false), true);
  assert.equal(mod.isExtractVisible("shared", false, true), true);
  assert.equal(mod.isExtractVisible("shared", true, true), true);
  assert.equal(mod.isExtractVisible("shared", false, false), false);
  assert.equal(mod.isExtractVisible("", false, true), true);
});
