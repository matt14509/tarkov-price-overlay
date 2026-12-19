// Tauri exposes its own browser API, including the registered native plugins.
// It is injected by the Rust desktop host before the entry module is loaded.
const api = globalThis.__TAURI__;

export const invoke = (...args) => api.core.invoke(...args);
export const listen = (...args) => api.event.listen(...args);
export const emit = (...args) => api.event.emit(...args);
export const emitTo = (...args) => api.event.emitTo(...args);
export const getAppVersion = () => api.app.getVersion();

export const getCurrentWindow = () => api.window.getCurrentWindow();
export const primaryMonitor = () => api.window.primaryMonitor();
export const currentMonitor = () => api.window.currentMonitor();
export const availableMonitors = () => api.window.availableMonitors();
export const PhysicalPosition = api?.window.PhysicalPosition;
export const PhysicalSize = api?.window.PhysicalSize;
export const LogicalSize = api?.window.LogicalSize;
export const Window = api?.window.Window;

export const openUrl = (...args) => api.opener.openUrl(...args);
export const open = (...args) => api.dialog.open(...args);
export const ask = (...args) => api.dialog.ask(...args);
export const isPermissionGranted = () => api.notification.isPermissionGranted();
export const requestPermission = () => api.notification.requestPermission();
export const sendNotification = (...args) => api.notification.sendNotification(...args);
