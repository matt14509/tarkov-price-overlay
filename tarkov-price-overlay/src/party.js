import { callback as viewCallback, effect as viewEffect, memo as viewMemo, reference as viewRef, state as viewState } from "./view.js";
import { partyIdentQuery } from "./buildIdent.js";
import { rustUi } from "./WasmPanel.js";

let remoteOff = false;
const remoteSubscribers = new Set();

export function setPartyRemoteOff(off) {
    if (off === remoteOff) return;
    remoteOff = off;
    for (const subscriber of remoteSubscribers) subscriber(off);
}

export function partyQuestsForMap(shares, map, mode) {
    return rustUi().party_quests_for_map(shares, map ?? "", mode ?? "");
}

export function defaultPartyName() {
    return rustUi().party_default_name();
}

const initial = { code: null, name: "", share: true, status: "off", pauseWhy: null, me: null, friends: [], shareQuests: true, friendQuests: {} };

// Rust owns the connection, heartbeat, retries, identity, aliases and position
// updates. This view subscribes to snapshots and manages the local quest display.
export function useParty({ onCount, onHello } = {}) {
    const [snapshot, setSnapshot] = viewState(initial);
    const session = viewRef(null);
    const callbacks = viewRef({ onCount, onHello });
    const currentCode = viewRef(null);
    callbacks.current = { onCount, onHello };
    const [questShares, setQuestShares] = viewState([]);
    const [showQuests, setShowQuests] = viewState(true);

    viewEffect(() => {
        const native = rustUi().party_start((value) => {
            if (value.code !== currentCode.current) {
                currentCode.current = value.code;
                setQuestShares([]);
            }
            setSnapshot(value);
        }, (key) => callbacks.current.onCount?.(key), () => callbacks.current.onHello?.(), partyIdentQuery, remoteOff);
        session.current = native;
        const remoteChange = (off) => native.set_remote_off(off);
        remoteSubscribers.add(remoteChange);
        return () => {
            remoteSubscribers.delete(remoteChange);
            session.current = null;
            native.free();
        };
    }, []);

    const create = viewCallback(() => {
        const created = session.current?.create() ?? false;
        if (created) setQuestShares([]);
        return created;
    }, []);
    const join = viewCallback((code) => {
        const joined = session.current?.join(code) ?? false;
        if (joined) setQuestShares([]);
        return joined;
    }, []);
    const leave = viewCallback(() => { session.current?.leave(); setQuestShares([]); }, []);
    const resume = viewCallback(() => session.current?.resume(), []);
    const setName = viewCallback((name) => session.current?.set_name(name), []);
    const applyName = viewCallback(() => session.current?.apply_name(), []);
    const setAlias = viewCallback((mid, alias) => session.current?.set_alias(mid, alias), []);
    const setShare = viewCallback((share) => session.current?.set_share(share), []);
    const setMyQuests = viewCallback((list) => session.current?.set_my_quests(list ?? null), []);
    const setShareQuests = viewCallback((share) => session.current?.set_share_quests(share), []);
    const sendPos = viewCallback((map, x, z, yaw, at) => session.current?.send_pos(map, x, z, yaw, at) ?? false, []);

    const { code, friends } = snapshot;
    const importQuests = (incoming) => {
        const current = { ...snapshot, code: currentCode.current };
        const result = rustUi().party_import_quests(current, questShares, incoming);
        if (result.status === "ok") setQuestShares((entries) => rustUi().party_import_quests(current, entries, incoming).entries);
        return result.status;
    };
    const removeQuests = (id) => setQuestShares((entries) => entries.filter((entry) => entry.id !== id));
    const shownQuestShares = viewMemo(() => rustUi().party_display_quests(questShares, code, friends), [questShares, code, friends]);

    return { ...snapshot, setName, applyName, setShare, resume, setAlias, create, join, leave, sendPos, setMyQuests, setShareQuests,
        questShares: shownQuestShares, importQuests, removeQuests, showQuests, setShowQuests };
}
