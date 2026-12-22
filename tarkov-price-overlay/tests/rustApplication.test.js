import { assert, readFile, test } from "./harness.js";
import { rustUi } from "../src/WasmPanel.js";

test("Honest Review migrates old manual quest IDs without duplicating progress", () => {
    const ui = rustUi();
    const startedKey = "tarkov.manualQuestStarted";
    const doneKey = "tarkov.manualQuestDone";
    const official = "6a764077161e4b45b101566e";
    const temporary = "ffffffff0000000000000416";
    try {
        localStorage.setItem(startedKey, JSON.stringify({ pvp: [temporary, "honest-review", official, "other"], pve: [temporary] }));
        localStorage.setItem(doneKey, JSON.stringify({ season: [temporary, official] }));
        assert.deepEqual(ui.load_manual_started(), { pvp: [official, "other"], pve: [official] });
        assert.deepEqual(JSON.parse(localStorage.getItem(startedKey)), { pvp: [official, "other"], pve: [official] });
        assert.deepEqual(ui.load_manual_done(), { season: [official] });
        assert.deepEqual(JSON.parse(localStorage.getItem(doneKey)), { season: [official] });
        assert.equal(ui.toggle_manual_started("pvp", temporary), false);
        assert.deepEqual(ui.load_manual_started().pvp, ["other"]);
        ui.prune_manual_started({ pve: [official] });
        assert.deepEqual(ui.load_manual_started().pve, []);
    } finally {
        localStorage.removeItem(startedKey);
        localStorage.removeItem(doneKey);
    }
});

test("Rust auto lookup waits for the cursor and retries a missed tooltip once", () => {
    const gate = new (rustUi().AutoLookupGate)(0);
    try {
        assert.equal(gate.should_peek(200, 300, false, 0, 0, 1000), false);
        assert.equal(gate.should_peek(200, 300, false, 250, 0, 1250), true);
        assert.equal(gate.peek_result(200, 300, 250, true), "already");
        assert.equal(gate.should_peek(200, 300, false, 500, 1400, 1500), false);
        assert.equal(gate.should_peek(200, 300, false, 750, 1400, 1800), true);
        gate.peek_result(200, 300, 750, true);
        assert.equal(gate.should_peek(200, 300, false, 1250, 1900, 2400), false);
        assert.equal(gate.should_peek(250, 300, false, 1500, 1900, 2500), false);
        assert.equal(gate.should_peek(250, 300, false, 1750, 1900, 2750), true);
    } finally { gate.free(); }
});

test("Rust lookup service owns request generations and preserves capture geometry", () => {
    const ui = rustUi();
    const first = ui.begin_lookup(10000);
    const second = ui.begin_lookup(10000);
    try {
        assert.equal(ui.lookup_is_current(first), false);
        assert.equal(ui.finish_lookup(first), false);
        assert.equal(ui.lookup_in_flight(), true);
        const region = { offsetX: 20, offsetY: 4, width: 140, height: 70, groundOffsetX: -20, groundOffsetY: 30, groundWidth: 180, groundHeight: 50, gameMode: "pve" };
        const body = ui.lookup_capture_body(region, 500, 400, "ru", false, true, second);
        assert.deepEqual(body, { x: 520, y: 404, width: 140, height: 70, lang: "ru", game_mode: "pve", mirror_x: 340, cursor_x: 500, cursor_y: 400, ground_x: 480, ground_y: 430, ground_width: 180, ground_height: 50, client_seq: second, shared: false, auto: true });
        assert.equal(ui.lookup_manual_body("Test", "item-id", "en", "regular", second).item_id, "item-id");
    } finally { assert.equal(ui.finish_lookup(second), true); }
    assert.equal(ui.lookup_in_flight(), false);
});

