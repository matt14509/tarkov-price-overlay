import { rustUi } from "./WasmPanel.js";

export const cmpVersion = (a, b) => rustUi().compare_version(a, b);
