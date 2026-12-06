export type LootContainerSource = {
  key: string;
  name: string;
  pct: number;
};

export type LootFindItem = {
  id: string;
  name: string;
  short_name?: string;
  icon?: string;
  containers: LootContainerSource[];
};

export type LootHitEntry = {
  itemId: string;
  name: string;
  pct: number;
};

export const FIND_LOOT_KEY = "tarkov.radar.findLoot";
export const FIND_LOOT_HIDE_CACHES_KEY = "tarkov.radar.findLootHideCaches";
export const FIND_LOOT_MIN_PCT_KEY = "tarkov.radar.findLootMinPct";
export const MAX_FIND_LOOT = 12;
export const FIND_LOOT_PCT_OPTIONS = [0, 0.1, 0.2, 0.3, 0.5, 1, 2] as const;
export const CACHE_CONTAINER_KEYS: ReadonlySet<string> = new Set([
  "buried-barrel-cache",
  "ground-cache",
]);

export function formatLootHitPct(pct: number): string {
  if (pct >= 1) return `${pct.toFixed(1)}%`;
  if (pct >= 0.01) return `${pct.toFixed(2)}%`;
  return "<0.01%";
}

export function filterVisibleLootContainers(
  containers: LootContainerSource[],
  mapKinds?: ReadonlySet<string> | null,
  excludeKinds?: ReadonlySet<string>,
  minPct = 0
): LootContainerSource[] {
  return containers.filter((c) => {
    if (excludeKinds?.has(c.key)) return false;
    if (minPct > 0 && c.pct < minPct) return false;
    if (mapKinds && mapKinds.size > 0 && !mapKinds.has(c.key)) return false;
    return true;
  });
}

export function matchLootContainers(
  picks: LootFindItem[],
  excludeKinds?: ReadonlySet<string>,
  minPct = 0
): {
  matchedKinds: Set<string>;
  kindHits: Record<string, LootHitEntry[]>;
} {
  const matchedKinds = new Set<string>();
  const kindHits: Record<string, LootHitEntry[]> = {};
  for (const item of picks) {
    for (const c of item.containers) {
      if (excludeKinds?.has(c.key)) continue;
      if (minPct > 0 && c.pct < minPct) continue;
      matchedKinds.add(c.key);
      const list = kindHits[c.key] ?? (kindHits[c.key] = []);
      list.push({ itemId: item.id, name: item.short_name || item.name, pct: c.pct });
    }
  }
  for (const list of Object.values(kindHits)) {
    list.sort((a, b) => b.pct - a.pct);
  }
  return { matchedKinds, kindHits };
}

export function loadHideCaches(storage: Pick<Storage, "getItem">): boolean {
  try {
    return storage.getItem(FIND_LOOT_HIDE_CACHES_KEY) === "1";
  } catch {
    return false;
  }
}

export function saveHideCaches(storage: Pick<Storage, "setItem">, hide: boolean): void {
  try {
    storage.setItem(FIND_LOOT_HIDE_CACHES_KEY, hide ? "1" : "0");
  } catch {}
}

export function loadMinLootPct(storage: Pick<Storage, "getItem">): number {
  try {
    const n = Number(storage.getItem(FIND_LOOT_MIN_PCT_KEY) ?? "0");
    return Number.isFinite(n) && n > 0 ? n : 0;
  } catch {
    return 0;
  }
}

export function saveMinLootPct(storage: Pick<Storage, "setItem">, minPct: number): void {
  try {
    storage.setItem(FIND_LOOT_MIN_PCT_KEY, String(Number.isFinite(minPct) && minPct > 0 ? minPct : 0));
  } catch {}
}

export function loadSavedLootIds(storage: Pick<Storage, "getItem">): string[] {
  try {
    const raw = JSON.parse(storage.getItem(FIND_LOOT_KEY) ?? "[]");
    return Array.isArray(raw) ? raw.filter((x): x is string => typeof x === "string" && x.length > 0).slice(0, MAX_FIND_LOOT) : [];
  } catch {
    return [];
  }
}

export function saveLootIds(storage: Pick<Storage, "setItem">, ids: string[]): void {
  try {
    storage.setItem(FIND_LOOT_KEY, JSON.stringify(ids.slice(0, MAX_FIND_LOOT)));
  } catch {}
}
