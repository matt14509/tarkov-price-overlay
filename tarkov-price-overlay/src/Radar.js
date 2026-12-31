import { element, fragment } from "./view.js";
// 지도 패널(RadarMap + 대상 목록). 데이터는 사이드카 /radar(radar.py)가 계산한다 —
// 게임 스크린샷 파일명의 좌표·방향 + 게임 로그로 판정한 맵 + tarkov.dev 좌표.
import { getCurrentWindow } from "./desktop.js";
import { ENGINE_API } from "./engine.js";
import { effect as viewEffect, layoutEffect as viewLayoutEffect, reference as viewRef, state as viewState } from "./view.js";
import { openUrl } from "./desktop.js";
import { RadarMap, loadJson, LAYER_KEY, DEFAULT_LAYERS } from "./RadarMap.js";
import { SetupCheck, SafetyNote } from "./SetupCheck.js";
import { Icon } from "./Icon.js";
import { defaultPartyName, partyQuestsForMap } from "./party.js";
import { currentWebUi, rustUi, panelStrings, WasmPanel } from "./WasmPanel.js";
import { stat } from "./statBus.js";
import { activeArrowFocusSet, loadArrowFocusMap, saveArrowFocusMap, toggleArrowFocusList } from "./questArrowFocus.js";
const GUIDE_URL = "https://tarkov.aquapado.com/guide/";
// 11-22 사용자 '겹친 기능 점검': 지도 아래 '설치 점검'·'이 앱이 읽는 것'은 설정 맨 위와 같은 화면이라 숨긴다(지도 사용법·출처는 그대로)
const MAP_SETUP_HELP_ON = false;
// 카드(App.js guideUrl)와 같은 규칙: UI 언어별 가이드 + src=app(GA4 앱발 방문 표식)
const guideQuestUrl = (lang, slug) => `${GUIDE_URL}${lang === "ko" ? "" : `${lang}/`}quest/${slug}/?src=app&utm_source=overlay&utm_medium=app&utm_content=map_quest`;
// 11-20 하루 요약: 지도를 열었는데 빈 상태(세션당 1번) — rnf 스크린샷 폴더 없음 · rns 스크린샷 없음 · rnm 맵 모름 · rde 지도 자료 오류
const emptySeen = new Set();
function statEmpty(k) {
    if (emptySeen.has(k))
        return;
    emptySeen.add(k);
    stat(k);
}
const emptyKey = (d) => (!d.folder ? "rnf" : !d.shot && !d.pre_raid ? "rns" : "rnm");
const HIDDEN_Q_KEY = "tarkov.radar.hiddenQuests"; // 사용자가 목록에서 ✕ 로 숨긴 퀘스트 [{id, name}] — 맵과 무관하게 유지, 복원 전까지
function loadHidden() {
    try {
        const v = JSON.parse(localStorage.getItem(HIDDEN_Q_KEY) ?? "[]");
        return Array.isArray(v) ? v.filter((x) => x && typeof x.id === "string") : [];
    }
    catch {
        return [];
    }
}
// 지도 높이(px). 사용자가 슬라이더로 바꾸고 App 이 카드 폭을 여기에 맞춘다(창 폭 800 안에서 카드 최대 760).
export const RADAR_SIZE_KEY = "tarkov.radar.size";
export const RADAR_SIZE_MIN = 160;
export const RADAR_SIZE_MAX = 600;
export const RADAR_SIZE_DEFAULT = 240;
const WIDE_MAP_CAP_KEY = "tarkov.wideMode.mapCap"; // 나란히 보기에서 − 로 줄인 지도 높이(0·없음 = 패널에 맞춰 최대)
const WIDE_MAP_CAP_MIN = 200;
// 미니맵 모드(11-05 피드백 '진짜 미니맵처럼 게임 위에') — 정사각형 지도만. 크기·켜짐·지도 불투명도는 따로 저장
export const RADAR_MINI_KEY = "tarkov.radar.mini";
export const RADAR_MINI_SIZE_KEY = "tarkov.radar.miniSize";
export const RADAR_MAP_ALPHA_KEY = "tarkov.radar.mapAlpha"; // 0~100, 지도 그림·바탕만(표식은 그대로)
export const RADAR_PIP_POS_KEY = "tarkov.radar.pipPos"; // 미니맵(작은 지도 창)을 끌어 옮긴 위치(물리 px) — 11-06 PiP 를 미니맵 모드로 합침, 키 이름은 그대로
export const RADAR_MINI_MIN = 100;
export const RADAR_MINI_MAX = 600;
export const RADAR_MINI_DEFAULT = 220;
function loadNum(key, lo, hi, dflt) {
    try {
        const n = parseInt(localStorage.getItem(key) ?? "", 10);
        if (Number.isFinite(n))
            return Math.max(lo, Math.min(hi, n));
    }
    catch { }
    return dflt;
}
export const loadMiniSize = () => loadNum(RADAR_MINI_SIZE_KEY, RADAR_MINI_MIN, RADAR_MINI_MAX, RADAR_MINI_DEFAULT);
export const loadMapAlpha = () => loadNum(RADAR_MAP_ALPHA_KEY, 0, 100, 100);
export function loadRadarSize() {
    try {
        const n = parseInt(localStorage.getItem(RADAR_SIZE_KEY) ?? "", 10);
        if (Number.isFinite(n))
            return Math.max(RADAR_SIZE_MIN, Math.min(RADAR_SIZE_MAX, n));
    }
    catch { }
    return RADAR_SIZE_DEFAULT;
}
// 11-17 카드 지도 가로(px). 0·없음 = 카드 폭을 꽉 채움(예전 그대로). 카드는 지도 가로 + 30 까지 넓어진다
export const RADAR_WIDTH_KEY = "tarkov.radar.width";
export const RADAR_WIDTH_MIN = 200;
export const RADAR_WIDTH_MAX = 730; // 카드 최대 폭(760) − 여백
export function loadRadarWidth() {
    try {
        const n = parseInt(localStorage.getItem(RADAR_WIDTH_KEY) ?? "", 10);
        if (Number.isFinite(n) && n > 0)
            return Math.max(RADAR_WIDTH_MIN, Math.min(RADAR_WIDTH_MAX, n));
    }
    catch { }
    return 0;
}
const WIDE_MAP_CAPW_KEY = "tarkov.wideMode.mapCapW"; // 나란히 보기에서 줄인 지도 가로(0·없음 = 목록 열을 뺀 나머지 전부)
const WIDE_MAP_CAPW_MIN = 240;
const WIDE_SIDE_W = 300 + 12; // 오른쪽 목록 열 기본 폭 + 간격(App.css .radar-side·.radar-maprow)
const STALE_SEC = 15 * 60;
function ago(sec, t) {
    if (sec < 60)
        return t.radarAgoNow;
    if (sec < 3600)
        return t.radarAgoMin.replace("{n}", String(Math.floor(sec / 60)));
    return t.radarAgoHour.replace("{n}", String(Math.floor(sec / 3600)));
}
// 탈출구 조건 태그 → 짧은 표시. vex(차량)는 유료와 겹쳐 따로 안 쓴다. 옛 사이드카(cond 없음)는 switch/paid로
const COND_KEYS = [
    ["lever", "radarSwitch"], ["key", "radarKey"], ["flare", "radarFlare"], ["item", "radarItem"], ["paid", "radarPaid"],
    ["coop", "radarCoop"], ["nobag", "radarNoBag"], ["climb", "radarClimb"], ["time", "radarTime"],
];
function condLabels(x, t) {
    const tags = x.cond ?? [...(x.switch ? ["lever"] : []), ...(x.paid ? ["paid"] : [])];
    return COND_KEYS.filter(([k]) => tags.includes(k)).map(([, s]) => t[s]);
}
const BIGME_KEY = "tarkov.radar.bigMe"; // "1" = 내 위치 크게(11-04)
const FIXED_KEY = "tarkov.radar.fixed"; // "1" = 지도 고정(내 화살표가 돈다) · "0" = 바라보는 쪽이 위. 기본 고정
// 11-07 레이드 진영 자동: 이 레이드(raid_ts)에 칩을 이미 맞췄는가 — 지도를 다시 열면 패널이 새로 만들어지므로 모듈에 둔다
let sideAppliedFor = null;
export function RadarPanel({ data, loading, t, lang, showScav, onToggleScav, onPickMap, onClose, size, onSize, width = 0, onWidth, fill, detached, onSideHeight, highlightKey, keySpawnGroups = [], keyPins = [], onUnpinKey, referencePoint, onReference, story, onPickStory, mini, onMini, miniSize = RADAR_MINI_DEFAULT, onMiniSize, mapAlpha = 100, onMapAlpha, textScale = 100, onTextScale, dragRegion, party, partyRecommendations = [], companionQuests, companionFriends, onMiniClose, autoShot, onToggleAutoShot }) {
    const [showParty, setShowParty] = viewState(false);
    const [showHelp, setShowHelp] = viewState(false); // 지도 사용법 — 나란히에선 파티 창과 같은 자리에 떠서 하나를 열면 다른 하나를 닫는다(12-04)
    // 나란히(fill): 지도 높이를 '패널 − 고정값'이 아니라 실제로 그려진 나머지(머리글·경고·칩·아래 조작부·세로면 목록 열) 높이를
    // 재서 정한다 — 경고 줄이 생겨도 패널 밖으로 넘치지 않게(11-05: 고정값이라 아래가 잘렸다)
    const radarRef = viewRef(null);
    const siteSeen = viewRef(false); // 11-10 사이트 스토리 체크 줄 노출 지표(ssh)는 패널을 연 동안 한 번만
    const [fitSize, setFitSize] = viewState(null);
    const heightKey = detached ? `${WIDE_MAP_CAP_KEY}.detached` : WIDE_MAP_CAP_KEY;
    const widthKey = detached ? `${WIDE_MAP_CAPW_KEY}.detached` : WIDE_MAP_CAPW_KEY;
    // 11-17 나란히 보기 지도 크기 −/＋: 패널에 맞는 크기(fitSize)가 최대, 사용자가 줄인 높이(px)를 따로 기억한다(0 = 최대)
    const [wideCap, setWideCap] = viewState(() => {
        try {
            const n = parseInt(localStorage.getItem(heightKey) ?? "", 10);
            return Number.isFinite(n) && n > 0 ? n : 0;
        }
        catch {
            return 0;
        }
    });
    const pickWideCap = (px) => {
        const max = fitSize ?? px;
        const v = px >= max - 9 ? 0 : Math.max(WIDE_MAP_CAP_MIN, px); // 막대는 10px 단위라 최대값에 딱 닿지 않는다 — 한 칸 안이면 최대(0)
        setWideCap(v);
        try {
            localStorage.setItem(heightKey, String(v));
        }
        catch { }
    };
    const wideSize = Math.min(fitSize ?? size, wideCap > 0 ? wideCap : Infinity);
    // 나란히 보기 지도 가로: 최대 = 목록 열(300)을 뺀 나머지(fitW), 줄이면 그만큼 목록 열이 넓어진다
    const [fitW, setFitW] = viewState(null);
    const [wideCapW, setWideCapW] = viewState(() => {
        try {
            const n = parseInt(localStorage.getItem(widthKey) ?? "", 10);
            return Number.isFinite(n) && n > 0 ? n : 0;
        }
        catch {
            return 0;
        }
    });
    const pickWideCapW = (px) => {
        const max = fitW ?? px;
        const v = px >= max - 4 ? 0 : Math.max(WIDE_MAP_CAPW_MIN, px);
        setWideCapW(v);
        try {
            localStorage.setItem(widthKey, String(v));
        }
        catch { }
    };
    const resetWideMap = () => {
        setWideCap(0);
        setWideCapW(0);
        try {
            localStorage.setItem(heightKey, "0");
            localStorage.setItem(widthKey, "0");
        }
        catch { }
    };
    const leftW = wideCapW > 0 ? Math.min(wideCapW, fitW ?? wideCapW) : null;
    // 11-09 통계: 파티 방이 안 쓰이는 게 '몰라서'인지 — 지도를 열 때 파티 버튼이 창 안에 보였나(pbv) / 화면 밖이었나(pbo), 누름(pbc)
    viewEffect(() => {
        const id = window.setTimeout(() => {
            const btn = radarRef.current?.querySelector(".radar-party-btn");
            if (!btn)
                return;
            const r = btn.getBoundingClientRect();
            const inView = r.height > 0 && r.top >= 0 && r.bottom <= window.innerHeight && r.left >= 0 && r.right <= window.innerWidth;
            stat(inView ? "pbv" : "pbo");
        }, 400); // 첫 그리기·높이 맞춤이 끝난 뒤
        return () => window.clearTimeout(id);
    }, []);
    const [hideBottom, setHideBottom] = viewState(() => currentWebUi()?.load_map_collapsed(true) ?? false);
    const [hideSide, setHideSide] = viewState(() => currentWebUi()?.load_map_collapsed(false) ?? false);
    const togglePanel = (setter, bottom) => setter((v) => {
        const n = !v;
        currentWebUi()?.save_map_collapsed(bottom, n);
        return n;
    });
    const measureFit = () => {
        const el = radarRef.current;
        if (!fill || !el)
            return;
        const side = el.querySelector(".radar-side-in");
        if (onSideHeight) {
            const parts = side && [...side.children].flatMap((child) => child.classList.contains("wasm-panel") ? [...child.children] : [child]);
            const total = parts?.reduce((height, part) => {
                const rows = part.classList.contains("radar-fit") ? part.querySelectorAll("[data-row='1']") : null;
                const last = rows?.[rows.length - 1];
                return height + (rows ? (last ? last.offsetTop + last.offsetHeight : 0) : part.offsetHeight);
            }, 0);
            onSideHeight(parts ? Math.ceil(total + Math.max(0, parts.length - 1) * 6 + 4) : null);
        }
        const wrap = el.querySelector(".radar-mapwrap");
        if (!wrap)
            return;
        const top = el.getBoundingClientRect().top;
        let bottom = wrap.getBoundingClientRect().bottom;
        const parts = [...Array.from(el.children), ...Array.from(el.querySelectorAll(".radar-leftcol > *, .radar-mapblock > *"))];
        for (const c of parts) {
            if (c.classList?.contains("radar-maprow"))
                continue;
            bottom = Math.max(bottom, c.getBoundingClientRect().bottom);
        }
        const row = el.querySelector(".radar-maprow");
        const vertical = row ? getComputedStyle(row).flexDirection === "column" : false;
        if (vertical && !hideSide) {
            const sideEl = el.querySelector(".radar-side");
            if (sideEl)
                bottom = Math.max(bottom, sideEl.getBoundingClientRect().bottom);
        }
        const extra = Math.max(0, bottom - top - wrap.offsetHeight);
        let avail = el.clientHeight;
        const pane = el.closest(".wide-pane, .detached-map-body");
        if (pane) {
            const cs = getComputedStyle(pane);
            const inner = pane.getBoundingClientRect().bottom - parseFloat(cs.paddingBottom || "0") - parseFloat(cs.borderBottomWidth || "0");
            avail = Math.min(avail, inner - top);
        }
        const want = Math.max(160, Math.floor(avail - extra - 2));
        setFitSize((cur) => (cur != null && Math.abs(cur - want) <= 1 ? cur : want));
        if (row) {
            const sideWidth = currentWebUi()?.wide_side_reserve(vertical, hideSide, WIDE_SIDE_W) ?? WIDE_SIDE_W;
            const wMax = Math.max(WIDE_MAP_CAPW_MIN, Math.floor(row.clientWidth - sideWidth));
            setFitW((cur) => (cur != null && Math.abs(cur - wMax) <= 1 ? cur : wMax));
        }
    };
    viewLayoutEffect(measureFit);
    viewEffect(() => {
        const el = radarRef.current;
        if (!fill || !el)
            return;
        const ro = new ResizeObserver(() => measureFit());
        const side = el.querySelector(".radar-side-in");
        const sideObserver = side && new MutationObserver(() => measureFit());
        sideObserver?.observe(side, { childList: true, subtree: true, characterData: true });
        ro.observe(el);
        const under = el.querySelector(".radar-under");
        if (under)
            ro.observe(under);
        // 계획·준비 패널·상자 묶음 줄을 열고 닫으면 지도 블록 높이가 바뀐다 — 그때도 다시 잰다
        const block = el.querySelector(".radar-mapblock");
        if (block)
            ro.observe(block);
        return () => {
            ro.disconnect();
            sideObserver?.disconnect();
        };
    });
    // 이 맵에 있는 친구(위치가 있는 사람만) — 지도에 그린다. 다른 맵 친구는 파티 패널 목록에만
    const mapId = data?.map?.id ?? null;
    const friendsHere = mapId ? (party?.friends ?? companionFriends ?? []).filter((f) => f.map === mapId && f.x != null) : [];
    const questMode = data?.quest_mode ?? data?.setting_mode ?? "regular";
    const showQuestContent = data?.raid_side !== "scav" || data.raid?.state === "out" || data.raid?.state === "menu";
    const partyQuests = showQuestContent
        ? (party?.showQuests ? partyQuestsForMap(party.questShares, mapId, questMode) : companionQuests)
        : undefined;
    const [fixed, setFixed] = viewState(() => localStorage.getItem(FIXED_KEY) !== "0");
    const [bigMe, setBigMe] = viewState(() => localStorage.getItem(BIGME_KEY) === "1");
    // 표시 필터(PMC 탈출구·트랜짓·퀘스트 + 스캐브는 showScav) — 지도 칩과 목록이 한 상태를 쓴다
    const [layers, setLayers] = viewState(() => {
        const L = { ...DEFAULT_LAYERS, ...loadJson(LAYER_KEY, DEFAULT_LAYERS) };
        // 12-04(1.3.8): 지도 그림에 따로 그려져 있던 지뢰·저격 구역 표시를 숨기고 우리 위험 구역 표시 하나로만 그린다 → 예전에 이 칩이 꺼진 채
        // 저장된 사람은 위험 구역이 아예 안 보이게 되므로 한 번만 켜 준다(그 뒤 직접 끈 것은 그대로).
        try {
            if (localStorage.getItem("tarkov.radar.hz138") !== "1") {
                localStorage.setItem("tarkov.radar.hz138", "1");
                if (!L.hazards) {
                    const n = { ...L, hazards: true };
                    localStorage.setItem(LAYER_KEY, JSON.stringify(n));
                    return n;
                }
            }
        }
        catch { }
        return L;
    });
    const toggleLayer = (k) => setLayers((L) => {
        const n = { ...L, [k]: !L[k] };
        try {
            localStorage.setItem(LAYER_KEY, JSON.stringify(n));
        }
        catch { }
        return n;
    });
    // 11-07 레이드 진영 자동(PMC/스캐브): 레이드가 바뀌거나 같은 레이드에서 진영 판정이 바뀔 때(11-08: 로그엔 없다가 내 탈출구로
    // 정해짐 등) PMC 탈출구·스캐브 탈출구 칩을 그 진영에 맞춘다. 판정이 안 바뀌는 동안 직접 바꾼 칩은 그대로(지도를 다시 열어도).
    viewEffect(() => {
        const side = data?.raid_side;
        // 11-08: 열쇠에 진영도 — 같은 레이드에서 진영 판정이 나중에 바뀌면(로그엔 없다가 내 탈출구로 정해짐 등) 다시 맞춘다
        const key = data?.raid_ts != null && side ? `${data.raid_ts}|${side}` : null;
        if (!side || !key || sideAppliedFor === key)
            return;
        sideAppliedFor = key;
        const scav = side === "scav";
        setLayers((L) => {
            if (L.pmc === !scav)
                return L;
            const n = { ...L, pmc: !scav };
            try {
                localStorage.setItem(LAYER_KEY, JSON.stringify(n));
            }
            catch { }
            return n;
        });
        if (showScav !== scav)
            onToggleScav(scav);
    }, [data?.raid_side, data?.raid_ts]);
    // 퀘스트 개별 숨김: 목록의 ✕ 로 숨기고, '숨긴 퀘스트 n개' 줄에서 하나씩·전부 복원
    const [hiddenQ, setHiddenQ] = viewState(loadHidden);
    const [showHidden, setShowHidden] = viewState(false);
    const saveHidden = (list) => {
        setHiddenQ(list);
        try {
            localStorage.setItem(HIDDEN_Q_KEY, JSON.stringify(list));
        }
        catch { }
    };
    const questKey = (x) => x.task ?? x.name;
    const hiddenSet = new Set(hiddenQ.map((h) => h.id));
    const [arrowFocusMap, setArrowFocusMap] = viewState(() => loadArrowFocusMap(localStorage));
    const arrowScopeKey = data?.map?.id ?? "__all__";
    const arrowFocusIds = arrowFocusMap[arrowScopeKey] ?? [];
    const toggleArrowFocus = (id) => {
        setArrowFocusMap((prev) => {
            const nextList = toggleArrowFocusList(prev[arrowScopeKey] ?? [], id);
            const next = { ...prev };
            if (nextList.length)
                next[arrowScopeKey] = nextList;
            else
                delete next[arrowScopeKey];
            saveArrowFocusMap(localStorage, next);
            return next;
        });
    };
    const clearArrowFocus = () => {
        setArrowFocusMap((prev) => {
            if (!(arrowScopeKey in prev))
                return prev;
            const next = { ...prev };
            delete next[arrowScopeKey];
            saveArrowFocusMap(localStorage, next);
            return next;
        });
    };
    const pickBigMe = (v) => {
        setBigMe(v);
        try {
            localStorage.setItem(BIGME_KEY, v ? "1" : "0");
        }
        catch { }
    };
    const pickFixed = (v) => {
        setFixed(v);
        try {
            localStorage.setItem(FIXED_KEY, v ? "1" : "0");
        }
        catch { }
    };
    const ageBadge = data?.shot ? (element("span", { className: `radar-age${data.shot.age > STALE_SEC ? " stale" : ""}` }, ago(data.shot.age, t))) : null;
    const closeBtn = (element("button", { className: "settings-btn", onClick: onClose, title: t.radarClose },
        element(Icon, { name: "back" })));
    const header = (element("div", { className: "radar-head radar-head-only" },
        ageBadge,
        closeBtn));
    if (mini) {
        // 지도만 남긴 미니맵 — 상태 안내도 지도 자리 안에서 한 줄로. 도구(옮기기·작게·크게·펼치기)는 마우스를 올렸을 때만(CSS)
        const ready = !!(data?.map && (data.map_source === "manual" || (data.folder && (data.shot || data.pre_raid))));
        const msg = !data ? (loading ? t.hintLoading : t.radarNoShot) : !data.folder ? t.radarNoFolder : !data.shot && !data.pre_raid ? t.radarNoShot : t.radarNoMap;
        if (data && !ready)
            statEmpty(emptyKey(data));
        const badge = !ready ? null : !data.shot ? { text: t.radarPreRaidShort, title: t.radarPreRaid } : data.shot.age > STALE_SEC ? { text: ago(data.shot.age, t), title: t.radarStale } : null;
        return (element("div", { className: "radar radar-mini", style: { width: miniSize } },
            ready && (element(RadarMap, { data: data, lang: lang, t: t, showScav: showScav, onToggleScav: onToggleScav, layers: layers, onToggleLayer: toggleLayer, showQuestContent: showQuestContent, hiddenQuests: hiddenSet, arrowFocusIds: arrowFocusIds, onToggleArrowFocus: toggleArrowFocus, onClearArrowFocus: clearArrowFocus, size: miniSize, fixed: fixed, highlightKey: highlightKey, keySpawnGroups, bigMe: bigMe, mini: true, mapAlpha: mapAlpha / 100, friends: friendsHere, partyQuests: partyQuests, onReference: onReference })),
            data?.maps?.length > 0 && element("div", { className: "radar-mini-map-picker" }, element(WasmPanel, { name: "map-picker", data: {
                label: t.radarPickMap, selected: data.map_source === "manual" && data.map ? data.map.id : "",
                choices: [{ id: "", name: data.map_source === "log" && data.map ? `${t.radarFromLog}: ${data.map.name}` : t.radarPickMap }, ...data.maps],
            }, onAction: (map) => onPickMap(map || null) })),
            element(WasmPanel, { name: "mini-controls", data: {
                    t: panelStrings(t, ["radarMini"]), size: miniSize, min: RADAR_MINI_MIN, max: RADAR_MINI_MAX,
                    drag: Boolean(dragRegion), separate: Boolean(onMiniClose), empty: ready ? null : msg, badge,
                }, onAction: (event) => {
                    if (event.kind === "resize")
                        onMiniSize?.(event.size);
                    if (event.kind === "drag")
                        getCurrentWindow().startDragging().catch(() => { });
                    if (event.kind === "close") {
                        if (onMiniClose)
                            onMiniClose();
                        else
                            onMini?.(false);
                    }
                } })));
    }
    if (!data) {
        return (element("div", { className: "radar" },
            header,
            element("div", { className: "hint" }, loading ? t.hintLoading : t.radarNoShot)));
    }
    const mapPicker = (element(WasmPanel, { name: "map-picker", data: {
            label: t.radarPickMap, selected: data.map_source === "manual" && data.map ? data.map.id : "",
            choices: [{ id: "", name: data.map_source === "log" && data.map ? `${t.radarFromLog}: ${data.map.name}` : t.radarPickMap }, ...data.maps],
        }, onAction: (map) => {
            if (map)
                stat("mpk");
            onPickMap(map || null);
        } }));
    const fixedCtl = (element("label", { className: "radar-chk", title: t.radarFixedHint },
        element("input", { type: "checkbox", checked: fixed, onChange: (e) => pickFixed(e.target.checked) }),
        " ",
        t.radarFixed));
    const bigMeCtl = (element("label", { className: "radar-chk", title: t.radarBigMeHint },
        element("input", { type: "checkbox", checked: bigMe, onChange: (e) => pickBigMe(e.target.checked) }),
        " ",
        t.radarBigMe));
    // 목록은 퀘스트 목표만(퀘스트 칩·개별 숨김을 따른다). 11-06 사용자: '탈출구까지 나와 목록이 너무 길어 가려지는 게 많다'
    // → 탈출구·트랜짓은 지도 위 표시로만. 퀘스트가 없을 때 이유는 지도 칩 아래 안내 줄(RadarMap questNote)이 알려 준다.
    const visible = [...(data.targets ?? []), ...(data.text_quests ?? [])].filter((x) => x.kind === "quest" && !x.alt && layers.quests && !hiddenSet.has(questKey(x)));
    const activeArrowFocus = activeArrowFocusSet(visible.filter((quest) => !quest.text_only), arrowFocusIds);
    const heading = data.shot?.heading ?? null;
    const stale = (data.shot?.age ?? 0) > STALE_SEC;
    const targetList = showQuestContent && element(WasmPanel, { name: "map-quests", data: {
            t: panelStrings(t, ["radar"], ["refTitle"]), fit: Boolean(fill), hidden: hiddenQ, showHidden, focusCount: activeArrowFocus.size, hasHeading: heading !== null,
            quests: visible.slice(0, fill ? 40 : 8).map((quest) => ({
                id: questKey(quest), name: quest.name, story: quest.story, objective: quest.objective, cand: quest.cand, keys: quest.keys, flags: condLabels(quest, t),
                slug: quest.slug, reference: Boolean(onReference && quest.task && !quest.story && !quest.task.startsWith("repeatable-")), pinned: activeArrowFocus.has(questKey(quest)), text_only: Boolean(quest.text_only), dist: quest.dist, rel: quest.rel, dy: quest.dy,
            })),
        }, onAction: (event) => {
            switch (event.kind) {
                case "guide":
                    stat("gq");
                    void openUrl(guideQuestUrl(lang, event.slug)).catch(() => { });
                    break;
                case "reference":
                    onReference?.({ kind: "quest", id: event.id });
                    break;
                case "pin":
                    toggleArrowFocus(event.id);
                    break;
                case "hide":
                    if (!hiddenSet.has(event.id))
                        saveHidden([...hiddenQ, { id: event.id, name: event.name }]);
                    break;
                case "restore":
                    saveHidden(hiddenQ.filter((quest) => quest.id !== event.id));
                    break;
                case "restore_all":
                    saveHidden([]);
                    break;
                case "clear_focus":
                    clearArrowFocus();
                    break;
                case "toggle_hidden":
                    setShowHidden((value) => !value);
                    break;
            }
        } });
    // 맵 선택·스토리·크기·고정·내 위치 크게·지도 불투명도·파티·미니맵·사용법 — 카드는 지도 아래, 나란히는 오른쪽 열 위
    // (나란히 패널은 지도 높이를 '패널 − 210px'로 잡아서, 아래에 붙이면 파티 패널 등이 잘렸다 — 11-05 피드백)
    // 11-11 통계: 지도를 열 때 파티 버튼이 화면 밖 13/23명. 실측(창 731): 카드 내용 1,191px — 목표 목록 396px(한 줄에 설명 3줄)과
    // 위아래로 쌓인 조작부 234px 때문에 파티 버튼이 창 아래 410px 밖(카드 안 스크롤)이었다.
    // → 자주 쓰는 도구(맵·스토리·크기·파티·미니맵)는 한 줄로 지도 바로 아래(파티 창도 그 바로 밑), 목록은 그다음, 덜 만지는 것은 맨 아래
    // 11-18 파티·미니맵 버튼 — 지도가 그려질 때는 지도 아래 도구 줄(레이드 준비·내 라벨·지도 크기 옆)로, 지도가 아직 없을 때
    // (스크린샷·맵 없음 — 레이드 전에 파티 방부터 들어가는 경우)는 맵 선택 줄에 둔다
    const partyBtn = party && (element("button", { type: "button", className: `radar-mini-btn radar-party-btn${showParty || party.code ? " on" : ""}`, onClick: () => {
            if (!showParty)
                stat("pbc");
            if (!showParty && fill)
                setShowHelp(false);
            setShowParty((v) => !v);
        }, "aria-expanded": showParty, "data-tool": "party" },
        "\uD83D\uDC65 ",
        t.partyBtn,
        party.code ? ` · ${party.friends.filter((f) => f.online).length + 1}` : ""));
    const miniBtn = onMini && !fill && (element("button", { type: "button", className: "radar-mini-btn", onClick: () => onMini(true), title: t.radarMiniHint, "data-tool": "mini" },
        element(Icon, { name: "map" }),
        " ",
        t.radarMini));
    const sideBtns = (element(fragment, null,
        partyBtn,
        miniBtn));
    const partyPanel = party && showParty ? element(PartyPanel, { party: party, t: t, data: data, hidden: hiddenSet, recommendations: partyRecommendations, onPickMap }) : null;
    const toolbarOf = (withBtns) => (element(fragment, null,
        element("div", { className: "radar-foot" },
            mapPicker,
            showQuestContent && (data.story_chapters?.length ?? 0) > 0 && (element(WasmPanel, { name: "map-picker", data: {
                    label: t.radarStoryPick, title: t.radarStoryHint,
                    selected: story === "all" || story === "auto" || data.story_chapters?.some((chapter) => chapter.id === story) ? story : "",
                    choices: [{ id: "", name: t.radarStoryOff }, { id: "auto", name: t.radarStoryAuto }, ...(data.story_chapters ?? []).map(({ id, name }) => ({ id, name: `${t.radarStory}: ${name}` })), { id: "all", name: t.radarStoryAll }],
                }, onAction: (id) => { stat("stc"); onPickStory(id); } })),
            withBtns && sideBtns)));
    const toolbar = toolbarOf(false); // 지도가 있는 화면 — 버튼은 도구 줄에
    // 덜 만지는 것 — 카드에선 목표 목록 아래 맨 끝
    const moreControls = (element(fragment, null,
        fixedCtl,
        bigMeCtl,
        onMapAlpha && (element("label", { className: "radar-size", title: t.radarMapOpacityHint },
            element("span", null, t.radarMapOpacity),
            element("input", { type: "range", min: 0, max: 100, step: 5, value: mapAlpha, onChange: (e) => onMapAlpha(Number(e.target.value)), "aria-label": t.radarMapOpacity }),
            element("span", { className: "radar-size-val" },
                mapAlpha,
                "%"))),
        onTextScale && (element("label", { className: "radar-size", title: t.radarTextScaleHint },
            element("span", null, t.radarTextScale),
            element("input", { type: "range", min: 80, max: 200, step: 10, value: textScale, onChange: (e) => onTextScale(Number(e.target.value)), "aria-label": t.radarTextScale }),
            element("span", { className: "radar-size-val" },
                textScale,
                "%"))),
        element("details", { className: "radar-help", open: showHelp },
            element("summary", { onClick: (e) => {
                    e.preventDefault();
                    if (!showHelp && fill)
                        setShowParty(false);
                    setShowHelp(!showHelp);
                } }, t.radarHelp),
            element("div", { className: "radar-help-body" },
                element("div", { className: "radar-note" }, t.radarMapNote),
                element("div", { className: "radar-note" }, t.radarMyExitsNote))),
        MAP_SETUP_HELP_ON && (element(fragment, null,
            element("details", { className: "radar-help" },
                element("summary", null, t.setupTitle),
                element(SetupCheck, { t: t })),
            element("details", { className: "radar-help" },
                element("summary", null, t.safetyTitle),
                element(SafetyNote, { t: t }))))));
    const controls = (element(fragment, null,
        toolbar,
        moreControls));
    const controlsNoMap = (element(fragment, null,
        toolbarOf(true),
        partyPanel && element("div", { className: "radar-party-inline" }, partyPanel),
        moreControls));
    // 11-27 시즌 2 대비 하루 요약(세션당 1번): 스토리 '자동'인데 로그로 추정한 챕터가 없음 sa0 · 있음 sau — 게임 패치로 스토리 경고 줄이
    // 없어지면(story_progress 가 읽는 신호) sa0 만 늘어 조용한 고장을 다음 날 알 수 있다
    if (showQuestContent && story === "auto" && data.story_auto)
        statEmpty(data.story_auto.length ? "sau" : "sa0");
    // 11-06 친구 시험 피드백 '맵을 고르기 전엔 지도 옵션이 안 뜬다' — 스크린샷 폴더·스크린샷·맵이 아직 없어도 안내 문구 아래에
    // 맵 선택·크기·고정·내 위치 크게·불투명도·파티·미니맵을 그대로 보여 준다(레이드 전에 파티 방부터 들어가는 경우 등).
    // 전엔 이 세 경우에 패널이 옵션을 만들기 전에 끝나 머리글과 안내 한 줄만 보였다.
    const mapPreview = data.map && (data.map_source === "manual" || data.map.id === referencePoint?.map);
    const noMapHint = mapPreview ? null : !data.folder ? t.radarNoFolder : !data.shot && !data.pre_raid ? t.radarNoShot : !data.map ? t.radarNoMap : null;
    if (noMapHint) {
        statEmpty(emptyKey(data));
        return (element("div", { className: "radar", ref: radarRef },
            header,
            error(data, t),
            element("div", { className: "hint" }, noMapHint),
            controlsNoMap));
    }
    const mapAge = data.shot ? { text: ago(data.shot.age, t), stale: data.shot.age > STALE_SEC } : null;
    return (element("div", { className: "radar", ref: radarRef },
        error(data, t),
        stale && element("div", { className: "radar-warn" }, t.radarStale),
        !data.shot && data.pre_raid && element("div", { className: "hint" }, t.radarPreRaid),
        data.shot && heading == null && element("div", { className: "hint" }, t.radarDirUnknown),
        showQuestContent && story === "auto" && data.story_auto && data.story_auto.length === 0 && element("div", { className: "hint" }, t.radarStoryAutoNone),
        showQuestContent && story && (data.story_site_hidden ?? 0) > 0 && (element("div", { className: "hint", ref: (el) => { if (el && !siteSeen.current) {
                siteSeen.current = true;
                stat("ssh");
            } } },
            t.radarStorySite.replace("{n}", String(data.story_site_hidden)),
            " ",
            element("button", { type: "button", className: "radar-link", onClick: () => {
                    stat("ssc");
                    rustUi().system_json(ENGINE_API, "clear_story", null).catch(() => { });
                } }, t.radarStorySiteShow))),
        keyPins.length > 0 && element("div", { className: "key-locks key-spawns" },
            keyPins.length >= 8 && element("span", null, `${keyPins.length}/8`),
            ...keyPins.map((pin) => {
                const count = pin.spawns?.length ?? 0;
                const list = pin.spawnMaps?.map((map) => map.name).join(", ");
                const hint = list && pin.mixed ? t.keySpawnsPileOther.replace("{list}", list) : list;
                const where = count ? ` ${count}` : list ? ` → ${pin.spawnMaps.slice(0, 2).map((map) => map.name).join(" · ")}` : "";
                return element("button", { key: pin.id, className: "link-btn", title: hint ? `${hint} · ${t.keySpawnUnpin}` : t.keySpawnUnpin,
                    onClick: () => onUnpinKey?.(pin.id) }, `${pin.short || pin.name}${where} ×`);
            })),
        fill ? (element("div", { className: `radar-maprow${leftW != null ? " capw" : ""}` },
            element("div", { className: "radar-leftcol", style: leftW != null ? { flex: "0 0 auto", width: leftW } : undefined },
                element(RadarMap, { data: data, lang: lang, t: t, showScav: showScav, onToggleScav: onToggleScav, layers: layers, onToggleLayer: toggleLayer, hiddenQuests: hiddenSet, arrowFocusIds: arrowFocusIds, onToggleArrowFocus: toggleArrowFocus, onClearArrowFocus: clearArrowFocus, size: wideSize, fixed: fixed, highlightKey: highlightKey, keySpawnGroups, bigMe: bigMe, mapAlpha: mapAlpha / 100, friends: friendsHere, partyQuests: partyQuests, referencePoint: referencePoint, onReference: onReference, showQuestContent: showQuestContent, onSize: pickWideCap, sizeRange: [WIDE_MAP_CAP_MIN, fitSize ?? wideSize], onWidth: pickWideCapW, widthRange: [WIDE_MAP_CAPW_MIN, fitW ?? WIDE_MAP_CAPW_MIN], onSizeReset: resetWideMap, extraTools: sideBtns, partyPanel: partyPanel, hideBottom: hideBottom, onToggleBottom: () => togglePanel(setHideBottom, true), hideSide: hideSide, onToggleSide: () => togglePanel(setHideSide, false), mapAge: hideSide ? mapAge : null, onMapClose: hideSide ? onClose : undefined, autoShot: autoShot ?? data.auto_shot ?? null, onToggleAutoShot: onToggleAutoShot }),
                !hideBottom && element("div", { className: "radar-under" }, controls)),
            !hideSide && (element("div", { className: "radar-side" },
                element("div", { className: "radar-side-in" },
                    element("div", { className: "radar-side-head" },
                        ageBadge,
                        closeBtn),
                    targetList))))) : (element(fragment, null,
            element(RadarMap, { data: data, lang: lang, t: t, showScav: showScav, onToggleScav: onToggleScav, layers: layers, onToggleLayer: toggleLayer, hiddenQuests: hiddenSet, arrowFocusIds: arrowFocusIds, onToggleArrowFocus: toggleArrowFocus, onClearArrowFocus: clearArrowFocus, size: size, fixed: fixed, highlightKey: highlightKey, keySpawnGroups, bigMe: bigMe, mapAlpha: mapAlpha / 100, friends: friendsHere, partyQuests: partyQuests, referencePoint: referencePoint, onReference: onReference, showQuestContent: showQuestContent, onSize: (px) => { const v = Math.max(RADAR_SIZE_MIN, Math.min(RADAR_SIZE_MAX, px)); if (v !== size)
                    onSize(v); }, sizeRange: [RADAR_SIZE_MIN, RADAR_SIZE_MAX], width: width || undefined, widthRange: [RADAR_WIDTH_MIN, RADAR_WIDTH_MAX], onWidth: onWidth ? (px) => { const v = Math.max(RADAR_WIDTH_MIN, Math.min(RADAR_WIDTH_MAX, px)); if (v !== width)
                    onWidth(v); } : undefined, onSizeReset: () => { onWidth?.(0); onSize(RADAR_SIZE_DEFAULT); }, extraTools: sideBtns, partyPanel: partyPanel, hideBottom: hideBottom, onToggleBottom: () => togglePanel(setHideBottom, true), mapAge: mapAge, onMapClose: onClose, autoShot: autoShot ?? data.auto_shot ?? null, onToggleAutoShot: onToggleAutoShot }),
            !hideBottom && (element(fragment, null,
                toolbar,
                targetList,
                moreControls))))));
}
function error(data, t) {
    if (data.error)
        statEmpty("rde");
    return data.error ? element("div", { className: "radar-warn" }, t.radarDataError) : null;
}
function PartyPanel({ party, t, data, hidden, recommendations, onPickMap }) {
    const maps = data.maps;
    const mapId = data.map?.id ?? null;
    const mode = data.quest_mode ?? data.setting_mode ?? "regular";
    const canExport = Boolean(mapId && !data.light && !data.error && data.active_quests != null && party.me && party.status === "on");
    const copy = (code) => navigator.clipboard?.writeText(code).then(() => true, () => false) ?? false;
    function handle(event) {
        switch (event.kind) {
            case "name": return party.setName(event.value);
            case "apply_name": return party.applyName();
            case "create": return party.create();
            case "join": return party.join(event.code);
            case "leave": return party.leave();
            case "resume": return party.resume();
            case "share": return party.setShare(event.enabled);
            case "alias": return party.setAlias(event.id, event.value);
            case "copy": return party.code ? copy(party.code) : false;
            case "show_quests": return party.setShowQuests(event.enabled);
            case "share_live_quests": return party.setShareQuests(event.enabled);
            case "pick_quest_map": return onPickMap?.(event.id);
            case "remove_quests": return party.removeQuests(event.id);
            case "copy_quests": return copy(event.code);
            case "export_quests": {
                if (!canExport || !mapId || !party.code || !party.me)
                    return;
                const goals = data.targets.flatMap(({ kind, stale, task, name, objective, x, y, z }) => {
                    if (kind !== "quest" || stale || hidden.has(task ?? name) || x == null || z == null)
                        return [];
                    const p = [x, y ?? 0, z];
                    if (!p.every(Number.isFinite))
                        return [];
                    return [{ name: name.replace(/\s+/g, " ").trim(), objective: objective?.replace(/\s+/g, " ").trim() ?? "", p }];
                });
                return currentWebUi()?.encode_party_quests({ room: party.code, mid: party.me.mid, map: mapId, mode, at: Date.now(), goals });
            }
            case "import_quests": {
                const snapshot = currentWebUi()?.decode_party_quests(event.code);
                if (!snapshot || (snapshot.map !== mapId && !maps.some((map) => map.id === snapshot.map)))
                    return "invalid";
                return party.importQuests(snapshot);
            }
        }
    }
    return element(WasmPanel, { name: "party", data: {
            t: panelStrings(t, ["party", "radarAgo"]), maps, mapId, defaultName: defaultPartyName(),
            name: party.name, code: party.code, status: party.status, pauseWhy: party.pauseWhy, share: party.share, me: party.me, friends: party.friends,
            quests: {
                canExport, mode, show: party.showQuests, shareLive: party.shareQuests, recommendations,
                shares: party.questShares.map(({ id, name, color, map, mode, goals }) => ({
                    id, name, color, map: maps.find((entry) => entry.id === map)?.name ?? map, mode, count: goals.length,
                })),
            },
        }, onAction: handle });
}
