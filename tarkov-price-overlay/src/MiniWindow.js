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
import { loadWebUi } from "./WasmPanel.js";
export const MINI_LABEL = "minimap";
export function MiniWindow() {
    const [p, setP] = viewState(null);
    const [peeked, setPeeked] = viewState(false);
    const [miniSize, setMiniSize] = viewState(loadMiniSize);
    const [mapAlpha, setMapAlpha] = viewState(loadMapAlpha);
    const [viewport, setViewport] = viewState(() => ({ width: innerWidth, height: innerHeight }));
    const savedBounds = viewRef(null);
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
        const win = getCurrentWindow();
        if (p?.full) {
            savedBounds.current = null;
            win.setResizable(true).then(() => win.setSize(new LogicalSize(760, 720))).catch(() => { });
        } else {
            savedBounds.current = null;
            win.setResizable(false).then(() => win.setSize(new LogicalSize(miniSize, miniSize))).catch(() => { });
        }
    }, [miniSize, p?.full]);
    viewEffect(() => {
        const resize = () => setViewport({ width: innerWidth, height: innerHeight });
        window.addEventListener("resize", resize);
        return () => window.removeEventListener("resize", resize);
    }, []);
    const fillMonitor = async () => {
        const win = getCurrentWindow();
        if (savedBounds.current) {
            const { position, size } = savedBounds.current;
            await win.setSize(new PhysicalSize(size.width, size.height));
            await win.setPosition(new PhysicalPosition(position.x, position.y));
            savedBounds.current = null;
            return;
        }
        const monitor = await currentMonitor();
        if (!monitor) return;
        const [position, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
        const area = monitor.workArea ?? monitor;
        await win.setPosition(new PhysicalPosition(area.position.x, area.position.y));
        await win.setSize(new PhysicalSize(area.size.width, area.size.height));
        savedBounds.current = { position, size };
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
        return element("div", { className: "detached-map", style: { "--card-fs": `${p.fontSize}px`, "--card-op": String(p.opacity / 100), "--card-bg-alpha": String(p.bgOpacity / 100) } },
            element("div", { className: "detached-map-bar", "data-tauri-drag-region": "" },
                element("b", { "data-tauri-drag-region": "" }, t.radarPickMap),
                element("button", { type: "button", className: "radar-mini-btn", title: t.mapWindowFill, onClick: () => void fillMonitor().catch(console.error) }, "⤢"),
                element("button", { type: "button", className: "radar-mini-btn", title: t.mapWindowClose, onClick: () => void emitTo("main", "mini-close") }, "×")),
            element(RadarPanel, { data: p.data, t, lang: p.lang, showScav: p.showScav, loading: false, story: "",
                companionQuests: p.partyQuests, keySpawnGroups: p.keySpawnGroups,
                size: Math.max(150, viewport.height - 105), width: Math.max(160, viewport.width - 18), onSize: () => { },
                onToggleScav: (value) => emitTo("main", "mini-scav", value), onClose: () => emitTo("main", "mini-close"),
                onPickMap: (map) => emitTo("main", "mini-pick-map", map), onPickStory: () => { },
                mapAlpha, onMapAlpha: setMapAlpha, onReference: (entry) => {
                    if (entry?.kind === "quest") void emitTo("main", "mini-reference-quest", entry.id);
                },
            }));
    }
    return (element("div", { className: "overlay pip" + (peeked ? " peeked" : "") },
        element("div", { className: "card card-mini", style: {
                "--card-fs": `${p.fontSize}px`,
                width: `${miniSize}px`,
                ["--card-op"]: String(p.opacity / 100),
                ["--card-bg-alpha"]: String(p.bgOpacity / 100),
            } },
            element(RadarPanel, { data: p.data, companionQuests: p.partyQuests, keySpawnGroups: p.keySpawnGroups, loading: false, t: t, lang: p.lang, showScav: p.showScav, onToggleScav: () => { }, onPickMap: (map) => emitTo("main", "mini-pick-map", map), onClose: () => { }, story: "", onPickStory: () => { }, size: miniSize, onSize: () => { }, mini: true, miniSize: miniSize, onMiniSize: (px) => {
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
