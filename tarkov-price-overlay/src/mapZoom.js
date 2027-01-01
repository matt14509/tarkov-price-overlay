export function defaultMapZoom(doc) {
    const [a, b] = doc?.img?.bounds ?? [];
    const imageSpan = a && b && Math.max(Math.abs(a[0] - b[0]), Math.abs(a[1] - b[1]));
    const bounds = doc?.bounds;
    const featureSpan = bounds && Math.max(bounds.maxx - bounds.minx, bounds.maxz - bounds.minz);
    const extent = [imageSpan, featureSpan].find((span) => Number.isFinite(span) && span > 0) ?? 1400;
    return {
        playerSpan: Math.max(100, Math.min(265, Math.round(85 + extent * 0.135))),
        overviewScale: 1.07 + 0.14 * Math.max(0, 1 - extent / 1200),
    };
}
