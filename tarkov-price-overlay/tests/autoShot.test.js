import { assert, test } from "./harness.js";
import * as mod from "../src/autoShot.js";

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
