import { rustUi } from "./WasmPanel.js";

export const HOLD_START = { over: false, left: false, pressOnCard: false };
export function holdStep(s, hit, leftDown) {
    return rustUi().hold_step(s, hit, leftDown);
}
