import { rustUi } from "./WasmPanel.js";

export function sameAutoShot(a, b) {
    return rustUi().same_auto_shot(a, b);
}
