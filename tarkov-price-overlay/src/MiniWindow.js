import { element } from "./view.js";
// 나란히 보기와 함께 띄우는 미니맵 창(index.html?window=minimap, 11-12 피드백 #61-5 '게임 위엔 작은 미니맵, 옆 모니터엔 큰 지도를 같이')
// 지도 데이터는 본 창(App.js)이 받아 이벤트로 넘겨 준다 — 이 창은 사이드카를 따로 부르지 않고 그리기·끌기·크기만 한다.
// 클릭 투과는 본 창과 같은 방식(set_click_through, 활성화 없이 스타일 비트만) — 커서가 올라와 있을 때만 마우스를 받는다(#55).
import { effect as viewEffect, reference as viewRef, state as viewState } from "./view.js";
import { invoke } from "./desktop.js";
import { emitTo, listen } from "./desktop.js";
import { availableMonitors, currentMonitor, getCurrentWindow, LogicalSize, PhysicalPosition, PhysicalSize } from "./desktop.js";
import { RadarPanel, RADAR_MAP_ALPHA_KEY, RADAR_MINI_SIZE_KEY, loadMapAlpha, loadMiniSize } from "./Radar.js";
import { T } from "./i18n.js";
import { currentWebUi, loadWebUi } from "./WasmPanel.js";
export const MINI_LABEL = "minimap";
const DETACHED_MAP_KEY = "tarkov.radar.detachedBounds";

function readDetachedMap() {
    try { return JSON.parse(localStorage.getItem(DETACHED_MAP_KEY) || "null"); }
    catch { return null; }
}

export function detachedMapBounds(monitors, rect = readDetachedMap()?.window) {
    if (!rect || ![rect.x, rect.y, rect.w, rect.h].every(Number.isFinite) || rect.w < 160 || rect.h < 160) return null;
    const areas = monitors.map((monitor) => {
        const area = monitor.workArea ?? monitor;
        return { x: area.position.x, y: area.position.y, w: area.size.width, h: area.size.height };
    });
    const area = currentWebUi()?.wide_monitor_rect(rect, areas);
    if (!area) return null;
    const w = Math.min(rect.w, area.w);
    const h = Math.min(rect.h, area.h);
    return { x: Math.max(area.x, Math.min(rect.x, area.x + area.w - w)), y: Math.max(area.y, Math.min(rect.y, area.y + area.h - h)), w, h };
}

