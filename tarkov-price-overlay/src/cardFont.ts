export const CARD_FONT_MIN = 12;
export const CARD_FONT_MAX = 24;
export const CARD_FONT_DEFAULT = 15;
export const CARD_FONT_LEGACY_DEFAULT = 13;
export const CARD_FONT_BUMP_KEY = "tarkov.cardFontBump.v1";

export function cardFontOptions(): number[] {
  const out: number[] = [];
  for (let s = CARD_FONT_MIN; s <= CARD_FONT_MAX; s += 1) out.push(s);
  return out;
}

export function resolveCardFontSize(
  stored: number | undefined,
  bumpedBefore: boolean
): { fontSize: number; migrated: boolean } {
  const raw = typeof stored === "number" && Number.isFinite(stored) ? stored : CARD_FONT_DEFAULT;
  if (!bumpedBefore) {
    const next = stored == null || raw === CARD_FONT_LEGACY_DEFAULT ? CARD_FONT_DEFAULT : raw;
    return {
      fontSize: Math.max(CARD_FONT_MIN, Math.min(CARD_FONT_MAX, next)),
      migrated: true,
    };
  }
  return {
    fontSize: Math.max(CARD_FONT_MIN, Math.min(CARD_FONT_MAX, raw)),
    migrated: false,
  };
}