test("Rust route codes retain Unicode and support legacy plans, exits and hazards", () => {
    const ui = rustUi();
    const plan = { id: "old", name: "Маршрут", map: "customs", spawn: "east", stops: [{ name: "Первый", p: [0, 3, 0] }, { name: "Второй", p: [20, 3, 0] }] };
    const result = ui.route_from_code(ui.route_code(plan));
    assert.equal(result.name, plan.name);
    assert.deepEqual(result.stops, plan.stops);
    assert.equal(result.spawn, "east");
    assert.equal(ui.route_from_code("invalid"), null);
    const exit = ui.route_exit(plan, [{ name: "near", en: "X", p: [30, 0, 0] }, { name: "far", en: "Y", p: [100, 0, 0] }], ["X", "Y"], null);
    assert.equal(exit.name, "near");
    const warnings = ui.route_warnings(plan, exit, [{ type: "minefield", name: "Mines", outline: [[7, -4], [13, -4], [13, 4], [7, 4]] }], []);
    assert.deepEqual(warnings, [{ at: 0, kind: "mine", text: "Mines" }]);
    assert.deepEqual(ui.route_reached_indices(plan, 20, 0, [], 10), [1]);
});

test("Streets of Tarkov uses the corrected building-specific quest floor bounds", async () => {
    const data = JSON.parse(await readFile(new URL("../native-core/data/td_maps.json", import.meta.url)));
    const floors = new (rustUi().FloorResolver)(data.maps["streets-of-tarkov"].layers);
    try {
        assert.equal(floors.find(-72, 6, 60), "Second_Floor");
        assert.equal(floors.find(220, 11, 400), "Third_Floor");
        assert.equal(floors.find(210, -2, 410), "Underground_Level");
        assert.equal(floors.find(0, 7, 100), undefined);
    } finally { floors.free(); }
});

test("Rust party quest import rejects wrong rooms and stale snapshots", () => {
    const ui = rustUi();
    const snapshot = { code: "ABCDE2", status: "on", me: { mid: "self" }, friends: [{ mid: "friend", name: "Friend", color: "red" }] };
    const quest = { room: "ABCDE2", mid: "friend", map: "customs", mode: "regular", at: 10, goals: [{ name: "Task", p: [1, 2, 3] }] };
    assert.equal(ui.party_import_quests(snapshot, [], { ...quest, room: "OTHER2" }).status, "wrong_room");
    const accepted = ui.party_import_quests(snapshot, [], quest);
    assert.equal(accepted.status, "ok");
    assert.equal(accepted.entries[0].name, "Friend");
    assert.equal(ui.party_import_quests(snapshot, accepted.entries, quest).status, "older");
    assert.equal(ui.party_quests_for_map(accepted.entries, "customs", "regular").length, 1);
});

test("Rust radar polling ignores the initial screenshot and reports changes", async () => {
    const ui = rustUi();
    const fetch = window.fetch;
    let data = { raid: { state: "raid" }, shot: { id: "old", age: 1 }, my_exits: [] };
    window.fetch = async () => new Response(JSON.stringify(data));
    ui.radar_reset_shot();
    try {
        const first = await ui.poll_radar("http://127.0.0.1:8765/radar", () => null);
        assert.equal(first.events.newShot, false);
        ui.radar_finish_poll();
        data = { raid: { state: "out" }, shot: { id: "new", age: 2 }, loading: { ts: 12, map: "customs" }, my_exits: ["Exit"] };
        const next = await ui.poll_radar("http://127.0.0.1:8765/radar", () => ({ raid: { state: "raid" }, my_exits: [] }));
        assert.equal(next.events.newShot, true);
        assert.equal(next.events.newLoading, true);
        assert.equal(next.events.ended, true);
        assert.equal(next.events.newExits, true);
        assert.equal(next.events.raidChanged, true);
    } finally { ui.radar_finish_poll(); ui.radar_reset_shot(); window.fetch = fetch; }
});

test("Rust history replaces duplicate items and caps retained lookups", () => {
    const ui = rustUi();
    ui.clear_lookup_history();
    try {
        for (let i = 0; i < 17; i++) ui.add_lookup_history({ item_name: `Item ${i}`, raw_text: `raw ${i}` });
        assert.equal(ui.load_lookup_history().length, 15);
        const result = ui.add_lookup_history({ item_name: "Item 4", raw_text: "new" });
        assert.equal(result[0].raw_text, "new");
        assert.equal(result.filter((row) => row.result.item_name === "Item 4").length, 1);
    } finally { ui.clear_lookup_history(); }
});

