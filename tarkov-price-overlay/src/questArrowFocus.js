import { rustUi } from "./WasmPanel.js";

export const ARROW_FOCUS_KEY = "tarkov.radar.arrowFocusQuests";
export const questArrowId = (quest) => rustUi().quest_arrow_id(quest);
export const uniqueArrowQuests = (quests) => rustUi().unique_arrow_quests(quests);
export const activeArrowFocusSet = (quests, savedIds) => new Set(rustUi().active_arrow_ids(quests, savedIds));
export const filterQuestsForArrows = (quests, focusedIds) => {
    const indices = rustUi().arrow_filter_indices(quests, [...focusedIds]);
    return indices ? indices.map((index) => quests[index]) : quests;
};
export const toggleArrowFocusList = (ids, questId) => rustUi().toggle_arrow_ids(ids, questId);
export const loadArrowFocusMap = (storage) => rustUi().load_arrow_focus(storage);
export const saveArrowFocusMap = (storage, data) => rustUi().save_arrow_focus(storage, data);
