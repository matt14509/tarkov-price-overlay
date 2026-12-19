import { rustUi } from "./WasmPanel.js";

// Capture-box scaling, correction, and lookup help are calculated in Rust.
export const SCAN_STREAK_N = 3;
export const SCAN_STREAK_USER = 5;
export function chooseHelpMode(everOk, sessionOk, failKinds, actions) {
    return rustUi().capture_help_mode(everOk, sessionOk, failKinds, actions);
}
export function captureScale(monitorWidth, monitorHeight) {
    return rustUi().capture_scale(monitorWidth, monitorHeight);
}
export function boxMismatch(boxHeight, monitorWidth, monitorHeight, baseHeight = 70) {
    return rustUi().capture_box_mismatch(boxHeight, monitorWidth, monitorHeight, baseHeight);
}
export function scaleGeo(base, scale) {
    return rustUi().capture_scale_geo(base, scale);
}
export function defaultScaleOf(geo, base) {
    return rustUi().capture_default_scale(geo, base) ?? null;
}
export function refitBox(geo, base, monW, monH) {
    return rustUi().capture_refit_box(geo, base, monW, monH);
}
export function resetGeo(geo, base, scale, part) {
    return { ...geo, ...rustUi().capture_reset_geo(geo, base, scale, part) };
}
export function nextScanStreak(prev, mon, hit) {
    return rustUi().capture_next_scan_streak(prev, mon, hit);
}
export function scanFitBox(geo, hits, need = SCAN_STREAK_N) {
    return rustUi().capture_scan_fit(geo, hits, need);
}
export function refitStreak(prev, monW, monH, mismatched) {
    return rustUi().capture_refit_streak(prev, monW, monH, mismatched);
}
