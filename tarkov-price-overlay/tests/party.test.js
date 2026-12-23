import { assert, test } from "./harness.js";
import { rustUi } from "../src/WasmPanel.js";

test("the Rust party client preserves room, members, aliases and position sharing", () => {
    const originalSocket = window.WebSocket;
    const sockets = [];
    class Socket {
        static OPEN = 1;
        constructor(url) { this.url = url; this.readyState = 0; this.sent = []; sockets.push(this); }
        open() { this.readyState = 1; this.onopen?.(new Event("open")); }
        receive(value) { this.onmessage?.(new MessageEvent("message", { data: JSON.stringify(value) })); }
        send(value) { this.sent.push(JSON.parse(value)); }
        close() { this.readyState = 3; this.onclose?.(new Event("close")); }
    }
    window.WebSocket = Socket;
    const counts = [];
    let snapshot;
    let hello = 0;
    let session;
    try {
        session = rustUi().party_start((value) => { snapshot = value; }, (key) => counts.push(key), () => hello++, () => "&test=1", false);
        assert.equal(snapshot.status, "off");
        session.set_name("Test Player");
        assert.equal(snapshot.name, "Test Player");
        assert.equal(session.join("invalid"), false);
        assert.equal(session.join("abc234"), true);
        assert.equal(snapshot.code, "ABC234");
        const ws = sockets[0];
        assert.ok(ws.url.includes("/room/ABC234?name=Test%20Player"));
        ws.open();
        ws.receive({ t: "hello", you: { mid: "mine", color: "#fff" }, members: [{ mid: "friend", name: "Friend", color: "#abc" }] });
        assert.equal(snapshot.status, "on");
        assert.equal(hello, 1);
        session.set_alias("friend", "Alias");
        assert.equal(snapshot.friends[0].name, "Alias");
        ws.receive({ t: "pos", mid: "friend", name: "Friend", color: "#abc", map: "customs", x: 10, z: 20, yaw: 0.1, at: 100 });
        assert.equal(snapshot.friends[0].map, "customs");
        assert.equal(snapshot.friends[0].x, 10);
        assert.equal(session.send_pos("customs", 12.34, 56.78, 0.25, 1000), true);
        assert.equal(ws.sent[0].t, "pos");
        assert.equal(ws.sent[0].x, 12.34);
        assert.deepEqual(counts, ["pj", "pr", "ps"]);
        const questId = "0123456789abcdef01234567";
        session.set_share_quests(true);
        session.set_my_quests({ m: "regular", s: [questId, questId, "invalid"] });
        assert.deepEqual(ws.sent.find((frame) => frame.t === "q"), { t: "q", m: "regular", s: [questId] });
        ws.receive({ t: "q", mid: "friend", m: "regular", s: [questId] });
        assert.deepEqual(snapshot.friendQuests.friend, { m: "regular", s: [questId] });
        ws.receive({ t: "leave", mid: "friend" });
        assert.deepEqual(snapshot.friendQuests, {});
        session.set_share(false);
        assert.equal(session.send_pos("customs", 1, 2, 0, 1000), false);
        session.set_remote_off(true);
        assert.equal(snapshot.status, "paused");
        assert.equal(snapshot.pauseWhy, "server");
        session.leave();
        assert.equal(snapshot.code, null);
        assert.equal(snapshot.status, "off");
    } finally {
        session?.free();
        window.WebSocket = originalSocket;
        for (const key of ["name", "share", "shareQ", "mid", "joinedAt", "code", "alias"]) localStorage.removeItem(`tarkov.party.${key}`);
    }
});
