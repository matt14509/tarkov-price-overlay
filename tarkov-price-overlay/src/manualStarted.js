import { ENGINE_API } from "./engine.js";
import { stat } from "./statBus.js";
import { rustUi } from "./WasmPanel.js";

export const MANUAL_STARTED_KEY = "tarkov.manualQuestStarted";
const EVT = "tarkov-manual-started";
export const questModeKey = (mode) => rustUi().quest_mode_key(mode);
export const loadManualStarted = () => rustUi().load_manual_started();
export const toggleManualStarted = (mode, id) => stat(rustUi().toggle_manual_started(mode, id) ? "qsm" : "qsu");
export const pruneManualStarted = (resolved) => rustUi().prune_manual_started(resolved);
export const clearManualStarted = (mode) => rustUi().clear_manual_started(mode);
export const syncManualStarted = () => rustUi().sync_manual_started(() => ENGINE_API);

export function onManualStartedChange(fn) {
    const h = (e) => {
        if (e instanceof StorageEvent && e.key !== MANUAL_STARTED_KEY) return;
        fn();
    };
    window.addEventListener("storage", h);
    window.addEventListener(EVT, h);
    return () => {
        window.removeEventListener("storage", h);
        window.removeEventListener(EVT, h);
    };
}
