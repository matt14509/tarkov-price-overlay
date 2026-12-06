export const PLAYER_LEVEL_KEY = "tarkov.playerLevel";
export const PLAYER_LEVEL_MIN = 1;
export const PLAYER_LEVEL_MAX = 79;

export function clampPlayerLevel(val: number): number {
  const n = Math.trunc(val);
  return Math.max(PLAYER_LEVEL_MIN, Math.min(PLAYER_LEVEL_MAX, n));
}

export function parsePlayerLevelInput(raw: string): number | null {
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed) || parsed <= 0) return null;
  return clampPlayerLevel(parsed);
}

export function loadPlayerLevel(storage: Pick<Storage, "getItem">): number | null {
  try {
    const raw = storage.getItem(PLAYER_LEVEL_KEY);
    return raw == null ? null : parsePlayerLevelInput(raw);
  } catch {
    return null;
  }
}

export function savePlayerLevel(
  storage: Pick<Storage, "setItem" | "removeItem">,
  level: number | null
): void {
  try {
    if (level == null || !Number.isFinite(level) || level <= 0) {
      storage.removeItem(PLAYER_LEVEL_KEY);
      return;
    }
    storage.setItem(PLAYER_LEVEL_KEY, String(clampPlayerLevel(level)));
  } catch {}
}

export function isFleaUnlocked(
  playerLevel: number | null | undefined,
  itemFleaLevel: number | null | undefined
): boolean | null {
  if (
    playerLevel == null ||
    itemFleaLevel == null ||
    !Number.isFinite(playerLevel) ||
    !Number.isFinite(itemFleaLevel) ||
    playerLevel <= 0 ||
    itemFleaLevel <= 0
  ) {
    return null;
  }
  return playerLevel >= itemFleaLevel;
}
