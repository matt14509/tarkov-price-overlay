import { rustUi } from "./WasmPanel.js";

export const BACKUP_KEYS = rustUi().backup_keys();
export const BACKUP_MAX_BYTES = 200 * 1024;
export const readBackupData = (store) => rustUi().backup_read(store);
export const applyBackupData = (store, data) => rustUi().backup_apply(store, data);
export const restorableCount = (data) => rustUi().backup_restorable_count(data);
export const planProgress = (backup, own, manualDone) => rustUi().backup_plan_progress(backup, own, manualDone);
