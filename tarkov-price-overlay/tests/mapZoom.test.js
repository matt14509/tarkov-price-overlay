import { assert, readFile, test } from "./harness.js";
import { defaultMapZoom } from "../src/mapZoom.js";

test("the default map view is closer on Factory than on Shoreline", async () => {
    const { maps } = JSON.parse(await readFile(new URL("../native-core/data/td_maps.json", import.meta.url)));
    const factory = defaultMapZoom({ img: maps.factory });
    const shoreline = defaultMapZoom({ img: maps.shoreline });

    assert.equal(factory.playerSpan, 104);
    assert.equal(shoreline.playerSpan, 265);
    assert.ok(factory.overviewScale > shoreline.overviewScale);
    assert.ok(shoreline.overviewScale > 1);
});

test("map zoom falls back to feature bounds and handles missing geometry", () => {
    const bounds = { minx: -250, maxx: 250, minz: -150, maxz: 150 };
    assert.equal(defaultMapZoom({ bounds }).playerSpan, 153);
    assert.equal(defaultMapZoom({ bounds, img: { bounds: [[0, 0], [700, 500]] } }).playerSpan, 180);
    assert.deepEqual(defaultMapZoom(null), { playerSpan: 265, overviewScale: 1.07 });
});
