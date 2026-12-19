import { rustUi } from "./WasmPanel.js";

export const PMC_SPAWN_STYLE = { fill: "#ff477e", stroke: "#ffffff", inner: "#14060c" };
export function pmcSpawnRadius(mini) { return mini ? 4.4 : 5.8; }
export function clusterPmcSpawns(spawns, maxDistM = 14, maxDy = 3.5) {
    return rustUi().cluster_pmc_spawns(spawns, maxDistM, maxDy);
}
