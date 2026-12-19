import { effect as viewEffect, reference as viewRef } from "./view.js";
import { element } from "./view.js";
import { ENGINE_API } from "./engine.js";
import { panelStrings, rustUi, WasmPanel } from "./WasmPanel.js";

export const MAP_SHARE_KEY = "tarkov.mapShare.on";
export const MAP_SHARE_ASKED_KEY = "tarkov.mapShare.asked";
export const loadMapShareOn = () => rustUi().map_share_enabled();
export const loadMapShareAsked = () => rustUi().map_share_asked();
export const fetchMapShareClosed = () => rustUi().map_share_closed();
export function useMapShareAuto(on, onClosed) {
    const callback = viewRef(onClosed);
    callback.current = onClosed;
    viewEffect(() => {
        if (!on) return;
        const session = rustUi().start_map_share(() => ENGINE_API, (closed, first) => callback.current?.(closed, first));
        return () => session.free();
    }, [on]);
}
export function MapShareSettings({ t, on, closed, onToggle }) {
    return element(WasmPanel, { name: "map-share", data: { t: panelStrings(t, ["mapShare"]), on, closed }, onAction: onToggle });
}
