import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

let mod;
try {
  const source = await readFile(new URL("../src/cardFont.ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2020 },
  });
  mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
} catch {
  mod = {};
}

test("CARD_FONT defaults to 15 and allows 12..24px range", () => {
  assert.equal(mod.CARD_FONT_DEFAULT, 15);
  assert.equal(mod.CARD_FONT_MIN, 12);
  assert.equal(mod.CARD_FONT_MAX, 24);
  assert.deepEqual(
    mod.cardFontOptions(),
    [12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24]
  );
});

test("resolveCardFontSize migrates legacy default 13 once to 15", () => {
  assert.deepEqual(mod.resolveCardFontSize(undefined, false), { fontSize: 15, migrated: true });
  assert.deepEqual(mod.resolveCardFontSize(13, false), { fontSize: 15, migrated: true });
  assert.deepEqual(mod.resolveCardFontSize(13, true), { fontSize: 13, migrated: false });
  assert.deepEqual(mod.resolveCardFontSize(18, false), { fontSize: 18, migrated: true });
});

test("resolveCardFontSize clamps out-of-range values", () => {
  assert.equal(mod.resolveCardFontSize(8, true).fontSize, 12);
  assert.equal(mod.resolveCardFontSize(32, true).fontSize, 24);
  assert.equal(mod.resolveCardFontSize(Number.NaN, true).fontSize, 15);
});
