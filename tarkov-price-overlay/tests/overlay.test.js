import { assert, test } from "./harness.js";
import { element, mount } from "../src/view.js";
import { rustUi } from "../src/WasmPanel.js";

const wait = (ms = 0) => new Promise((resolve) => setTimeout(resolve, ms));

test("side-by-side settings fill the card even with a saved compact height", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    try {
        const shadow = host.attachShadow({ mode: "open" });
        shadow.innerHTML = '<div class="overlay wide"><div class="card" style="height: 900px; max-height: none; width: 360px"><div style="height:40px"></div><div class="settings" style="height:304px"><div style="min-height:1800px"></div></div></div></div>';
        const css = document.createElement("link");
        css.rel = "stylesheet";
        css.href = new URL("../src/App.css", import.meta.url).href;
        await new Promise((resolve, reject) => {
            css.onload = resolve;
            css.onerror = () => reject(new Error("Cannot load App.css"));
            shadow.append(css);
        });
        const panel = shadow.querySelector(".settings");
        assert.ok(panel.offsetHeight > 800);
        assert.ok(panel.scrollHeight > panel.clientHeight);
        shadow.querySelector(".overlay").classList.remove("wide");
        assert.equal(panel.offsetHeight, 304);
    } finally {
        host.remove();
    }
});

async function until(get, message) {
    for (let i = 0; i < 80; i++) {
        const found = get();
        if (found) return found;
        await wait(25);
    }
    throw new Error(message);
}

