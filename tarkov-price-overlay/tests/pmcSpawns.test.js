import { assert, test } from "./harness.js";
import * as mod from "../src/pmcSpawns.js";

test("clusterPmcSpawns keeps only p spawns and merges nearby squad slots into centroids", () => {
  const rows = [
    [10, 0, 20, "p"],
    [14, 0.2, 23, "p"],
    [12, 0.4, 21, "p"],
    [100, 5, 100, "p"],
    [10, 8, 20, "p"],
    [50, 0, 50, "s"],
    [60, 0, 60, "b"],
    [70, 0, 70, "o"],
  ];
  const clusters = mod.clusterPmcSpawns(rows);
  assert.equal(clusters.length, 3);
  assert.deepEqual(clusters[0].p, [12, 0.2, 21.3]);
  assert.equal(clusters[0].slots, 3);
  assert.deepEqual(clusters[1].p, [100, 5, 100]);
  assert.equal(clusters[1].slots, 1);
  assert.deepEqual(clusters[2].p, [10, 8, 20]);
  assert.equal(clusters[2].slots, 1);
});

test("clusterPmcSpawns returns empty array for missing input and defines icon style", () => {
  assert.deepEqual(mod.clusterPmcSpawns(undefined), []);
  assert.deepEqual(mod.clusterPmcSpawns([]), []);
  assert.match(mod.PMC_SPAWN_STYLE.fill, /^#[0-9a-f]{6}$/i);
  assert.equal(mod.PMC_SPAWN_STYLE.stroke, "#ffffff");
  assert.ok(mod.pmcSpawnRadius(false) > mod.pmcSpawnRadius(true));
});
