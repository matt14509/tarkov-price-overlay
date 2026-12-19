import { rustUi } from "./WasmPanel.js";

export const loadAlarms = () => rustUi().load_price_alarms();
export const saveAlarms = (list) => rustUi().save_price_alarms(list);
export const upsertAlarm = (list, alarm, current) => rustUi().upsert_price_alarm(list, alarm, current ?? null);
export const removeAlarm = (list, id, mode) => rustUi().remove_price_alarm(list, id, mode);
export const evaluate = (list, mode, prices, now) => rustUi().evaluate_price_alarms(list, mode, prices, now);
