// The webview can scale CSS pixels differently from the monitor's DPI.
export function cssPixelScale(innerPhysicalWidth, innerCssWidth, monitorScale) {
    const fallback = monitorScale > 0 ? monitorScale : 1;
    if (!(innerPhysicalWidth > 0) || !(innerCssWidth > 0)) return fallback;
    const actual = innerPhysicalWidth / innerCssWidth;
    if (!(actual >= 0.5 && actual <= 8)) return fallback;
    return Math.abs(actual - fallback) / fallback <= 0.01 ? fallback : actual;
}