test("overlay startup, settings, OCR result, history, radar and minimap use Rust panels with browser events", async () => {
    const root = document.createElement("div");
    document.body.append(root);
    const originalFetch = window.fetch;
    const originalConsoleError = console.error;
    const errors = [];
    const onError = (event) => errors.push(event.error ?? event.reason ?? event.message);
    window.addEventListener("error", onError);
    window.addEventListener("unhandledrejection", onError);
    console.error = (...args) => { errors.push(args.join(" ")); originalConsoleError(...args); };

    const monitor = { position: { x: 0, y: 0 }, size: { width: 1920, height: 1080 }, scaleFactor: 1 };
    monitor.workArea = { position: monitor.position, size: monitor.size };
    const listeners = new Map();
    const listen = async (name, fn) => {
        const group = listeners.get(name) ?? new Set();
        group.add(fn);
        listeners.set(name, group);
        return () => group.delete(fn);
    };
    const emit = async (name, payload) => {
        for (const fn of listeners.get(name) ?? []) fn({ payload });
    };
    const noop = async () => {};
    let deskPosition = { x: 0, y: 0 };
    let deskSize = { width: 800, height: 600 };
    const desktopWindow = {
        listen, emit, onFocusChanged: async () => () => {}, onMoved: async () => () => {},
        onResized: async () => () => {}, onScaleChanged: async () => () => {},
        outerPosition: async () => deskPosition, outerSize: async () => deskSize,
        innerSize: async () => ({ width: innerWidth, height: innerHeight }),
        scaleFactor: async () => 1, setSize: async (size) => { deskSize = size; }, setResizable: noop,
        setPosition: async (position) => { deskPosition = position; }, show: noop, hide: noop, setFocus: noop,
        isVisible: async () => true, isMinimized: async () => false, isMaximized: async () => false, startDragging: noop,
    };
    class Position { constructor(x, y) { this.x = x; this.y = y; } }
    class Size { constructor(width, height) { this.width = width; this.height = height; } }
    const fleaGapCalls = [];
    const releaseSwitches = [];
    let followPriceMode = false;
    let liveQuestMode = "pvp-season";
    window.__TAURI__ = {
        app: { getVersion: async () => "1.4.2" },
        core: { invoke: async (name, args) => {
            if (name === "set_flea_price_gap") fleaGapCalls.push(args.percent);
            if (name === "fork_release_switch") releaseSwitches.push(args.tag);
            return ({
            engine_port: 8765, get_foreground_kind: "other", get_cursor_position: { x: 500, y: 500, left: false, mods: 0 },
            resolve_install_id: "test-install", build_proof: "", sidecar_missing_state: false,
            sidecar_blocked_state: false, sidecar_port_busy_state: false, take_unclean_exit: false,
            fork_release_list: { current: "dev-35.1", releases: [{ tag: "dev-34.1", version: "1.4.2", relation: "rollback" }] },
            })[name];
        } },
        event: { listen, emit, emitTo: async (_window, name, payload) => emit(name, payload) },
        window: { getCurrentWindow: () => desktopWindow, primaryMonitor: async () => monitor,
            currentMonitor: async () => monitor, availableMonitors: async () => [monitor],
            PhysicalPosition: Position, PhysicalSize: Size, LogicalSize: Size, Window: { getByLabel: async () => null } },
        opener: { openUrl: noop }, dialog: { open: async () => null, ask: async () => false },
        notification: { isPermissionGranted: async () => false, requestPermission: async () => "denied", sendNotification: noop },
    };

    // Keep the browser test independent of external services and user data.
    window.fetch = async (request, options) => {
        const url = new URL(typeof request === "string" ? request : request.url ?? String(request), document.baseURI);
        if (url.protocol === "file:") return originalFetch(request, options);
        const responses = {
            "/health": { ok: true }, "/catalog/active": { ok: true }, "/diag/env": { is_admin: true },
            "/diag/setup": {}, "/radar/auto_shot": { enabled: false, in_game: false, count: 0 },
            "/radar/folder": { folder: null, source: "auto", prune_keep: null },
            "/radar": { quest_mode_source: "log", quest_mode: liveQuestMode, map: null, maps: [{ id: "customs", name: "Customs" }], raid: { state: "idle" }, targets: [], folder: null },
            "/radar/keyspawns": { item_id: "test-item", map: { id: "customs", name: "Customs" }, spawns: [{ p: [1, 0, 2], floor: null }], others: [], total: 1, reason: null, short: "Test" },
            "/hideout/stations": [],
            "/quests/repeatable": { tasks: [], candidates: [], maps: [{ id: "customs", name: "Customs" }] },
            "/progress": { quests: [], hideout: {} }, "/backup/pending": {},
            "/lookup": { raw_text: "Test item", item_id: "test-item", item_name: "Test item", short_name: "Test",
                width: 2, height: 1, weight: 0.5, icon: null, wiki: null, base_price: 30000,
                flea_price: 70000, flea_last_low: 80000, flea_low_24h: 60000, flea_high_24h: 90000,
                flea_last_offer_count: 12, flea_min_level: 15, flea_change_48h_pct: 1, trader_price: 50000,
                sell_for: [{ name: "Trader", price: 50000 }], barters_for: [], barters_using: [], buy_for: [],
                used_in_tasks: [], repeatable_tasks_by_mode: { pvp: [{ name: "Deliver the sample", count: 2, fir: true, task_status: "started" }] },
                ...(followPriceMode ? { mode_followed_from: "regular", live_game_mode: "pve" } : {}),
                crafts_for: [], crafts_using: [], needed_for_hideout: [], caliber: null, caliber_display: null,
                matched_from: "Test item", mon: [1920, 1080] },
        };
        return new Response(JSON.stringify(responses[url.pathname] ?? {}), { headers: { "Content-Type": "application/json" } });
    };
    localStorage.setItem("tarkov.captureRegion", JSON.stringify({ lang: "en" }));
    localStorage.setItem("tarkov.statsNoticeShown", "true");
    localStorage.setItem("tarkov.soundOn", "false");
    let unmount;
    try {
        const { initializeFrontend } = await import("../src/engine.js");
        assert.equal(await initializeFrontend(), false);
        const { default: App } = await import("../src/App.js");
        unmount = mount(root, element(App));
        const gear = await until(() => root.querySelector(".settings-gear"), "Rust header did not mount");
        gear.click();
        const input = await until(() => root.querySelector("#player-level-input"), "Settings did not open");
        await until(() => root.querySelector('option[value="follow"]')?.textContent.includes("Season"), "Seasonal session did not select seasonal quests in the menu");
        liveQuestMode = "regular";
        await until(() => root.querySelector('option[value="follow"]')?.textContent.includes("PVP"), "Returning to regular PvP did not change quest mode");
        input.value = "34";
        input.dispatchEvent(new Event("input", { bubbles: true }));
        await until(() => localStorage.getItem("tarkov.playerLevel") === "34", "Player level was not saved");
        const gap = await until(() => root.querySelector("#flea-price-gap"), "Flea price gap setting did not render");
        assert.equal(gap.value, "20");
        assert.ok(fleaGapCalls.includes(20));
        gap.value = "35";
        gap.dispatchEvent(new Event("input", { bubbles: true }));
        await until(() => localStorage.getItem("tarkov.fleaPriceGap") === "35" && fleaGapCalls.includes(35), "Flea price gap was not applied");
        root.querySelector(".repeatable-tasks > button").click();
        await until(() => root.querySelector(".repeatable-tasks select option[value='customs']"), "Repeatable task map selector did not load");
        root.querySelector(".fork-updates > button").click();
        const rollback = await until(() => [...root.querySelectorAll(".fork-updates button")].find((button) => button.textContent === "Roll back"), "Rollback build did not load");
        rollback.click();
        await until(() => root.querySelector(".fork-updates .reset-btn"), "Rollback confirmation did not render");
        assert.equal(releaseSwitches.length, 0);
        root.querySelector(".fork-updates .settings-row:last-child button:last-child").click();
        gear.click();
        await until(() => !root.querySelector(".settings"), "Settings did not close");
        await emit("hotkey-lookup", { x: 500, y: 500 });
        await until(() => root.textContent.includes("Test item"), "The OCR result did not render").catch((error) => {
            throw new Error([error.message, ...errors.map(String), root.textContent.slice(0, 240)].join("\n"));
        });
        await until(() => root.querySelector('[data-panel="prices"]')?.textContent.includes("80"), "Latest flea price did not render");
        await until(() => root.querySelector(".quest-warning")?.textContent.includes("Deliver the sample"), "Repeatable item requirement did not render");
        const pin = await until(() => [...root.querySelectorAll(".key-spawns button")].find((button) => button.textContent === "Pin key spots"), "Key spawn pin did not render");
        pin.click();
        await until(() => JSON.parse(localStorage.getItem("tarkov.keySpawns.pinned") || "[]").some((entry) => entry.id === "test-item"), "Key spawn pin was not saved");
        followPriceMode = true;
        await wait(200);
        await emit("hotkey-lookup", { x: 540, y: 500 });
        const undo = await until(() => root.querySelector('[data-hint="auto-mode"] button'), "PVE price mode did not follow the live mode");
        undo.click();
        await until(() => root.querySelector('[data-hint="auto-mode"]')?.textContent.includes("automatic switching is now off"), "Undo did not explain that automatic switching was disabled");
        assert.equal(localStorage.getItem("tarkov.autoGameMode"), "false");
        followPriceMode = false;
        root.querySelector('[data-tour="hist"]').click();
        await until(() => root.querySelector('[data-panel="history"] .history-row[title="Test item"]'), "History did not show the lookup");
        root.querySelector('[data-tour="map"]').click();
        await until(() => root.querySelector('[data-panel="map-picker"]')?.textContent.includes("Customs"), "Radar map selector did not render");
        unmount();
        unmount = undefined;
        const { MiniWindow, detachedMapBounds } = await import("../src/MiniWindow.js");
        unmount = mount(root, element(MiniWindow));
        await emit("mini-data", { data: null, lang: "en", showScav: true, snap: false, fontSize: 15, opacity: 100, bgOpacity: 85 });
        await until(() => root.querySelector('[data-panel="mini-controls"]'), "Minimap controls did not mount");
        await emit("mini-data", { data: null, lang: "en", full: true, snap: false, fontSize: 15, opacity: 100, bgOpacity: 85 });
        const fill = await until(() => root.querySelector('.detached-map-bar button'), "Detached map controls did not mount");
        deskPosition = { x: 130, y: 160 };
        deskSize = { width: 690, height: 640 };
        fill.click();
        await until(() => detachedMapBounds([monitor])?.w === 1920, "Filling the work area did not save window bounds");
        assert.deepEqual(detachedMapBounds([monitor]), { x: 0, y: 0, w: 1920, h: 1080 });
        unmount();
        unmount = mount(root, element(MiniWindow));
        await emit("mini-data", { data: null, lang: "en", full: true, snap: false, fontSize: 15, opacity: 100, bgOpacity: 85 });
        const restore = await until(() => root.querySelector(".detached-map-bar button"), "Detached map did not reopen");
        restore.click();
        await until(() => detachedMapBounds([monitor])?.w === 690, "Reopened map did not restore its pre-fill bounds");
        assert.deepEqual(detachedMapBounds([monitor]), { x: 130, y: 160, w: 690, h: 640 });
        assert.equal(detachedMapBounds([monitor], { x: -6000, y: 0, w: 690, h: 640 }), null);
        const ui = rustUi();
        ui.telemetry_set_enabled(true);
        ui.telemetry_report("regression_test", "local-only");
        const queue = JSON.parse(localStorage.getItem("tarkov.stats.queue"));
        assert.ok(queue.some((event) => event.event_type === "regression_test"));
        ui.telemetry_set_enabled(false);
        ui.telemetry_report("consent_disabled");
        assert.ok(!JSON.parse(localStorage.getItem("tarkov.stats.queue")).some((event) => event.event_type === "consent_disabled"));
        ui.telemetry_persist();
        const before = JSON.parse(localStorage.getItem("tarkov.stats.daily"));
        const setItem = Storage.prototype.setItem;
        let dailyWrites = 0;
        Storage.prototype.setItem = function (key, value) {
            if (key === "tarkov.stats.daily") dailyWrites++;
            return setItem.call(this, key, value);
        };
        try {
            ui.telemetry_lookup({ match_kind: "c", price_source: "disk", price_age_sec: 1, catalog_ready: true });
            ui.telemetry_count("regression_count", 2);
            ui.telemetry_latency(123);
            assert.equal(dailyWrites, 0);
            await wait();
            assert.equal(dailyWrites, 1);
            const daily = JSON.parse(localStorage.getItem("tarkov.stats.daily"));
            assert.equal(daily.c.mqc, (before.c.mqc ?? 0) + 1);
            assert.equal(daily.c.pdk, (before.c.pdk ?? 0) + 1);
            assert.equal(daily.c.regression_count, 2);
            assert.equal(daily.lat.at(-1), 123);
            ui.telemetry_count("regression_count", 1);
            ui.telemetry_persist();
            assert.equal(JSON.parse(localStorage.getItem("tarkov.stats.daily")).c.regression_count, 3);
        } finally { Storage.prototype.setItem = setItem; }
        await wait(50);
        assert.equal(errors.length, 0, errors.map(String).join("\n"));
    } finally {
        unmount?.();
        root.remove();
        localStorage.clear();
        window.fetch = originalFetch;
        console.error = originalConsoleError;
        window.removeEventListener("error", onError);
        window.removeEventListener("unhandledrejection", onError);
    }
});
