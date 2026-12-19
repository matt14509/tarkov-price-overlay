import { rustUi } from "./WasmPanel.js";

export function effectiveFaction(setting, detected) {
    return rustUi().effective_faction(setting, detected) ?? null;
}
export function filterFactionQuests(rows, faction) {
    return rustUi().faction_quest_indices(rows, faction || null).map(([index, tag]) => tag ? { ...rows[index], factionTag: tag } : rows[index]);
}
