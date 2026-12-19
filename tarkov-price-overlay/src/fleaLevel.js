import { rustUi } from "./WasmPanel.js";

export const PLAYER_LEVEL_KEY = "tarkov.playerLevel";
export const PLAYER_LEVEL_MIN = 1;
export const PLAYER_LEVEL_MAX = 79;
export function clampPlayerLevel(val) {
    return rustUi().clamp_player_level(val);
}
export const parsePlayerLevelInput = (raw) => rustUi().parse_player_level(raw) ?? null;
export const loadPlayerLevel = (storage) => rustUi().load_player_level(storage) ?? null;
export const savePlayerLevel = (storage, level) => rustUi().save_player_level(storage, level ?? null);
export function isFleaUnlocked(playerLevel, itemFleaLevel) {
    return rustUi().is_flea_unlocked(playerLevel, itemFleaLevel) ?? null;
}
