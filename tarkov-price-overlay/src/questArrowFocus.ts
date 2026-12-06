export const ARROW_FOCUS_KEY = "tarkov.radar.arrowFocusQuests";

export type ArrowQuestLike = {
  task?: string;
  name: string;
  story?: string;
};

export function questArrowId(q: { task?: string; name: string }): string {
  return q.task ?? q.name;
}

export function uniqueArrowQuests<T extends ArrowQuestLike>(
  quests: T[]
): { id: string; name: string; story: boolean }[] {
  const seen = new Set<string>();
  const out: { id: string; name: string; story: boolean }[] = [];
  for (const q of quests) {
    const id = questArrowId(q);
    if (!id || seen.has(id)) continue;
    seen.add(id);
    out.push({ id, name: q.name, story: Boolean(q.story) });
  }
  return out;
}

export function activeArrowFocusSet<T extends { task?: string; name: string }>(
  quests: T[],
  savedIds: readonly string[]
): Set<string> {
  if (!savedIds.length || !quests.length) return new Set();
  const available = new Set(quests.map(questArrowId));
  const out = new Set<string>();
  for (const id of savedIds) {
    if (available.has(id)) out.add(id);
  }
  return out;
}

export function filterQuestsForArrows<T extends { task?: string; name: string }>(
  quests: T[],
  focusedIds: ReadonlySet<string>
): T[] {
  if (!focusedIds.size) return quests;
  const matched = quests.filter((q) => focusedIds.has(questArrowId(q)));
  return matched.length > 0 ? matched : quests;
}

export function toggleArrowFocusList(ids: readonly string[], questId: string): string[] {
  if (!questId) return [...ids];
  return ids.includes(questId) ? ids.filter((id) => id !== questId) : [...ids, questId];
}

export function loadArrowFocusMap(storage: Pick<Storage, "getItem">): Record<string, string[]> {
  try {
    const parsed = JSON.parse(storage.getItem(ARROW_FOCUS_KEY) ?? "{}");
    if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) return {};
    const out: Record<string, string[]> = {};
    for (const [k, v] of Object.entries(parsed)) {
      if (Array.isArray(v)) {
        const clean = v.filter((x): x is string => typeof x === "string" && x.length > 0);
        if (clean.length) out[k] = clean;
      }
    }
    return out;
  } catch {
    return {};
  }
}

export function saveArrowFocusMap(
  storage: Pick<Storage, "setItem">,
  data: Record<string, string[]>
): void {
  try {
    storage.setItem(ARROW_FOCUS_KEY, JSON.stringify(data));
  } catch {}
}
