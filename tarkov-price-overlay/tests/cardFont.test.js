import { assert, test } from "./harness.js";
import * as mod from "../src/cardFont.js";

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
