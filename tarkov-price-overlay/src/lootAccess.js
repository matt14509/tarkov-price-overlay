import { rustUi } from "./WasmPanel.js";
export const RICH_LOOT_KEYS = {
    "shturmans-stash": { id: "5d08d21286f774736e7c94c3", label: "radarLootShturmanKey" },
};
export const nearbyLootDoors = (loot, locks, floorOf) => rustUi().nearby_loot_doors(loot, locks, floorOf);