async function windowBounds(win) {
    const [position, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
    return { x: position.x, y: position.y, w: size.width, h: size.height };
}

async function setWindowBounds(win, { x, y, w, h }) {
    await win.setSize(new PhysicalSize(w, h));
    await win.setPosition(new PhysicalPosition(x, y));
}

export function MiniWindow() {
    const [p, setP] = viewState(null);
    const [peeked, setPeeked] = viewState(false);
    const [miniSize, setMiniSize] = viewState(loadMiniSize);
    const [mapAlpha, setMapAlpha] = viewState(loadMapAlpha);
    const [viewport, setViewport] = viewState(() => ({ width: innerWidth, height: innerHeight }));
    const [sideWant, setSideWant] = viewState(null);
    const savedBounds = viewRef(null);
    const changingBounds = viewRef(false);
    const session = viewRef(null);
    const snapRef = viewRef(true);
    snapRef.current = p?.snap ?? true;
    viewEffect(() => {
        const un = listen("mini-data", (e) => { setP(e.payload); setPeeked(Boolean(e.payload.peek)); });
        const unPeek = listen("mini-peek-state", (e) => setPeeked(Boolean(e.payload)));
        void emitTo("main", "mini-ready"); // 본 창이 지금 데이터를 다시 보낸다(창이 늦게 뜬 경우)
        return () => {
            un.then((f) => f());
            unPeek.then((f) => f());
        };
    }, []);
    // 창 크기 = 지도 크기(본 창 미니맵과 같은 정사각형)
    viewEffect(() => {
        if (!p) return;
        const win = getCurrentWindow();
        if (p?.full) {
            savedBounds.current = readDetachedMap()?.restore ?? null;
            let active = true;
            let timer;
            const scheduleSave = () => {
                if (changingBounds.current) return;
                window.clearTimeout(timer);
                timer = window.setTimeout(() => void windowBounds(win).then((bounds) => {
                    if (active && !changingBounds.current && bounds.w >= 160 && bounds.h >= 160) {
                        localStorage.setItem(DETACHED_MAP_KEY, JSON.stringify({ window: bounds, restore: savedBounds.current }));
                    }
                }).catch(() => {}), 220);
            };
            const listeners = [win.onMoved(scheduleSave), win.onResized(scheduleSave)];
            return () => {
                active = false;
                window.clearTimeout(timer);
                listeners.forEach((listener) => listener.then((stop) => stop()).catch(() => {}));
            };
        } else {
            savedBounds.current = null;
            win.setResizable(false).then(() => win.setSize(new LogicalSize(miniSize, miniSize))).catch(() => { });
        }
    }, [p ? p.full === true : null, p?.full ? 0 : miniSize]);
    viewEffect(() => {
        const resize = () => setViewport({ width: innerWidth, height: innerHeight });
        window.addEventListener("resize", resize);
        return () => window.removeEventListener("resize", resize);
    }, []);
    const fillMonitor = async () => {
        if (changingBounds.current) return;
        changingBounds.current = true;
        const win = getCurrentWindow();
        try {
            const monitor = await currentMonitor();
            if (!monitor) return;
            const area = monitor.workArea ?? monitor;
            const before = await windowBounds(win);
            const restore = savedBounds.current && detachedMapBounds(await availableMonitors(), savedBounds.current);
            if (restore) {
                await setWindowBounds(win, restore);
                savedBounds.current = null;
            } else {
                await setWindowBounds(win, { x: area.position.x, y: area.position.y, w: area.size.width, h: area.size.height });
                savedBounds.current = before;
            }
            localStorage.setItem(DETACHED_MAP_KEY, JSON.stringify({ window: await windowBounds(win), restore: savedBounds.current }));
        } finally {
            changingBounds.current = false;
        }
    };
    viewEffect(() => {
        const win = getCurrentWindow();
        let active = true;
        let unlisten;
        void loadWebUi().then(async (wasm) => {
            if (!active)
                return;
            session.current = wasm.start_minimap_window({
                cursor: () => invoke("get_cursor_position"),
                bounds: async () => {
                    const [position, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
                    return { position, size };
                },
                monitors: availableMonitors,
                setPosition: ({ x, y }) => win.setPosition(new PhysicalPosition(x, y)),
                setClickThrough: (ignore) => invoke("set_click_through", { ignore, label: MINI_LABEL }),
                reportSnap: () => emitTo("main", "mini-snapped"),
            }, snapRef.current);
            const stop = await win.onMoved(() => session.current?.moved());
            if (active)
                unlisten = stop;
            else
                stop();
        }).catch((error) => console.error("Could not initialize the Rust minimap window", error));
        return () => {
            active = false;
            unlisten?.();
            session.current?.free();
            session.current = null;
        };
    }, []);
    viewEffect(() => {
        session.current?.set_snap(p?.snap ?? true);
    }, [p?.snap]);
    if (!p)
        return null;
    const t = T[p.lang];
    if (p.full) {
        const portrait = viewport.height > viewport.width * 1.05;
        const side = portrait ? currentWebUi()?.portrait_side_height(viewport.height, sideWant ?? undefined, 0) : 0;
        return element("div", { className: `detached-map${portrait ? " portrait" : ""}`, style: { "--card-fs": `${p.fontSize}px`, "--card-op": String(p.opacity / 100), "--card-bg-alpha": String(p.bgOpacity / 100), "--side-h": side ? `${side}px` : undefined } },
            element("div", { className: "detached-map-bar", "data-tauri-drag-region": "" },
                element("b", { "data-tauri-drag-region": "" }, t.radarPickMap),
                element("button", { type: "button", className: "radar-mini-btn", title: t.mapWindowFill, onClick: () => void fillMonitor().catch(console.error) }, "⤢"),
                element("button", { type: "button", className: "radar-mini-btn", title: t.mapWindowClose, onClick: () => void emitTo("main", "mini-close") }, "×")),
            element("div", { className: "detached-map-body" }, element(RadarPanel, { data: p.data, t, lang: p.lang, showScav: p.showScav, loading: p.loading, story: p.story ?? "",
                companionQuests: p.partyQuests, companionFriends: p.friends, keySpawnGroups: p.keySpawnGroups, keyPins: p.keyPins,
                onUnpinKey: (id) => emitTo("main", "mini-unpin-key", id),
                size: Math.max(160, viewport.height - 105 - (side ?? 0)), onSize: () => { }, fill: true, detached: true, onSideHeight: setSideWant,
                onToggleScav: (value) => emitTo("main", "mini-scav", value), onClose: () => emitTo("main", "mini-close"),
                onPickMap: (map) => emitTo("main", "mini-pick-map", map), onPickStory: (id) => emitTo("main", "mini-story", id),
                mapAlpha, onMapAlpha: setMapAlpha, textScale: p.textScale, onTextScale: (value) => emitTo("main", "mini-text-scale", value),
                onReference: (entry) => {
                    if (entry?.kind === "quest") void emitTo("main", "mini-reference-quest", entry.id);
                },
            })));
    }
    return (element("div", { className: "overlay pip" + (peeked ? " peeked" : "") },
        element("div", { className: "card card-mini", style: {
                "--card-fs": `${p.fontSize}px`,
                width: `${miniSize}px`,
                ["--card-op"]: String(p.opacity / 100),
                ["--card-bg-alpha"]: String(p.bgOpacity / 100),
            } },
            element(RadarPanel, { data: p.data, companionQuests: p.partyQuests, companionFriends: p.friends, keySpawnGroups: p.keySpawnGroups, loading: p.loading, t: t, lang: p.lang, showScav: p.showScav, onToggleScav: () => { }, onPickMap: (map) => emitTo("main", "mini-pick-map", map), onClose: () => { }, story: "", onPickStory: () => { }, size: miniSize, onSize: () => { }, mini: true, miniSize: miniSize, onMiniSize: (px) => {
                    setMiniSize(px);
                    try {
                        localStorage.setItem(RADAR_MINI_SIZE_KEY, String(px));
                    }
                    catch { }
                }, mapAlpha: mapAlpha, onMapAlpha: (v) => {
                    setMapAlpha(v);
                    try {
                        localStorage.setItem(RADAR_MAP_ALPHA_KEY, String(v));
                    }
                    catch { }
                }, dragRegion: true, onMiniClose: () => void emitTo("main", "mini-close"), onReference: (entry) => {
                    if (entry && entry !== "raid" && entry.kind === "quest") {
                        void emitTo("main", "mini-reference-quest", entry.id).catch(() => { });
                    }
                } }))));
}
