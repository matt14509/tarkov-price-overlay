import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

let mod;
try {
  const source = await readFile(new URL("../src/priceColor.ts", import.meta.url), "utf8");
  const { outputText } = ts.transpileModule(source, {
    compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2020 },
  });
  mod = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
} catch {
  mod = {};
}

test("itemPriceColorTier classifies item by price per slot", () => {
  assert.equal(mod.itemPriceColorTier(null, null, 1, 1), null);
  assert.equal(mod.itemPriceColorTier(0, null, 1, 1), null);
  assert.equal(mod.itemPriceColorTier(8000, null, 1, 1), "junk");
  assert.equal(mod.itemPriceColorTier(15000, null, 1, 1), "common");
  assert.equal(mod.itemPriceColorTier(35000, null, 1, 1), "good");
  assert.equal(mod.itemPriceColorTier(75000, null, 1, 1), "rare");
  assert.equal(mod.itemPriceColorTier(120000, null, 1, 1), "jackpot");
  assert.equal(mod.itemPriceColorTier(null, 60000, 1, 2), "good");
  assert.equal(mod.itemPriceColorTier(36000, null, 2, 2), "junk");
});
