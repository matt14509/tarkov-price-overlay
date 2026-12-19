import { element } from "./view.js";
import { panelStrings, WasmPanel } from "./WasmPanel.js";
const EXIT_LABELS = ["radarSwitch", "radarKey", "radarFlare", "radarItem", "radarPaid", "radarCoop", "radarNoBag", "radarClimb", "radarTime"];
export function RaidPrep({ t, plans, onPickPlan, showPlans = true, ...card }) {
    const strings = panelStrings(t, ["radarPrep", "radarPlan", "radarSide"], EXIT_LABELS);
    return element(WasmPanel, { name: "raid-prep", data: { ...card, t: strings, showPlans, plans: plans.map(({ id, name, spawn, stops }) => ({ id, name, spawn, stops: stops.length })) }, onAction: onPickPlan });
}
