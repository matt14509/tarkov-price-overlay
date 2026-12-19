import { rustUi } from "./WasmPanel.js";

export const CARD_FONT_MIN = 12;
export const CARD_FONT_MAX = 24;
export const CARD_FONT_DEFAULT = 15;
export const CARD_FONT_LEGACY_DEFAULT = 13;
export const CARD_FONT_BUMP_KEY = "tarkov.cardFontBump.v1";
export function cardFontOptions() {
    const out = [];
    for (let s = CARD_FONT_MIN; s <= CARD_FONT_MAX; s += 1)
        out.push(s);
    return out;
}
export function resolveCardFontSize(stored, bumpedBefore) {
    return rustUi().resolve_card_font_size(typeof stored === "number" ? stored : undefined, bumpedBefore);
}
