import assert from "node:assert/strict";
import { readFile } from "node:fs/promises";
import test from "node:test";
import ts from "typescript";

const source = await readFile(new URL("../src/lootIcons.ts", import.meta.url), "utf8");
const { outputText } = ts.transpileModule(source, { compilerOptions: { module: ts.ModuleKind.ES2022, target: ts.ScriptTarget.ES2022 } });
const icons = await import(`data:text/javascript;base64,${Buffer.from(outputText).toString("base64")}`);
const radar = await readFile(new URL("../python-core/radar.py", import.meta.url), "utf8");
const table = radar.match(/LOOT_GROUPS: dict = \{([\s\S]*?)\n\}/)[1];
const kinds = [...table.matchAll(/"([a-z-]+)": "[a-z]"/g)].map((m) => m[1]);

test("엔진의 상자 종류 전부에 전용 아이콘이 있다", () => {
  assert.ok(kinds.length >= 27);
  for (const kind of kinds) assert.ok(icons.LOOT_ICON_PATH[icons.LOOT_KIND_ICON[kind]], kind);
});

test("묶음 대표 아이콘과 모르는 종류", () => {
  const groups = new Set([...table.matchAll(/"[a-z-]+": "([a-z])"/g)].map((m) => m[1]));
  assert.equal(groups.size, 10);
  for (const g of groups) assert.ok(icons.LOOT_ICON_PATH[icons.LOOT_GROUP_ICON[g]], g);
  assert.equal(icons.lootIconOf("safe", "b"), "safe");
  assert.equal(icons.lootIconOf("새 상자", "m"), "medbag");
  assert.equal(icons.lootIconOf(undefined, "없는 묶음"), "crate");
});

test("축척에 따라 점에서 아이콘으로 커진다", () => {
  assert.deepEqual([0.3, 0.5, 1.2, 2.5].map(icons.lootBadgeSize), [0, 11, 15, 19]);
});

test("값진 묶음을 나중에 그리고 원본 순서는 건드리지 않는다", () => {
  const rows = [[0, 0, 0, "v"], [0, 0, 0, "d"], [0, 0, 0, "w"], [0, 0, 0, "b"]];
  assert.deepEqual(icons.lootInDrawOrder(rows).map((r) => r[3]), ["d", "b", "w", "v"]);
  assert.equal(rows[0][3], "v");
  assert.equal(icons.lootInDrawOrder(rows), icons.lootInDrawOrder(rows));
});

test("buried caches and barrels default on while other loot groups default off", () => {
  assert.equal(icons.LOOT_DEFAULT.gc, true);
  assert.equal(icons.LOOT_DEFAULT.bb, true);
  assert.equal(icons.LOOT_DEFAULT.c, true);
  for (const g of ["w", "t", "m", "v", "j", "s", "f", "b", "d"]) {
    assert.equal(icons.LOOT_DEFAULT[g], false);
  }
});

test("lootRowVisible filters ground-cache and buried-barrel-cache independently", () => {
  const ground = [10, 0, 20, "c", "ground-cache"];
  const barrel = [30, 0, 40, "c", "buried-barrel-cache"];
  const stash = [50, 0, 60, "c", "shturmans-stash"];
  const safe = [70, 0, 80, "v", "safe"];
  assert.equal(icons.lootRowVisible(ground, { gc: true, bb: false, c: false }), true);
  assert.equal(icons.lootRowVisible(barrel, { gc: true, bb: false, c: false }), false);
  assert.equal(icons.lootRowVisible(barrel, { gc: false, bb: true, c: false }), true);
  assert.equal(icons.lootRowVisible(stash, { gc: false, bb: false, c: true }), true);
  assert.equal(icons.lootRowVisible(safe, { gc: true, bb: true, v: false }), false);
  assert.equal(icons.lootRowVisible(safe, { gc: false, bb: false, v: true }), true);
});

test("lootRowColor distinguishes ground-cache and buried-barrel-cache", () => {
  const colors = { c: "#b39ddb", v: "#ffd54f" };
  const groundColor = icons.lootRowColor([0, 0, 0, "c", "ground-cache"], colors);
  const barrelColor = icons.lootRowColor([0, 0, 0, "c", "buried-barrel-cache"], colors);
  assert.notEqual(groundColor, barrelColor);
  assert.equal(groundColor, icons.STASH_KIND_COLOR["ground-cache"]);
  assert.equal(barrelColor, icons.STASH_KIND_COLOR["buried-barrel-cache"]);
  assert.equal(icons.lootRowColor([0, 0, 0, "v", "safe"], colors), "#ffd54f");
});

test("countStashKinds counts ground caches, barrels, and other c stashes", () => {
  const rows = [
    [0, 0, 0, "c", "ground-cache"],
    [1, 0, 1, "c", "ground-cache"],
    [2, 0, 2, "c", "buried-barrel-cache"],
    [3, 0, 3, "c", "shturmans-stash"],
    [4, 0, 4, "v", "safe"],
  ];
  assert.deepEqual(icons.countStashKinds(rows), { ground: 2, barrel: 1, other: 1 });
});

