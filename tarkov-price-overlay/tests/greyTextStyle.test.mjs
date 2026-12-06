import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";

const css = await readFile(new URL("../src/App.css", import.meta.url), "utf8");

test("semantic text tokens render crisp white", () => {
  for (const token of ["--text-primary", "--text-secondary", "--text-muted", "--text-disabled"]) {
    const match = css.match(new RegExp(`${token}:\\s*([^;]+);`));
    assert.ok(match, `${token} should exist in App.css`);
    assert.equal(match[1].trim().toLowerCase(), "#ffffff", `${token} should be #ffffff`);
  }
});

test("sub-price rows have full opacity and bumped sub-text scale", () => {
  const subPriceBlock = css.match(/\.sub-price\s*\{([^}]*)\}/);
  assert.ok(subPriceBlock, ".sub-price rule should exist");
  assert.equal(/opacity\s*:/.test(subPriceBlock[1]), false, ".sub-price should not dim text with opacity");

  const sm = css.match(/--card-fs-sm:\s*calc\(var\(--card-fs\)\s*\*\s*([0-9.]+)\)/);
  const xs = css.match(/--card-fs-xs:\s*calc\(var\(--card-fs\)\s*\*\s*([0-9.]+)\)/);
  const xxs = css.match(/--card-fs-xxs:\s*calc\(var\(--card-fs\)\s*\*\s*([0-9.]+)\)/);
  assert.ok(sm && Number(sm[1]) >= 0.94, "--card-fs-sm should be >= 0.94x");
  assert.ok(xs && Number(xs[1]) >= 0.9, "--card-fs-xs should be >= 0.90x");
  assert.ok(xxs && Number(xxs[1]) >= 0.84, "--card-fs-xxs should be >= 0.84x");
});
