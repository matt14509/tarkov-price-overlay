type Position = [number, number, number];
type MapLock = { type: string; p: Position; key?: string | null; kn?: string };

export const RICH_LOOT_KEYS: Readonly<Record<string, { id: string; label: string }>> = {
  "shturmans-stash": { id: "5d08d21286f774736e7c94c3", label: "radarLootShturmanKey" },
};

export function nearbyLootDoors(loot: Position, locks: MapLock[], floorOf: (p: Position) => string | null) {
  const floor = floorOf(loot);
  return locks.flatMap((lock) => {
    if (lock.type !== "door" || !lock.key || Math.abs(loot[1] - lock.p[1]) > 3 || floorOf(lock.p) !== floor) return [];
    const metres = Math.hypot(loot[0] - lock.p[0], loot[2] - lock.p[2]);
    return metres <= 10 ? [{ lock, metres }] : [];
  }).sort((a, b) => a.metres - b.metres).slice(0, 2);
}
