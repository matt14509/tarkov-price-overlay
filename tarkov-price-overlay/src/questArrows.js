import { rustUi } from "./WasmPanel.js";

export function computeQuestArrows({ me, quests, toScreen, baseRadius, minScreenDist = baseRadius + 4 }) {
    const projected = quests.map((quest) => ({ ...quest, screen: toScreen(quest.x, quest.z) }));
    return rustUi().compute_quest_arrows([me.x, me.y, me.z], toScreen(me.x, me.z), projected, baseRadius, minScreenDist);
}