test("Rust backup polling creates a snapshot and prepares a legacy restore", async () => {
    const ui = rustUi();
    const fetch = window.fetch;
    const requests = [];
    const backup = new (ui.BackupSession)();
    localStorage.setItem("tarkov.cardWidth", "350");
    localStorage.setItem("tarkov.installId", "4321abcd-1234-1234-1234-123456789012");
    window.fetch = async (url, options) => {
        const path = new URL(url).pathname;
        requests.push({ path, body: options?.body && JSON.parse(options.body) });
        if (path === "/backup/snapshot") return new Response(JSON.stringify({ pending: { app_version: "1.3.8", data: { "tarkov.cardWidth": "500" }, progress: { mode: "pve", completed: ["quest1"], hideout: { station: 2 } } } }));
        if (path === "/progress") return new Response(JSON.stringify({ completed: [] }));
        return new Response("{}");
    };
    try {
        const candidate = await backup.poll("http://127.0.0.1:8765", "1.3.8");
        assert.equal(requests[0].body.data["tarkov.cardWidth"], "350");
        assert.equal(candidate.nSet, 1);
        assert.deepEqual(candidate.plan.questsAdd, ["quest1"]);
        assert.equal(candidate.plan.hideout.station, 2);
        await ui.resolve_backup("http://127.0.0.1:8765", candidate, true, "Test restore");
        assert.equal(localStorage.getItem("tarkov.cardWidth"), "500");
        assert.deepEqual(JSON.parse(localStorage.getItem("tarkov.manualQuestDone")), { pve: ["quest1"] });
        assert.equal(ui.take_backup_summary(), "Test restore");
    } finally { backup.free(); window.fetch = fetch; localStorage.clear(); }
});

test("Rust opens authenticated developer replies and remembers acknowledged messages", async () => {
    const ui = rustUi();
    const id = "abcd1234-0000-0000-0000-abcdef123456";
    localStorage.setItem("tarkov.installId", id);
    const bytes = (value) => new TextEncoder().encode(value);
    const sha = async (value) => new Uint8Array(await crypto.subtle.digest("SHA-256", bytes(value)));
    const tag = Array.from((await sha(`reply-id:${id}`)).slice(0, 8), (byte) => byte.toString(16).padStart(2, "0")).join("");
    const key = await crypto.subtle.importKey("raw", await sha(`reply-key:${id}`), "AES-GCM", false, ["encrypt"]);
    const iv = new Uint8Array(12);
    const data = await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, bytes(JSON.stringify({ text: "Ответ", at: 12, msg: "Hello" })));
    const base64 = (value) => btoa(String.fromCharCode(...new Uint8Array(value)));
    const reply = { n: 10, t: tag, i: base64(iv), c: base64(data) };
    try {
        assert.deepEqual(await ui.open_dev_replies([reply]), [{ n: 10, text: "Ответ", at: 12, msg: "Hello" }]);
        ui.acknowledge_dev_reply(10);
        assert.deepEqual(await ui.open_dev_replies([reply]), []);
    } finally { localStorage.clear(); }
});

test("FloorResolver places containers accurately across Interchange, Customs, Shoreline, and Streets", async () => {
    const td = JSON.parse(await readFile(new URL("../native-core/data/td_maps.json", import.meta.url), "utf8"));
    const { FloorResolver } = rustUi();
    const interchange = new FloorResolver(td.maps.interchange.layers);
    const customs = new FloorResolver(td.maps.customs.layers);
    const shoreline = new FloorResolver(td.maps.shoreline.layers);
    const streets = new FloorResolver(td.maps["streets-of-tarkov"].layers);
    try {
        assert.equal(interchange.find(-210, 21.7, -360), undefined);
        assert.equal(interchange.find(-91, 27.3, 120), "First_Floor");
        assert.equal(interchange.find(-10, 36.8, -77), "Second_Floor");
        assert.equal(customs.find(59, 4.7, -65.4), "Second_Floor");
        assert.equal(customs.find(271, 13.0, -72.9), "Third_Floor");
        assert.equal(shoreline.find(-250, 0.0, -100), "Second_Floor");
        assert.equal(shoreline.find(-214.3, -1.0, -361.8), undefined);
        assert.equal(streets.find(-97.2, 8.6, -10.7), "Second_Floor");
        assert.equal(streets.find(-120.9, 10.7, -18.8), "Third_Floor");
    } finally {
        interchange.free();
        customs.free();
        shoreline.free();
        streets.free();
    }
});
