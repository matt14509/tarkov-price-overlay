import { rustUi } from "./WasmPanel.js";

export const PMC_THREAT_MAX_WINDOW_SEC = 75;
export const PMC_SPAWN_CAPTURE_WINDOW_SEC = 6;

export function computePmcThreats({ me, pmcSpawns, ownAnchor, elapsedSec }) {
    return rustUi().compute_pmc_threats({
        me, pmcSpawns, ownAnchor, elapsedSec, maxWindowSec: PMC_THREAT_MAX_WINDOW_SEC,
        sprintMps: 6.8, maxEnemyDistM: 300,
    });
}
