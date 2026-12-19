import { assert, test } from "./harness.js";
import * as mod from "../src/priceColor.js";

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
