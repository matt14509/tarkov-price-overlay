import { rustUi } from "./WasmPanel.js";

export const FIND_LOOT_KEY = "tarkov.radar.findLoot";
export const FIND_LOOT_HIDE_CACHES_KEY = "tarkov.radar.findLootHideCaches";
export const FIND_LOOT_MIN_PCT_KEY = "tarkov.radar.findLootMinPct";
export const MAX_FIND_LOOT = 12;
export const FIND_LOOT_PCT_OPTIONS = [0, 0.1, 0.2, 0.3, 0.5, 1, 2];
export const CACHE_CONTAINER_KEYS = new Set([
    "buried-barrel-cache",
    "ground-cache",
]);
export function formatLootHitPct(pct) {
    if (pct >= 1)
        return `${pct.toFixed(1)}%`;
    if (pct >= 0.01)
        return `${pct.toFixed(2)}%`;
    return "<0.01%";
}
export function filterVisibleLootContainers(containers, mapKinds, excludeKinds, minPct = 0) {
    return rustUi().filter_loot_containers(containers, [...(mapKinds ?? [])], [...(excludeKinds ?? [])], minPct).map((index) => containers[index]);
}
export function matchLootContainers(picks, excludeKinds, minPct = 0) {
    const hits = rustUi().match_loot_containers(picks, [...(excludeKinds ?? [])], minPct);
    return { matchedKinds: new Set(hits.map(([kind]) => kind)), kindHits: Object.fromEntries(hits) };
}
export const loadHideCaches = (store) => rustUi().load_loot_hide_caches(store);
export const saveHideCaches = (store, hide) => rustUi().save_loot_hide_caches(store, hide);
export const loadMinLootPct = (store) => rustUi().load_min_loot_pct(store);
export const saveMinLootPct = (store, pct) => rustUi().save_min_loot_pct(store, pct);
export const loadSavedLootIds = (store) => rustUi().load_saved_loot_ids(store);
export const saveLootIds = (store, ids) => rustUi().save_loot_ids(store, ids);
