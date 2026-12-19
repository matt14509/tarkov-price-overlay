import { assert, test } from "./harness.js";
import { INTELLIGENCE_CENTER_ID, fleaMarketFee, sellAdvice, stillNeeded } from "../src/sellAdvice.js";
import { effectiveFaction, filterFactionQuests } from "../src/factionQuests.js";

test("sale advice keeps the previous fee, discount and quest prioritization", () => {
    assert.equal(fleaMarketFee(10000, 50000), 6600);
    assert.equal(fleaMarketFee(10000, 50000, undefined, 3, 50), 3630);
    const input = { basePrice: 10000, fleaPrice: 50000, noFlea: false, traders: [{ name: "Trader", price: 40000 }],
        quests: [], hideoutLevels: { [INTELLIGENCE_CENTER_ID]: 3 }, hideoutMgmtLevel: 50 };
    const sale = sellAdvice(input);
    assert.equal(sale.fleaNet, 46370);
    assert.equal(sale.margin, 6370);
    assert.equal(sale.verdict, "flea");
    const keep = sellAdvice({ ...input, quests: [
        { name: "Kappa", count: 1, fir: true, kappa: true, status: null },
        { name: "Started", count: 2, fir: true, kappa: false, status: "started" },
    ] });
    assert.equal(keep.verdict, "keep");
    assert.deepEqual(keep.keep, { kind: "quest", name: "Started", count: 2, fir: true, started: true });
    assert.deepEqual(stillNeeded([{ name: "Wide", alternatives: 21, kappa: true }], [{ station_id: "a", level: 2 }], { a: 2 }), { any: false, kappa: false });
});

test("faction quest filtering keeps both-faction alternatives and preserves unrelated rows", () => {
    const bear = { name: "Quest", faction: "BEAR", count: 2, fir: true };
    const usec = { name: "Quest", faction: "USEC", count: 2, fir: true };
    const neutral = { name: "Neutral" };
    assert.equal(effectiveFaction("auto", "USEC"), "USEC");
    assert.equal(effectiveFaction("BEAR", "USEC"), "BEAR");
    assert.equal(effectiveFaction("auto", null), null);
    assert.deepEqual(filterFactionQuests([bear, neutral, usec], null), [{ ...bear, factionTag: "both" }, neutral]);
    assert.deepEqual(filterFactionQuests([bear, neutral, usec], "USEC"), [neutral, usec]);
});
