import { rustUi } from "./WasmPanel.js";
export const diag = (event) => rustUi().diagnostic_add(event);
export const diagLines = () => rustUi().diagnostic_lines();
export const diagBlock = (head, room) => rustUi().diagnostic_block(head, Math.max(0, room));