test("RICH_CONTAINER_KEYS includes only high-value container kinds and excludes clutter", () => {
  assert.equal(icons.LOOT_DEFAULT.rich, false);
  for (const k of [
    "shturmans-stash",
    "safe",
    "technical-supply-crate",
    "ration-supply-crate",
    "medical-supply-crate",
    "plastic-suitcase",
  ]) {
    assert.equal(icons.RICH_CONTAINER_KEYS.has(k), true, `${k} should be rich`);
  }
  for (const clutter of [
    "duffle-bag",
    "weapon-box",
    "drawer",
    "jacket",
    "toolbox",
    "wooden-crate",
    "wooden-ammo-box",
    "cash-register",
    "dead-scav",
    "pc-block",
  ]) {
    assert.equal(icons.RICH_CONTAINER_KEYS.has(clutter), false, `${clutter} must not clutter rich`);
  }
  const safe = [0, 0, 0, "v", "safe"];
  const duffle = [0, 0, 0, "b", "duffle-bag"];
  const tech = [0, 0, 0, "t", "technical-supply-crate"];
  assert.equal(icons.lootRowVisible(safe, { rich: true, v: false }), true);
  assert.equal(icons.lootRowVisible(tech, { rich: true, t: false }), true);
  assert.equal(icons.lootRowVisible(duffle, { rich: true, b: false }), false);
  assert.equal(icons.countRichContainers([safe, duffle, tech]), 2);
});

test("Rich containers toggle lives in the container chip row rather than xtools", async () => {
  const radarMap = await readFile(new URL("../src/RadarMap.tsx", import.meta.url), "utf8");
  const controls = await readFile(new URL("../web-ui/src/map_loot_controls.rs", import.meta.url), "utf8");
  const lootRowIdx = controls.indexOf('class="radar-layers radar-lootrow"');
  const richChipIdx = controls.indexOf("layer_chip(rich, action)");
  const looseChipIdx = controls.indexOf("layer_chip(&loose.chip, action)");
  const priceSelIdx = controls.indexOf('data-tool="loot-rich-price"');
  assert.match(radarMap, /name="map-loot-controls"/);
  assert.ok(lootRowIdx > 0 && richChipIdx > lootRowIdx, "loot-rich chip must render inside radar-lootrow");
  assert.ok(looseChipIdx > richChipIdx, "dedicated loot-loose toggle must sit right beside loot-rich");
  assert.ok(priceSelIdx > looseChipIdx, "loot-rich-price selector must render right beside loot-loose");
  assert.equal(radarMap.includes('data-tool="loot-rich"'), false, "loot-rich should not be placed in radar-xtools");
  assert.equal(icons.LOOT_DEFAULT.loose, false);
});

test("filterRichLoose, persistence, price formatting, and styling work accurately", () => {
  const rows = [
    [10, 0, 20, 120_000, [["Item100k", 120_000]]],
    [30, 0, 40, 225_000, [["GPU", 225_000]]],
    [50, 0, 60, 580_000, [["LEDX", 580_000]]],
    [70, 0, 80, 1_200_000, [["Marked", 1_200_000]]],
  ];
  assert.deepEqual(icons.filterRichLoose(rows, 0), []);
  assert.equal(icons.filterRichLoose(rows, 100_000).length, 4);
  assert.equal(icons.filterRichLoose(rows, 200_000).length, 3);
  assert.equal(icons.filterRichLoose(rows, 300_000).length, 2);
  assert.equal(icons.filterRichLoose(rows, 500_000).length, 2);
  assert.equal(icons.filterRichLoose(rows, 1_000_000).length, 1);

  const store = new Map();
  const mockStorage = { getItem: (k) => store.get(k) ?? null, setItem: (k, v) => store.set(k, v) };
  assert.equal(icons.loadRichLooseMin(mockStorage), icons.DEFAULT_RICH_LOOSE_MIN);
  icons.saveRichLooseMin(mockStorage, 500_000);
  assert.equal(icons.loadRichLooseMin(mockStorage), 500_000);
  store.set(icons.RICH_LOOSE_MIN_KEY, "0");
  assert.equal(icons.loadRichLooseMin(mockStorage), icons.DEFAULT_RICH_LOOSE_MIN);

  assert.equal(icons.formatLoosePriceShort(580_000, "ru"), "580к");
  assert.equal(icons.formatLoosePriceShort(1_500_000, "ru"), "1.5М");
  assert.equal(icons.formatLoosePriceShort(300_000, "en"), "300k");
  assert.equal(icons.richLooseStyle(225_000).high, false);
  assert.equal(icons.richLooseStyle(580_000).high, true);
});

test("The dedicated toolbar button toggles the Battle Pass document layer", async () => {
  assert.equal(
    icons.bpDocSummary([10, 2, 20, ["Финансовая документация", "Проектная документация"]]),
    "Финансовая документация, Проектная документация"
  );
  const radarMap = await readFile(new URL("../src/RadarMap.tsx", import.meta.url), "utf8");
  const toolbar = await readFile(new URL("../web-ui/src/map_toolbar.rs", import.meta.url), "utf8");
  assert.match(toolbar, /data-tool="bp-document-spawns"/);
  assert.match(radarMap, /case "documents":[\s\S]*?onToggleLayer\("documents"\)/);
  assert.match(radarMap, /localDocumentSpawns \?\? \[\]/);
  assert.match(radarMap, /documents, quests, friends: players/);
});
