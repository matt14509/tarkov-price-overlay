import { rustUi } from "./WasmPanel.js";
export const remapDone = (oldStops, newStops, done) => new Set(rustUi().remap_route_done(oldStops, newStops, [...done]));
