import { rustUi } from "./WasmPanel.js";

export const PMC_THREAT_MAX_WINDOW_SEC = 75;
export function computePmcThreats({ me, pmcSpawns, ownAnchor, elapsedSec, maxWindowSec = PMC_THREAT_MAX_WINDOW_SEC, sprintMps = 6.8, ownSpawnRadiusM = 35, maxEnemyDistM = 450, topN = 3 }) {
    return rustUi().compute_pmc_threats({ me, pmcSpawns, ownAnchor, elapsedSec, maxWindowSec, sprintMps, ownSpawnRadiusM, maxEnemyDistM, topN });
}
