import { element } from "./view.js";
import { panelStrings, WasmPanel } from "./WasmPanel.js";
export function AlarmLine({ alarm, current, t, onSet, onDelete }) {
    const handle = (event) => {
        if (event.kind === "set")
            onSet(event.dir, event.price);
        else
            onDelete();
    };
    return element(WasmPanel, { name: "alarm-line", data: { alarm, current, t: panelStrings(t, ["alarm"], ["flea"]) }, onAction: handle });
}
export function AlarmList({ alarms, t, onDelete, onSet }) {
    const handle = (event) => {
        const alarm = alarms.find((entry) => entry.id === event.alarm?.id && entry.mode === event.alarm?.mode);
        if (!alarm)
            return;
        if (event.kind === "set")
            onSet(alarm, event.dir, event.price);
        else
            onDelete(alarm);
    };
    return element(WasmPanel, { name: "alarm-list", data: { alarms, t: panelStrings(t, ["alarm"]) }, onAction: handle });
}
