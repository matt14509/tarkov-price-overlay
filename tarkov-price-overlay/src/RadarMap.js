import { element, fragment } from "./view.js";
// 전체 지도(미니맵). SVG 지도 그림(CC BY-NC-SA·치트 금지 조항)은 쓰지 않고
// 사이드카 /radar/map 이 tarkov.dev API 좌표로 추린 점·윤곽만 찍는다.
// 미니맵이라 PMC 탈출구·스캐브 탈출구·트랜짓·퀘스트 위치만(각각 켜고 끔). 잠긴 문·위험·상자·스폰은 데이터만 받아 두고 아직 안 그린다.
// 미니맵 동작: 새 스크린샷이 오면 내 위치로 돌아오고(확대 배율은 유지), 확대 배율은 기억한다. 🔒 화면 잠금이면 보던 화면에 머문다(11-04).
// 좌표계: 게임 x → 오른쪽, 게임 z → 위. 북쪽이 어디인지는 보장하지 않으므로(맵마다 다름) 사용자가 90°씩 돌릴 수 있고,
// '고정' 을 끄면 바라보는 쪽이 위가 되게 지도가 돈다.
import { effect as viewEffect, memo as viewMemo, reference as viewRef, state as viewState } from "./view.js";
import { listen } from "./desktop.js";
import { loadManualStarted, toggleManualStarted, pruneManualStarted, onManualStartedChange, questModeKey } from "./manualStarted.js";
import { ENGINE_API } from "./engine.js";
import { stat } from "./statBus.js";
import { loadWebUi, panelStrings, rustUi, WasmPanel } from "./WasmPanel.js";
import { btrGuesses, btrRange, guessRoute, syncRoutes, mmss } from "./btrModel.js";
import { battlePassDocumentsForMap } from "./battlePassDocuments.js";
import { defaultMapZoom } from "./mapZoom.js";
// 11-22 지도 글자 크기 배율(%) — 피드백 #65-1 '4K 모니터에서 지도 글자가 너무 작다'. 이름표·지역명·파티원 이름에만 곱한다(점·아이콘은 그대로).
// 본 창·미니맵 창이 같은 값을 쓰도록 localStorage 에 두고, 다른 창은 storage 이벤트, 같은 창은 아래 이벤트로 바로 따라온다.
export const MAP_TEXT_SCALE_KEY = "tarkov.radar.textScale";
const MAP_TEXT_SCALE_EVENT = "tarkov-map-text-scale";
export const loadMapTextScale = () => {
    try {
        const n = Number(localStorage.getItem(MAP_TEXT_SCALE_KEY));
        return Number.isFinite(n) && n >= 80 && n <= 200 ? Math.round(n) : 100;
    }
    catch {
        return 100;
    }
};
export const saveMapTextScale = (v) => {
    try {
        localStorage.setItem(MAP_TEXT_SCALE_KEY, String(Math.min(200, Math.max(80, Math.round(v)))));
    }
    catch { }
    window.dispatchEvent(new Event(MAP_TEXT_SCALE_EVENT));
};
function useMapTextScale() {
    const [v, setV] = viewState(loadMapTextScale);
    viewEffect(() => {
        const on = (e) => {
            if (e instanceof StorageEvent && e.key !== MAP_TEXT_SCALE_KEY)
                return;
            setV(loadMapTextScale());
        };
        window.addEventListener("storage", on);
        window.addEventListener(MAP_TEXT_SCALE_EVENT, on);
        return () => {
            window.removeEventListener("storage", on);
            window.removeEventListener(MAP_TEXT_SCALE_EVENT, on);
        };
    }, []);
    return v / 100;
}
import { PlanOverlay, PlanPanel, loadPlans, savePlans, newPlanId, nearestGroup, planExit, planWarnings, PLAN_REACH_M } from "./LootPlan.js";
import { remapDone } from "./planDone.js";
import { LOOT_DEFAULT, LOOT_GROUP_ICON, LOOT_ICON_PATH, RICH_LOOSE_PRICE_OPTIONS, STASH_KIND_COLOR, TANK_BATTERY_STYLE, countRichContainers, countStashKinds, bpDocSummary, filterRichLoose, formatLoosePriceShort, isRichLootContainer, loadRichLooseMin, lootBadgeSize, lootIconOf, lootInDrawOrder, lootRowColor, lootRowVisible, richLooseStyle, saveRichLooseMin, } from "./lootIcons.js";
import { computeQuestArrows } from "./questArrows.js";
import { activeArrowFocusSet, filterQuestsForArrows, questArrowId, uniqueArrowQuests } from "./questArrowFocus.js";
import { EXTRACT_SHIELD, extractBadgeSize, extractFactionTheme, isExtractVisible, extractRulesText, extractTags } from "./extractIcon.js";
import { clusterPmcSpawns, PMC_SPAWN_STYLE, pmcSpawnRadius } from "./pmcSpawns.js";
import { PMC_SPAWN_CAPTURE_WINDOW_SEC, computePmcThreats } from "./pmcThreat.js";
import { nearbyLootDoors, RICH_LOOT_KEYS } from "./lootAccess.js";
import { CACHE_CONTAINER_KEYS, FIND_LOOT_PCT_OPTIONS, filterVisibleLootContainers, formatLootHitPct, loadHideCaches, loadMinLootPct, loadSavedLootIds, matchLootContainers, saveHideCaches, saveLootIds, saveMinLootPct, } from "./lootFind.js";
const ROT_KEY = "tarkov.radar.mapRot.v2"; // {[slug]: 0|90|180|270} — v2: 기본 회전이 tarkov.dev 지도 방향으로 바뀌어 옛 수동 회전은 버린다
export const LAYER_KEY = "tarkov.radar.mapLayers";
const IMG_KEY = "tarkov.radar.mapImg"; // "0" = 지도 그림 끔
const HOLD_KEY = "tarkov.radar.mapHold"; // "1" = 화면 잠금(새 스크린샷이 와도 보던 화면 유지)
// tarkov.dev 층 이름 → 한국어(한국어 UI 일 때만)
const FLOOR_KO = {
    "2nd Floor": "2층", "3rd Floor": "3층", "4th Floor": "4층", "5th Floor": "5층", "Second Level": "2층",
    Underground: "지하", Tunnels: "터널", Bunkers: "벙커", Garage: "주차장", Technical: "기술층",
};
const FLOOR_RU = {
    "2nd Floor": "2-й этаж", "3rd Floor": "3-й этаж", "4th Floor": "4-й этаж", "5th Floor": "5-й этаж", "Second Level": "2-й этаж",
    Underground: "Подвал", Tunnels: "Тоннели", Bunkers: "Бункеры", Garage: "Паркинг", Technical: "Техэтаж",
};
/** 내 높이·위치로 층 고르기 — extents 의 높이 범위 안이고(구역이 있으면 그 사각형 안) 처음 맞는 층. 없으면 null(지상) */
const floors = new WeakMap();
function autoFloor(layers, x, y, z) {
    if (!Array.isArray(layers)) return null;
    let resolver = floors.get(layers);
    if (!resolver) {
        resolver = new (rustUi().FloorResolver)(layers);
        floors.set(layers, resolver);
    }
    return resolver.find(x, y, z) ?? null;
}
const SPAN_MIN = 30;
const SPAN_MAX = 4000;
const DIM = 0.45;
export const SCAV_COLOR = extractFactionTheme("scav").badge;
export const DEFAULT_LAYERS = { pmc: true, transits: true, quests: true, documents: false, qarrows: true, hazards: true, spawns: false, pmcSpawns: true, pmcThreat: true, cult: false, locks: false, entrances: true, untar: true, untarSpawns: true, trail: true, names: true, btr: false, switches: false };
// 11-18 루팅 계획은 1.3.3 에서 뺀다(사용자 결정) — 버튼·지도 위 경로·스폰 자동 표시·'계획에 추가'·레이드 준비의 계획 칸을 숨긴다.
// 코드와 이 PC 에 저장된 계획은 그대로 — 다음 업데이트에서 true 로 바꾸면 돌아온다.
const PLAN_ON = false;
// 11-18 내 라벨(지도에 내가 다는 이름표)도 1.3.3 에서 뺀다(사용자 결정) — 버튼을 숨기고 저장된 라벨을 읽지 않는다(지우지는 않음).
// 구역 이름표(한·영·러)는 그대로. 다음 업데이트에서 true 로 바꾸면 돌아온다.
const LABEL_ON = false;
// 11-18 루팅 상자 층은 아이콘을 완성해 다음 버전에 낸다(사용자 결정) — 그 전까지 층 버튼·묶음 줄·지도 위 아이콘을 숨긴다.
// 이 PC 에 저장된 묶음 선택은 지우지 않는다.
const LOOT_ON = true;
// 11-18 잠긴 문의 '문 근처 상자' 수는 방 안 파밍 종류를 정확히 가릴 근거가 생기기 전까지 내지 않는다(사용자 결정). 열쇠 이름은 그대로.
const LOCK_LOOT_ON = false;
// 11-20 통계: 지도 표시 칩을 켠 횟수를 칩마다(하루 요약). 합계 mly 는 예전 값과 비교하려고 그대로 둔다
const CHIP_STAT = {
    pmc: "mlp", scav: "mls", transit: "mlt", quest: "mlq", hazard: "mlh", spawn: "mlb",
    lock: "mlk", mykeys: "mlm", trail: "mlr", names: "mln", img: "mli", btr: "mlv",
};
const FRIEND_DIM_MS = 5 * 60 * 1000; // 5분 넘으면 흐리게
const FRIEND_HIDE_MS = 30 * 60 * 1000; // 30분 넘으면 숨김
const FRIEND_FLASH_MS = 2000; // 새 위치는 2초 반짝임
export function friendAgo(ms, t) {
    const sec = Math.max(0, Math.floor(ms / 1000));
    if (sec < 60)
        return (t.partyAgoSec ?? "{n}s").replace("{n}", String(sec));
    if (sec < 3600)
        return (t.radarAgoMin ?? "{n}m").replace("{n}", String(Math.floor(sec / 60)));
    return (t.radarAgoHour ?? "{n}h").replace("{n}", String(Math.floor(sec / 3600)));
}
const floorMemo = {}; // 맵별 층 선택(세션 동안)
// 11-08 레이드 로딩 화면에서 맵을 알면(로그) 지도 문서를 캐시에 넣고 배경 그림을 받아 디코드해 둔다 — 첫 스크린샷·지도 열기 때
// 바로 그리게. 그림은 사이드카가 Cache-Control 1일로 주므로 <image href> 가 같은 주소를 다시 받지 않는다.
let warmImg = null; // 디코드가 끝나기 전에 GC 되지 않게 붙잡아 둔다
// 12-04 '내 탈출구만'을 새로 읽은 목록마다 한 번 켠다(아래 RadarMap) — 패널이 다시 만들어져도 같은 목록엔 다시 켜지 않게 모듈에 둔다
let exitsAppliedFor = null;
export function prefetchMap(slug, lang, mode = "regular") {
    const warm = (d) => {
        if (!d.img)
            return;
        const url = `${ENGINE_API}${d.img.url}`;
        if (warmImg?.src === url)
            return; // 같은 맵을 이미 데워 둠
        const im = new Image();
        im.src = url;
        warmImg = im;
        im.decode?.().catch(() => { });
    };
    void rustUi().map_document(ENGINE_API, slug, lang, mode).then(warm).catch(() => {});
}
/** Fit the entire map, including the background when visible. */
function fitViewOf(doc, showImg, box) {
    if (!doc?.bounds)
        return null;
    const b = { ...doc.bounds };
    if (doc.img && showImg) {
        // 지도 그림까지 다 보이게
        for (const [bx, bz] of doc.img.bounds) {
            b.minx = Math.min(b.minx, bx);
            b.maxx = Math.max(b.maxx, bx);
            b.minz = Math.min(b.minz, bz);
            b.maxz = Math.max(b.maxz, bz);
        }
    }
    const spanM = Math.max(b.maxx - b.minx, b.maxz - b.minz, 50) * 1.08;
    return { cx: (b.minx + b.maxx) / 2, cz: (b.minz + b.maxz) / 2, s: Math.min(box.w, box.h) / spanM };
}
/** 스위치 종류 → 짧은 이름(11-09 레버·전원 탈출구) */
function swKind(kind, t) {
    return kind === "power" ? t.radarSwPower : kind === "button" ? t.radarSwButton : kind === "console" ? t.radarSwConsole : kind === "urinal" ? t.radarSwUrinal : kind === "pump" ? t.radarSwPump : t.radarSwLever;
}
/** 맵별 90° 회전 설정(↻로 돌린 값) */
function loadMapRot(slug, fallback = 0) {
    if (!slug)
        return fallback;
    try {
        const v = localStorage.getItem(ROT_KEY);
        const all = v ? JSON.parse(v) : {};
        return all[slug] ?? fallback;
    }
    catch {
        return fallback;
    }
}
// 루팅 상자 층(11-13): 묶음별 켜고 끄기 — 기억은 LOOT_KEY
export const LOOT_KEY = "tarkov.radar.lootGroups";
// 이번 레이드 이동 자취(11-13): 스크린샷을 찍을 때마다 내 위치를 쌓는다. 지도 패널을 닫았다 열어도 남게 모듈에 둔다(앱을 끄면 사라짐)
// 11-23 이름표 겹침 판정용 글자 폭 어림 — 한글·한자(U+2E80~)는 글자 크기만큼, 그 밖(영문·키릴)은 좁게. 전엔 모두 5.4px 로 쳐서 한글 이름표가 좁게 잡혔다
const textW = (text, wide, narrow) => [...text].reduce((a, ch) => a + (ch.charCodeAt(0) >= 0x2e80 ? wide : narrow), 0);
const ZONE_NAME_MIN_S = 0.3; // 화면 1m 가 이 px 보다 작게 축소되면 구역 이름표를 숨긴다(작은 지도 전체 보기에서 글자가 겹침)
const PLAN_SEL_KEY = "tarkov.radar.planSel";
export const MY_LABELS_KEY = "tarkov.radar.myLabels"; // 내가 지도에 단 이름표 {맵: [{p: [x, z], text}]}
export const MY_KEYS_KEY = "tarkov.radar.myKeys"; // 내가 가진 열쇠(아이템 id 목록) — 잠긴 문 층의 '내 열쇠만'·계획의 필요한 열쇠 표시
const lockLootText = (l, t) => l ? LOOT_ORDER.filter((g) => l[g]).map((g) => `${lootName(g, t)} ${l[g]}`).join(", ") : ""; // 마지막으로 띄운 루팅 계획 id
export const LOOT_ORDER = ["w", "t", "m", "v", "j", "s", "f", "c", "b", "d"];
export const LOOT_COLOR = { w: "#ff8a65", t: "#4fc3f7", m: "#81c784", v: "#ffd54f", j: "#f48fb1", s: "#4db6ac", f: "#d4e157", c: "#b39ddb", b: "#bcaaa4", d: "#90a4ae" };
const lootName = (g, t) => t[`radarLoot_${g}`] ?? t.radarLayerLoot;
export function loadJson(key, fallback) {
    try {
        const v = localStorage.getItem(key);
        return v ? { ...fallback, ...JSON.parse(v) } : fallback;
    }
    catch {
        return fallback;
    }
}
const SPANS_KEY = "tarkov.radar.mapSpans";
const spanKeyOf = (slug, mini) => (slug ? `${mini ? "m" : "b"}:${slug}` : "");
function loadSpans() {
    try {
        const v = JSON.parse(localStorage.getItem(SPANS_KEY) || "{}");
        return v && typeof v === "object" && !Array.isArray(v) ? v : {};
    }
    catch {
        return {};
    }
}
function loadSpanFor(key) {
    const span = Number(loadSpans()[key]);
    return key && Number.isFinite(span) && span > 0 ? Math.max(SPAN_MIN, Math.min(SPAN_MAX, span)) : null;
}
function saveSpanFor(key, span) {
    if (!key)
        return;
    try {
        const all = loadSpans();
        all[key] = span;
        localStorage.setItem(SPANS_KEY, JSON.stringify(all));
    }
    catch { }
}
/** 맵 문서(좌표·그림 메타) 받기 — 맵·언어별 캐시 */
// mode: 보스·광신도는 PVE 자료가 따로 있다(12-05 시내 콜론타이) — pve 면 그 자료로 받은 문서를 따로 캐시
function useMapDoc(slug, lang, mode = "regular") {
    const gameMode = mode;
    const [doc, setDoc] = viewState(slug ? rustUi().cached_map_document(slug, lang, gameMode) : null);
    const [err, setErr] = viewState(false);
    viewEffect(() => {
        if (!slug) return;
        let dead = false;
        setDoc(rustUi().cached_map_document(slug, lang, gameMode));
        setErr(false);
        rustUi().map_document(ENGINE_API, slug, lang, gameMode).then((document) => {
            if (!dead) setDoc(document);
        }).catch(() => {
            if (!dead) setErr(true);
        });
        return () => { dead = true; };
    }, [slug, lang, gameMode]);
    return { doc, err };
}
function bossCenter(pts) {
    return [pts.reduce((a, p) => a + p[0], 0) / pts.length, pts.reduce((a, p) => a + p[1], 0) / pts.length];
}
const bossAt = (z) => z.at ?? bossCenter(z.pts);
function bossText(z, max = 9) {
    return z.bosses.slice(0, max).map((b) => `${b.name} ${Math.round(b.chance * 100)}%`).join(", ");
}
// 이름표·팝업 문구: "구역 · 보스 n%" — 구역 이름이 없으면(내부 코드) 보스만, 맵 전역이면 '(맵 전역)' 덧붙임
function bossLabel(z, t, max = 9) {
    const body = `${z.name ? z.name + " · " : ""}${bossText(z, max)}`;
    const tail = [z.anywhere ? t.radarBossAnywhere : "", z.note === "night" ? t.radarNightOnly : z.note === "lv21" ? t.radarLv21Only : ""].filter(Boolean).join(" · ");
    return tail ? `${body} (${tail})` : body;
}
function hazardPt(h) {
    if (h.p)
        return h.p;
    if (h.outline.length) {
        const x = h.outline.reduce((a, q) => a + q[0], 0) / h.outline.length;
        const z = h.outline.reduce((a, q) => a + q[1], 0) / h.outline.length;
        return [x, 0, z];
    }
    return null;
}
export function RadarMap({ data, lang, t, showScav, onToggleScav, layers, onToggleLayer, hiddenQuests, arrowFocusIds, onToggleArrowFocus, onClearArrowFocus, size, fixed, highlightKey, keySpawnGroups = [], bigMe, mini, mapAlpha = 1, friends, partyQuests, showQuestContent, referencePoint, onReference, onSize, sizeRange, width, onWidth, widthRange, onSizeReset, extraTools, partyPanel, hideBottom, onToggleBottom, hideSide, onToggleSide, mapAge, onMapClose, autoShot, onToggleAutoShot }) {
    const ts = useMapTextScale(); // 11-22 지도 글자 배율(1 = 100%)
    // 친구 경과 시간·반짝임·흐림 — 그릴 때마다 지금 시각으로 계산하고, 친구가 있으면 1초마다 다시 그린다
    // (시각을 상태로 들고 있으면 처음 그린 시각에 멈춘 채 시작해 '12초 전'이 '8초 전'으로 나왔다 — 11-05 시험에서 발견)
    const [, setTick] = viewState(0);
    const nowMs = Date.now();
    const hasFriends = !!friends?.length;
    const showPmcThreat = layers.pmcThreat && data.raid_side === "pmc";
    const liveClock = data.raid?.state === "raid";
    viewEffect(() => {
        if (!hasFriends && !liveClock)
            return;
        const iv = window.setInterval(() => setTick((n) => n + 1), 1000);
        return () => window.clearInterval(iv);
    }, [hasFriends, liveClock]);
    const slug = data.map?.id ?? null;
    const documentSpawns = battlePassDocumentsForMap(slug);
    const { doc, err } = useMapDoc(slug, lang, data.quest_mode ?? data.setting_mode ?? "regular");
    const localDocumentSpawns = doc?.slug === slug ? doc?.bp_docs : undefined;
    const pmcSpawns = viewMemo(() => clusterPmcSpawns(doc?.spawns), [doc?.spawns]);
    const [findOpen, setFindOpen] = viewState(false);
    const [findQuery, setFindQuery] = viewState("");
    const [findResults, setFindResults] = viewState([]);
    const [findIds, setFindIds] = viewState(() => loadSavedLootIds(localStorage));
    const [findPicks, setFindPicks] = viewState([]);
    const [hideFindCaches, setHideFindCaches] = viewState(() => loadHideCaches(localStorage));
    const [minFindPct, setMinFindPct] = viewState(() => loadMinLootPct(localStorage));
    viewEffect(() => {
        if (!findIds.length) {
            setFindPicks([]);
            return;
        }
        let stop = false;
        rustUi().system_json(ENGINE_API, "loot_search", { ids: findIds, lang, map: slug })
            .then((d) => {
            if (!stop && d?.items)
                setFindPicks(d.items);
        })
            .catch(() => { });
        return () => {
            stop = true;
        };
    }, [findIds, slug, lang]);
    viewEffect(() => {
        const trimmed = findQuery.trim();
        if (!findOpen || trimmed.length < 2) {
            setFindResults([]);
            return;
        }
        let stop = false;
        const tid = window.setTimeout(() => {
            rustUi().system_json(ENGINE_API, "loot_search", { query: trimmed, lang, map: slug })
                .then((d) => {
                if (!stop && d?.items)
                    setFindResults(d.items);
            })
                .catch(() => { });
        }, 180);
        return () => {
            stop = true;
            window.clearTimeout(tid);
        };
    }, [findQuery, findOpen, slug, lang]);
    const toggleFindPick = (id) => {
        setFindIds((prev) => {
            const next = prev.includes(id) ? prev.filter((pick) => pick !== id) : [...prev, id];
            saveLootIds(localStorage, next);
            return next;
        });
    };
    const clearFindLoot = () => {
        setFindIds([]);
        setFindPicks([]);
        saveLootIds(localStorage, []);
    };
    const toggleHideCaches = () => {
        setHideFindCaches((prev) => {
            const next = !prev;
            saveHideCaches(localStorage, next);
            return next;
        });
    };
    const changeMinFindPct = (pct) => {
        setMinFindPct(pct);
        saveMinLootPct(localStorage, pct);
    };
    const excludedFindKinds = hideFindCaches ? CACHE_CONTAINER_KEYS : undefined;
    const { kindHits } = viewMemo(() => matchLootContainers(findPicks, excludedFindKinds, minFindPct), [findPicks, excludedFindKinds, minFindPct]);
    const [showImg, setShowImg] = viewState(() => localStorage.getItem(IMG_KEY) !== "0");
    const [lootG, setLootG] = viewState(() => ({ ...LOOT_DEFAULT, ...loadJson(LOOT_KEY, LOOT_DEFAULT) })); // 새로 생긴 묶음은 기본값으로
    const [richLooseMin, setRichLooseMin] = viewState(() => loadRichLooseMin(localStorage));
    // 루팅 계획(11-13): 이 PC 에만 저장. planId = 지금 띄운 계획, planDone = 이번 레이드에 지난 지점
    const [plans, setPlans] = viewState(loadPlans);
    const [planOpen, setPlanOpen] = viewState(false);
    // 내 라벨(11-13): 🏷 를 켜고 지도를 누르면 그 자리에 이름을 단다. 이 PC 에만 저장
    const [myLabels, setMyLabels] = viewState(() => (LABEL_ON ? loadJson(MY_LABELS_KEY, {}) : {}));
    const [labelMode, setLabelMode] = viewState(false);
    const [sizeEdit, setSizeEdit] = viewState(false); // 지도 크기 손잡이를 띄운 중
    // 손잡이 끌기: 시작 위치·크기를 기억하고, 움직이는 동안 화면 그리기마다 한 번만 적용한다
    const resizeRef = viewRef(null);
    const [shownW, setShownW] = viewState(null); // 숫자 표시용(실제 지도 칸 폭)
    const clamp = (v, r) => (r ? Math.round(Math.max(r[0], Math.min(Math.max(r[0], r[1]), v))) : Math.round(v));
    const onHandleDown = (edge) => (e) => {
        e.stopPropagation();
        e.preventDefault();
        const box = wrapRef.current?.getBoundingClientRect();
        if (!box)
            return;
        resizeRef.current = { edge, x: e.clientX, y: e.clientY, w: box.width, h: box.height, raf: 0, nx: e.clientX, ny: e.clientY };
        e.target.setPointerCapture?.(e.pointerId);
    };
    const onHandleMove = (e) => {
        const r = resizeRef.current;
        if (!r)
            return;
        e.stopPropagation();
        r.nx = e.clientX;
        r.ny = e.clientY;
        if (r.raf)
            return;
        r.raf = requestAnimationFrame(() => {
            const cur = resizeRef.current;
            if (!cur)
                return;
            cur.raf = 0;
            if (cur.edge !== "b" && onWidth) {
                const w = clamp(cur.w + (cur.nx - cur.x), widthRange);
                onWidth(w);
                setShownW(w);
            }
            if (cur.edge !== "r" && onSize)
                onSize(clamp(cur.h + (cur.ny - cur.y), sizeRange));
        });
    };
    const onHandleUp = (e) => {
        const r = resizeRef.current;
        if (!r)
            return;
        e.stopPropagation();
        if (r.raf)
            cancelAnimationFrame(r.raf);
        resizeRef.current = null;
        setShownW(null);
    };
    const [labelDraft, setLabelDraft] = viewState(null);
    const saveLabels = (n) => {
        setMyLabels(n);
        try {
            localStorage.setItem(MY_LABELS_KEY, JSON.stringify(n));
        }
        catch {
            /* 저장 실패는 무시 */
        }
    };
    const [manualKeys, setManualKeys] = viewState(() => {
        try {
            const v = JSON.parse(localStorage.getItem(MY_KEYS_KEY) || "[]");
            return Array.isArray(v) ? v.filter((x) => typeof x === "string") : [];
        }
        catch {
            return [];
        }
    });
    const [myKeysOnly, setMyKeysOnly] = viewState(false);
    const keyMode = questModeKey(data.quest_mode ?? data.setting_mode ?? "regular");
    const autoKeyStore = "tarkov.radar.questKeysByMode";
    const offKeyStore = "tarkov.radar.myKeysOffByMode";
    const [autoByMode, setAutoByMode] = viewState(() => loadJson(autoKeyStore, {}));
    const [offByMode, setOffByMode] = viewState(() => loadJson(offKeyStore, {}));
    const questKeys = data.quest_keys ?? autoByMode[keyMode] ?? [];
    const offKeys = offByMode[keyMode] ?? [];
    const myKeys = [...new Set([...manualKeys, ...questKeys.filter((id) => !offKeys.includes(id))])];
    const persistKeys = (key, value) => {
        try { localStorage.setItem(key, JSON.stringify(value)); } catch { }
        return value;
    };
    viewEffect(() => {
        if (!Array.isArray(data.quest_keys)) return;
        setAutoByMode((old) => persistKeys(autoKeyStore, { ...old, [keyMode]: data.quest_keys }));
        setOffByMode((old) => persistKeys(offKeyStore, { ...old, [keyMode]: (old[keyMode] ?? []).filter((id) => data.quest_keys.includes(id)) }));
    }, [keyMode, JSON.stringify(data.quest_keys)]);
    viewEffect(() => {
        const syncKeys = (event) => {
            if (event.key === MY_KEYS_KEY) setManualKeys(loadJson(MY_KEYS_KEY, []));
            if (event.key === autoKeyStore) setAutoByMode(loadJson(autoKeyStore, {}));
            if (event.key === offKeyStore) setOffByMode(loadJson(offKeyStore, {}));
        };
        window.addEventListener("storage", syncKeys);
        return () => window.removeEventListener("storage", syncKeys);
    }, []);
    const toggleMyKey = (id) => {
        if (myKeys.includes(id)) {
            if (manualKeys.includes(id)) setManualKeys((old) => persistKeys(MY_KEYS_KEY, old.filter((key) => key !== id)));
            if (questKeys.includes(id)) setOffByMode((old) => persistKeys(offKeyStore, { ...old, [keyMode]: [...new Set([...(old[keyMode] ?? []), id])] }));
        } else if (questKeys.includes(id)) {
            setOffByMode((old) => persistKeys(offKeyStore, { ...old, [keyMode]: (old[keyMode] ?? []).filter((key) => key !== id) }));
        } else {
            setManualKeys((old) => persistKeys(MY_KEYS_KEY, [...old, id]));
        }
        stat("mky");
    };
    const [planId, setPlanIdState] = viewState(() => localStorage.getItem(PLAN_SEL_KEY) || null);
    const setPlanId = (id) => {
        if (id !== planId)
            setPlanDone(new Set()); // 11-17 다른 계획으로 바꾸면 '지남' 표시를 비운다 — 순번만 기억해 새 계획의 같은 순번이 지난 것으로 보였다
        setPlanIdState(id);
        try {
            localStorage.setItem(PLAN_SEL_KEY, id ?? "");
        }
        catch {
            /* 저장 실패는 무시 */
        }
    };
    const [planDone, setPlanDone] = viewState(() => new Set());
    const planAutoRef = viewRef("");
    const upPlans = (fn) => setPlans((o) => {
        const n = fn(o);
        savePlans(n);
        return n;
    });
    const toggleLoot = (g) => setLootG((o) => {
        const n = { ...o, [g]: !o[g] };
        try {
            localStorage.setItem(LOOT_KEY, JSON.stringify(n));
        }
        catch {
            /* 저장 실패는 무시 */
        }
        return n;
    });
    const changeRichLooseMin = (next) => {
        setRichLooseMin(next);
        saveRichLooseMin(localStorage, next);
        if (!lootG.loose) {
            setLootG((o) => {
                if (o.loose)
                    return o;
                const n = { ...o, loose: true };
                try {
                    localStorage.setItem(LOOT_KEY, JSON.stringify(n));
                }
                catch { }
                return n;
            });
        }
    };
    const handleLootControl = (event) => {
        switch (event.kind) {
            case "toggle_layer":
                stat("lto");
                toggleLoot(event.id);
                break;
            case "minimum_price":
                changeRichLooseMin(event.value);
                break;
            case "query":
                setFindQuery(event.value);
                break;
            case "close_search":
                setFindOpen(false);
                break;
            case "toggle_pick":
                toggleFindPick(event.id);
                break;
            case "clear_picks":
                clearFindLoot();
                break;
            case "toggle_caches":
                toggleHideCaches();
                break;
            case "minimum_chance":
                changeMinFindPct(event.value);
                break;
        }
    };
    const [myExitsOnly, setMyExitsOnly] = viewState(() => {
        try {
            return localStorage.getItem("tarkov.radar.myExitsOnly") !== "0";
        }
        catch {
            return true;
        }
    });
    const toggleMyExits = () => setMyExitsOnly((v) => {
        try {
            localStorage.setItem("tarkov.radar.myExitsOnly", v ? "0" : "1");
        }
        catch { }
        return !v;
    });
    // 12-04 사용자 'O 누르고 스크린샷을 아무리 찍어도 적용이 안 되고 버튼을 눌러야만 됨': 예전에 한 번 끈 칩이 저장돼(tarkov.radar.myExitsOnly=0)
    // 그 뒤 모든 레이드에서 읽은 목록이 걸러지지 않았다. 탈출구 목록을 찍는 것 자체가 '내 탈출구만 보기' 요청이므로, 목록을 새로 읽을 때마다
    // (레이드·목록이 바뀔 때) 칩을 켠다. 그 뒤 같은 목록에서 직접 끈 것은 그대로 둔다.
    const exitsKey = data.my_exits && data.my_exits.length ? `${data.raid_ts ?? ""}|${data.my_exits.join("|")}` : "";
    viewEffect(() => {
        if (!exitsKey || exitsAppliedFor === exitsKey)
            return;
        exitsAppliedFor = exitsKey;
        setMyExitsOnly(true);
        try {
            localStorage.setItem("tarkov.radar.myExitsOnly", "1");
        }
        catch { }
    }, [exitsKey]);
    // "auto" | "base" | 층 그룹 id. 조회(F2) 뒤 지도를 다시 열면 패널이 새로 만들어지므로 맵별 선택을 모듈 메모리에 둔다(앱 켜 있는 동안)
    const [floor, setFloorState] = viewState(() => (slug && floorMemo[slug]) || "auto");
    const setFloor = (f) => {
        setFloorState(f);
        if (slug)
            floorMemo[slug] = f;
    };
    // 11-29 층 칩을 마우스로 바꾼 횟수(하루 요약 mfc, '자동'↔손 선택 포함·이미 켜진 칩 다시 누름은 안 셈) — 단축키 mfk 와 비교 기준(통계 세션)
    const pickFloorChip = (f) => {
        if (f !== floor)
            stat("mfc");
        setFloor(f);
    };
    const toggleImg = () => {
        setShowImg((v) => {
            try {
                localStorage.setItem(IMG_KEY, v ? "0" : "1");
            }
            catch { }
            return !v;
        });
    };
    // 기본 회전 = tarkov.dev 지도 그림 방향(coordinateRotation, /radar 의 map.rot) — 사용자가 ↻로 돌린 값이 있으면 그걸로
    const defRot = data.map?.rot ?? 0;
    const [rot, setRot] = viewState(() => loadMapRot(slug, defRot));
    const spanKey = spanKeyOf(slug, mini);
    const spanKeyRef = viewRef(spanKey);
    spanKeyRef.current = spanKey;
    const [savedSpan, setSavedSpan] = viewState(() => loadSpanFor(spanKey));
    const { playerSpan, overviewScale } = defaultMapZoom(doc?.slug === slug ? doc : null);
    const span = savedSpan ?? playerSpan;
    const wrapRef = viewRef(null);
    const [box, setBox] = viewState({ w: 300, h: size });
    // 보기: null = 내 위치 중심(기억한 배율) · 값 = 끌거나 '전체'로 옮긴 중심과 축척(px/m)
    const [view, setView] = viewState(null);
    // en = 탈출구의 게임 표기(영어) — 표시 이름이 한국어로 바뀐 것만(12-01, 게임 한국어판은 탈출구 이름을 영어로 보여 줌)
    const [arrowPickOpen, setArrowPickOpen] = viewState(false);
    const [sel, setSel] = viewState(null);
    const dragRef = viewRef(null);
    const movedRef = viewRef(false); // 끌고 난 뒤 따라오는 click 은 선택으로 치지 않는다
    const [dragging, setDragging] = viewState(false);
    // 화면 잠금(타르코프 도서관 '자동 이동 잠금' 벤치마킹 11-04): 퀘스트 목표 쪽을 보다가 스크린샷을 찍어도 화면이 내 위치로 튀지 않게
    const [hold, setHold] = viewState(() => localStorage.getItem(HOLD_KEY) === "1");
    const holdRef = viewRef(hold);
    holdRef.current = hold;
    const toggleHold = () => setHold((h) => {
        try {
            localStorage.setItem(HOLD_KEY, h ? "0" : "1");
        }
        catch { }
        return !h;
    });
    // 직전에 보이던 화면(맵 id 와 함께). 새 스크린샷 효과보다 늦게 갱신돼야 '바뀌기 전' 화면이 남는다 — 아래 v 계산 뒤 효과에서 갱신
    const lastVRef = viewRef(null);
    // 맵이 바뀌면 회전·보기 초기화
    viewEffect(() => {
        setRot(loadMapRot(slug, defRot));
        setView(null);
        setSel(null);
        setFloorState((slug && floorMemo[slug]) || "auto");
        const saved = loadSpanFor(spanKey);
        setSavedSpan(saved);
        if (saved != null)
            stat("mzr"); // 하루 요약: 그 맵에 기억한 배율로 지도를 시작
    }, [spanKey]);
    const me = data.shot;
    const myY = me?.y ?? 0;
    const plan = PLAN_ON ? plans.find((p) => p.id === planId && p.map === slug) ?? null : null;
    const hereGroup = me && data.map_source === "log" ? nearestGroup(doc?.spawn_groups, me.x, me.z) : null;
    // 레이드가 바뀌면 지난 지점을 비우고, 그 레이드의 첫 위치가 스폰 무리 근처면 거기 붙여 둔 계획을 띄운다
    const raidKey = `${slug ?? ""}|${data.raid_ts ?? ""}`;
    const trail = rustUi().route_trail(raidKey, me?.x, me?.z, data.map_source === "log");
    const ownSpawn = viewRef(null);
    const livePmcMap = liveClock && data.map_source === "log" && data.raid_side === "pmc";
    const shotElapsed = me && data.raid_started_ts != null ? me.ts - data.raid_started_ts : null;
    if (ownSpawn.current?.raidKey !== raidKey)
        ownSpawn.current = null;
    if (livePmcMap && !ownSpawn.current && shotElapsed != null && shotElapsed >= 0 && shotElapsed <= PMC_SPAWN_CAPTURE_WINDOW_SEC)
        ownSpawn.current = { raidKey, position: me };
    const ownSpawnAnchor = ownSpawn.current?.position ?? null;
    const showNearbySpawns = livePmcMap && shotElapsed != null && shotElapsed >= 0 && (layers.pmcSpawns || showPmcThreat);
    const threatElapsed = showNearbySpawns ? nowMs / 1000 - data.raid_started_ts : null;
    const nearbySpawns = viewMemo(() => {
        if (!showNearbySpawns)
            return [];
        return computePmcThreats({ me, pmcSpawns, ownAnchor: ownSpawnAnchor, elapsedSec: threatElapsed });
    }, [showNearbySpawns, me?.x, me?.y, me?.z, ownSpawnAnchor, pmcSpawns, threatElapsed]);
    const showSpawnCatalog = !liveClock || data.map_source === "manual" || data.raid_side === "scav";
    const visiblePmcSpawns = showSpawnCatalog ? pmcSpawns : nearbySpawns;
    // 남은 레이드 시간(초) 어림: PMC 는 처음부터 들어가므로 '맵 로딩 시각 + 맵 레이드 길이'. 스캐브는 중간 투입이라 알 수 없다(null → 직접 입력)
    const clock = data.raid?.state === "raid" ? data.raid_clock : null;
    const exactLeft = clock?.end != null ? Math.round(clock.end - nowMs / 1000) : null;
    const raidLeft = data.raid?.state !== "raid" ? null : clock
        ? (exactLeft > 0 && exactLeft <= (clock.total ?? 10800) ? exactLeft : null)
        : (rustUi().raid_remaining(data.raid_side ?? "", data.raid_started_ts, doc?.raid_min, nowMs / 1000) ?? null);
    const btrModel = layers.btr && data.map_source === "log" ? doc?.btr_model : null;
    const btrElapsed = raidLeft != null && btrModel ? (clock?.total ?? btrModel.minutes * 60) - raidLeft : null;
    const btrStart = clock?.end != null ? clock.end - (clock.total ?? btrModel?.minutes * 60) : null;
    const btrSync = btrModel && btrStart != null ? syncRoutes(btrModel, (clock.btr_dep ?? []).map((ts) => ts - btrStart)) : null;
    const btrPredictions = btrModel && btrElapsed != null && btrElapsed >= 0 ? btrGuesses(btrModel, btrElapsed, 12, btrSync) : [];
    const btrRanges = btrModel && btrElapsed != null && btrElapsed >= 0 ? btrModel.routes.flatMap((route, i) => {
        if (btrSync?.[i] === false) return [];
        const guess = guessRoute(btrModel, route, btrElapsed, btrSync?.[i]);
        return guess ? [btrRange(btrModel, route, btrElapsed, guess.err, btrSync?.[i])] : [];
    }) : [];
    viewEffect(() => {
        setPlanDone(new Set());
    }, [raidKey]);
    viewEffect(() => {
        if (!me || data.map_source !== "log" || !doc?.spawn_groups || planAutoRef.current === raidKey)
            return;
        planAutoRef.current = raidKey; // 레이드마다 한 번만(첫 위치 기준)
        const g = nearestGroup(doc.spawn_groups, me.x, me.z);
        const hit = g && plans.find((p) => p.map === slug && p.spawn === g.id);
        if (hit) {
            stat("plz"); // 스폰 자리로 계획이 자동으로 뜸
            setPlanId(hit.id);
        }
    }, [me?.id, doc, raidKey]);
    viewEffect(() => {
        if (!me || !plan)
            return;
        const hit = rustUi().route_reached_indices(plan, me.x, me.z, [...planDone], PLAN_REACH_M);
        if (hit.length)
            setPlanDone((o) => new Set([...o, ...hit]));
    }, [me?.id, plan]);
    const addStop = (p, name) => {
        if (!slug)
            return;
        stat("pla");
        if (plan)
            upPlans((o) => o.map((x) => (x.id === plan.id ? { ...x, stops: [...x.stops, { p, name }] } : x)));
        else {
            const np = { id: newPlanId(), map: slug, name: "", spawn: null, stops: [{ p, name }] };
            upPlans((o) => [...o, np]);
            setPlanId(np.id);
        }
    };
    const heading = me?.heading ?? null;
    // 새 스크린샷(위치가 바뀜) → 미니맵답게 내 위치로 돌아온다. 확대 배율(span)은 그대로.
    // 화면 잠금이면 보던 화면을 그대로 둔다 — 내 위치를 따라가던 중(view=null)이어도 바뀌기 전 화면에 고정. 맵이 바뀐 경우는 예외(옛 맵 좌표라 의미 없음)
    viewEffect(() => {
        if (!holdRef.current) {
            setView(null);
            return;
        }
        const last = lastVRef.current;
        setView((cur) => cur ?? (last && last.slug === slug ? last.v : null));
    }, [me?.x, me?.z]);
    viewEffect(() => {
        const el = wrapRef.current;
        if (!el)
            return;
        const read = () => setBox({ w: el.clientWidth || 300, h: el.clientHeight || size });
        const ro = new ResizeObserver(read);
        ro.observe(el);
        read();
        return () => ro.disconnect();
    }, [size]);
    // Before the player position is known, start near the map centre.
    const baseView = viewMemo(() => {
        if (!me) {
            const overview = fitViewOf(doc, showImg, box);
            return overview && { ...overview, s: overview.s * overviewScale };
        }
        return { cx: me.x, cz: me.z, s: Math.min(box.w, box.h) / span };
    }, [me?.x, me?.z, box.w, box.h, span, doc, showImg, overviewScale]);
    const v = view ?? baseView;
    viewEffect(() => {
        lastVRef.current = { slug, v };
    });
    // 실제 회전(세계를 반시계로 eff 만큼): 고정이면 맵별 90° 값, 아니면 바라보는 쪽이 위.
    // toScreen 은 방위 β 인 대상을 화면 각 β − eff(위에서 시계 방향)에 놓으므로, 바라보는 쪽(β = heading)이 위(0)가 되려면 eff = heading.
    // 내 화살표도 같은 식으로 heading − eff. (전엔 −heading / heading + eff 로 써서 바라보는 쪽 위 모드가 거울상, 90°·270° 회전에서 화살표가 반대였다)
    const headingUp = !fixed && heading != null;
    const eff = headingUp ? heading : rot;
    const viewport = v && { cx: v.cx, cz: v.cz, scale: v.s, width: box.w, height: box.h, rotation: eff };
    // 게임 좌표 → 화면. 회전은 중심 기준으로 먼저 돌린다.
    const toScreen = (gx, gz) => {
        if (!v)
            return { x: 0, y: 0 };
        const dx = gx - v.cx;
        const dz = gz - v.cz;
        const a = (eff * Math.PI) / 180;
        const rx = dx * Math.cos(a) - dz * Math.sin(a);
        const rz = dx * Math.sin(a) + dz * Math.cos(a);
        return { x: box.w / 2 + rx * v.s, y: box.h / 2 - rz * v.s };
    };
    const fit = () => {
        const f = fitViewOf(doc, showImg, box);
        if (f)
            setView(f);
    };
    const centerMe = () => setView(null);
    const rotate = () => {
        const r = (rot + 90) % 360;
        setRot(r);
        if (slug) {
            const all = loadJson(ROT_KEY, {});
            all[slug] = r;
            try {
                localStorage.setItem(ROT_KEY, JSON.stringify(all));
            }
            catch { }
        }
    };
    // 휠 확대(커서 위치 고정). 기본 wheel 이벤트에서 카드가 함께 스크롤되지 않게
    // 네이티브 리스너를 non-passive 로 단다.
    const viewportRef = viewRef(viewport);
    viewportRef.current = viewport;
    const navigation = viewRef(null);
    viewEffect(() => {
        let active = true;
        void loadWebUi().then((module) => {
            if (active)
                navigation.current = module;
        }).catch((error) => console.error("Could not load Rust map navigation", error));
        return () => {
            active = false;
        };
    }, []);
    viewEffect(() => {
        const el = wrapRef.current;
        if (!el)
            return;
        const onWheel = (event) => {
            if (event.target?.closest?.(".radar-sizeedit, .radar-rh, .radar-party-popup, .radar-layer-panel") || !viewportRef.current || !navigation.current)
                return;
            event.preventDefault();
            const bounds = el.getBoundingClientRect();
            const zoom = navigation.current.map_zoom(viewportRef.current, event.clientX - bounds.left, event.clientY - bounds.top, event.deltaY < 0, SPAN_MIN, SPAN_MAX);
            setView(zoom.view);
            setSavedSpan(zoom.span);
            saveSpanFor(spanKeyRef.current, zoom.span);
        };
        el.addEventListener("wheel", onWheel, { passive: false });
        return () => el.removeEventListener("wheel", onWheel);
    }, []);
    const onDown = (e) => {
        if (!v)
            return;
        dragRef.current = { x: e.clientX, y: e.clientY, cx: v.cx, cz: v.cz, moved: false };
        movedRef.current = false;
        e.target.setPointerCapture?.(e.pointerId);
    };
    const onMove = (e) => {
        const d = dragRef.current;
        if (!d || !viewport || !navigation.current)
            return;
        const dx = e.clientX - d.x;
        const dy = e.clientY - d.y;
        if (!d.moved && Math.hypot(dx, dy) < 3)
            return;
        d.moved = true;
        movedRef.current = true;
        setDragging(true);
        setView(navigation.current.map_pan(viewport, d.cx, d.cz, dx, dy));
    };
    const onUp = () => {
        dragRef.current = null;
        setDragging(false);
    };
    // 여러 점이 다 보이게 중심·축척 맞추기(스위치 탈출구). 로그 맵이면 내 위치도 함께
    const fitTo = (pts, withMe = true) => {
        const all = pts.slice();
        if (withMe && me && data.map_source !== "manual")
            all.push([me.x, me.z]);
        if (!all.length)
            return;
        const xs = all.map((p) => p[0]);
        const zs = all.map((p) => p[1]);
        const [x0, x1, z0, z1] = [Math.min(...xs), Math.max(...xs), Math.min(...zs), Math.max(...zs)];
        const spanM = Math.max(x1 - x0, z1 - z0, 80) * 1.35;
        setView({ cx: (x0 + x1) / 2, cz: (z0 + z1) / 2, s: Math.min(box.w, box.h) / spanM });
    };
    const pick = (s) => {
        if (movedRef.current)
            return; // 끌기 끝의 click
        setSel(s);
        // 레버·전원 탈출구를 누르면 탈출구와 스위치가 한 화면에 들어오게(세관 ZB-1013 의 레버는 150m 넘게 떨어져 있다)
        if (s?.sw?.length) {
            stat("sws"); // 하루 요약: 스위치 탈출구를 눌러 스위치를 본 횟수
            fitTo([[s.p[0], s.p[2]], ...s.sw.map((w) => [w.p[0], w.p[2]])], false);
        }
    };
    const onSvgClick = (e) => {
        if (labelMode && viewport && navigation.current && !movedRef.current) {
            const bounds = e.currentTarget.getBoundingClientRect();
            if (bounds.width > 0 && bounds.height > 0) {
                const p = navigation.current.map_label_position(viewport, (e.clientX - bounds.left) * box.w / bounds.width, (e.clientY - bounds.top) * box.h / bounds.height);
                setLabelDraft({ p, text: "" });
            }
            return;
        }
        if (!e.target.closest("g:not([data-wasm-host])"))
            pick(null); // 빈 곳 클릭 → 선택 해제
    };
    const dist = (p) => (me ? Math.hypot(p[0] - me.x, p[2] - me.z) : 0);
    // 다른 층 흐리게: 층 구역 정보가 있는 맵은 내 층과 대상의 층(autoFloor)이 다를 때만. 층 정보가 없는 맵은
    // 높이 차로 판단하면 야외 지형 고저차에도 걸려 멀쩡한 탈출구가 흐려지므로 아예 안 흐린다.
    const floorLayers = doc?.img?.layers ?? [];
    const point = referencePoint && doc?.slug === referencePoint.map && slug === referencePoint.map ? referencePoint : null;
    const lastPoint = viewRef(null);
    viewEffect(() => {
        if (!point) {
            lastPoint.current = null;
            return;
        }
        if (lastPoint.current === point)
            return;
        lastPoint.current = point;
        const [x, y, z] = point.p;
        setView({ cx: x, cz: z, s: Math.min(box.w, box.h) / 145 });
        if (floorLayers.length)
            setFloor(autoFloor(floorLayers, x, y, z) ?? "base");
        setSel({ name: point.name, p: point.p });
    }, [point, box.w, box.h, doc?.img]); // Run once per selected reference point.
    const myFloor = me && floorLayers.length ? autoFloor(floorLayers, me.x, me.y, me.z) : null;
    const viewFloor = floor === "auto" ? myFloor : floor === "base" ? null : floor;
    const op = (x, y, z) => floorLayers.length && autoFloor(floorLayers, x, y, z) !== viewFloor ? DIM : 1;
    // 11-06 사용자: '퀘스트가 몇 층이든 같은 자리에 똑같이 보여 헷갈린다' → 퀘스트는 **보고 있는 층**(자동 = 내 층, 칩으로 고르면 그 층)
    // 기준: 그 층 것은 또렷이, 다른 층 것은 많이 흐리게 + 층 이름 표시, 누르면 그 층으로 바꾼다. 층 구역이 없는 맵은 그대로.
    const qFloorOf = (q) => (floorLayers.length ? autoFloor(floorLayers, q.x, q.y ?? myY, q.z) : null);
    const qOtherFloor = (q) => floorLayers.length > 0 && qFloorOf(q) !== viewFloor;
    const questTargets = showQuestContent
        ? (data.targets || []).filter((x) => x.kind === "quest" && x.x != null && x.z != null && !hiddenQuests.has(x.task ?? x.name))
        : [];
    const arrowQuestsAll = uniqueArrowQuests(questTargets);
    const arrowFocusSet = activeArrowFocusSet(questTargets, arrowFocusIds ?? []);
    const arrowTargets = filterQuestsForArrows(questTargets, arrowFocusSet);
    // 퀘스트가 하나도 안 찍힐 때 이유 한 줄(11-04 댓글 "연동해도 지도에 퀘스트가 안 뜬다") — 지도 퀘스트는 게임 로그 추적기의
    // '진행 중'만 쓰고, 사이트 연동과는 별개라 0개면 왜인지 알 길이 없었다. active_quests 는 좌표 스크린샷 + 맵 감지 때만 온다.
    const questAll = (data.targets || []).filter((x) => x.kind === "quest" && x.x != null && x.z != null).length;
    // 11-23 지금 모드엔 진행 중 퀘스트가 없지만 다른 모드에 있으면 그 모드를 짚는다(가장 많은 모드 하나)
    const otherModeNote = () => {
        const o = Object.entries(data.active_quests_other ?? {}).filter(([, n]) => n > 0).sort((a, b) => b[1] - a[1])[0];
        if (!o)
            return null;
        const label = o[0] === "pve" ? t.gameModePve : o[0] === "season" ? t.gameModeSeason : t.gameModePvp;
        return t.radarQuestOtherMode.replace(/\{mode\}/g, label).replace("{n}", String(o[1]));
    };
    const questNote = !showQuestContent || !layers.quests || questTargets.length > 0 || data.text_quests?.length > 0 || data.active_quests == null
        ? null
        : questAll > 0
            ? t.radarQuestAllHidden
            : data.active_quests === 0
                ? otherModeNote() ?? t.radarQuestNoneActive
                : t.radarQuestNoneHere.replace("{n}", String(data.active_quests));
    // 11-23 지도 퀘스트가 설정과 다른 모드(게임 로그로 읽은 지금 하는 모드)를 따르면 한 줄로 알린다
    const qmLabel = (m) => (m === "pve" ? t.gameModePve : m === "pvp-season" ? t.gameModeSeason : t.gameModePvp);
    const questModeNote = showQuestContent && layers.quests && data.quest_mode_source === "log" && data.quest_mode && data.quest_mode !== data.setting_mode
        ? t.radarQuestModeFromLog.replace("{mode}", qmLabel(data.quest_mode))
        : null;
    // 11-23 하루 요약: 진행 중 0개 안내(qn0 진짜 0개 · qnm 다른 모드 안내) · 지도 퀘스트가 로그 모드를 따름(qml) — 맵·모드가 바뀔 때 한 번
    const qnKind = questNote ? (questNote === t.radarQuestNoneActive ? "qn0" : data.active_quests === 0 ? "qnm" : "") : "";
    // 미니맵은 이 안내를 그리지 않으므로 세지 않는다(점검: 본 창 지도와 미니맵이 같이 떠 있으면 두 번 셌다)
    viewEffect(() => {
        if (qnKind && !mini)
            stat(qnKind);
    }, [qnKind, data.map?.id]);
    viewEffect(() => {
        if (questModeNote && !mini)
            stat("qml");
    }, [!!questModeNote, data.quest_mode]);
    // 11-23 손으로 '진행 중' 표시 — 로그가 생기기 전에 받은 퀘스트를 직접 고른다(이 맵에 목표가 있고 아직 안 끝낸 퀘스트).
    // 로그에 완료·실패가 오면 엔진이 manual_resolved 로 알려 지운다.
    const [pickOpen, setPickOpen] = viewState(false);
    const [pickList, setPickList] = viewState(null);
    const [pickAll, setPickAll] = viewState(false);
    const [pickSearch, setPickSearch] = viewState("");
    const [manualAll, setManualAll] = viewState(loadManualStarted);
    const qmKey = questModeKey(data.quest_mode ?? data.setting_mode);
    // 체크 표시는 이 PC 에 저장된 목록 기준(점검: 엔진 값으로 그려 엔진이 다시 떠 목록이 빈 동안 빈칸으로 보이는데 누르면 해제됐다)
    const mineHere = new Set(manualAll[qmKey] ?? []);
    const manualHere = mineHere.size;
    viewEffect(() => onManualStartedChange(() => setManualAll(loadManualStarted())), []);
    viewEffect(() => {
        pruneManualStarted(data.manual_resolved);
    }, [JSON.stringify(data.manual_resolved ?? null)]);
    const pickSeq = viewRef(0);
    const loadPick = async () => {
        const slug = pickAll ? "" : data.map?.id;
        if (slug == null)
            return;
        const seq = ++pickSeq.current; // 마지막 요청의 답만 쓴다(빠르게 눌렀거나 맵이 바뀐 뒤 늦게 온 옛 답이 덮지 않게)
        setPickList("loading");
        let list = [];
        try {
            // 지도 이름표와 같은 언어로(중국어는 퀘스트 자료가 없어 지도도 영어를 쓴다)
            const j = await rustUi().system_json(ENGINE_API, "quest_candidates", { game_mode: data.quest_mode ?? data.setting_mode ?? "regular", map: slug, lang });
            list = j.quests ?? [];
        }
        catch { }
        if (seq === pickSeq.current)
            setPickList(list);
    };
    viewEffect(() => {
        if (showQuestContent && pickOpen)
            void loadPick();
    }, [showQuestContent, pickOpen, data.map?.id, qmKey, manualAll, pickAll]);
    // 탈출구 진영별 표시: scav 는 showScav, 나머지(pmc·shared)는 pmc 레이어
    const showExtract = (faction) => isExtractVisible(faction, layers.pmc, showScav);
    // 11-06 내 탈출구: 탈출구 목록(O)을 연 채 찍은 스크린샷에서 사이드카가 읽은 이번 레이드 탈출구(영어 원문). '내 탈출구만' 칩이
    // 켜져 있으면(기본) 그것만 그린다. 아직 못 읽었으면 예전처럼 전부.
    const mine = data.my_exits && data.my_exits.length ? new Set(data.my_exits) : null;
    // 루팅 계획 보조: 이번 레이드 내 탈출구 중 경로 끝에서 가장 가까운 것 + 지뢰밭·보스 구역 경고
    const planMe = me && data.map_source !== "manual" ? me : null;
    const planEx = plan && doc ? planExit(plan, doc.extracts, mine, planMe) : null;
    const planWarn = plan && doc ? planWarnings(plan, planEx, doc.hazards, [...(doc.bosses ?? []), ...(doc.cultists ?? [])]) : [];
    const planKeys = (() => {
        if (!plan || !doc)
            return [];
        const m = new Map();
        for (const s of plan.stops)
            for (const lk of doc.locks)
                if (lk.key && lk.kn && Math.abs(lk.p[1] - s.p[1]) <= 3 && Math.hypot(lk.p[0] - s.p[0], lk.p[2] - s.p[2]) <= 10)
                    m.set(lk.key, { name: lk.kn, own: myKeys.includes(lk.key) });
        return [...m.values()];
    })();
    const mineOn = !!mine && myExitsOnly;
    // 11-08 사용자: '내 탈출구만'이면 PMC/스캐브 칩과 상관없이 내 탈출구는 다 보이게 — 진영 칩이 지난 레이드 그대로거나(스캐브 켜진 채
    // PMC 레이드) 진영 판정이 늦어도 내 탈출구가 칩에 걸려 사라지지 않는다. 내 탈출구를 모르면 예전처럼 칩대로.
    const showEx = (x) => (mineOn ? !!x.en && mine.has(x.en) : showExtract(x.faction));
    // 이름표 자리 잡기: 가까운 것부터 놓고, 먼저 놓인 이름표·내 마커와 겹치거나 화면 밖이면 생략
    const floorName = (g) => {
        if (!g)
            return t.radarFloorBase;
        const l = doc?.img?.layers.find((x) => x.g === g);
        const n = l?.name ?? g;
        const names = lang === "ru" ? FLOOR_RU : lang === "ko" ? FLOOR_KO : null;
        return names?.[n] ?? n;
    };
    // 층: 자동이면 내 높이·위치로, 아니면 고른 층. 그림은 사이드카가 그 층만 켠 SVG 변형으로 준다(?layer=). 이름표 자리 판정(왼쪽 위 층 이름 칸)에도 쓰여 여기서 정한다
    const floorAuto = doc?.img && me ? autoFloor(doc.img.layers, me.x, me.y, me.z) : null;
    const floorNow = floor === "auto" ? floorAuto : floor === "base" ? null : floor;
    const lootFloorAt = (p) => floorLayers.length ? autoFloor(floorLayers, ...p) ?? "base" : null;
    const lootFloorTitle = (id) => floorName(id === "base" ? null : id);
    const lootFloorBadge = (id) => {
        if (id === "base")
            return "1";
        const name = floorLayers.find((layer) => layer.g === id)?.name ?? id;
        return name.match(/^\d+/)?.[0] ?? (name === "Second Level" ? "2" : "↓");
    };
    // 12-05 층이 정해진 보스 구역(리저브 벙커 글루하): 다른 층을 보고 있으면 흐리게, 이름표엔 층 이름을 붙인다
    // 층을 정한 구역이 하나라도 있는 맵에서는, 층을 안 정한 구역을 지상으로 본다(사용자: '벙커일 땐 지상의 글루하들이 흐리게 보여야')
    const anyZoneFloor = [...(doc?.bosses ?? []), ...(doc?.cultists ?? [])].some((z) => !!z.floor);
    const zoneOffFloor = (z) => {
        const f = z.floor || (anyZoneFloor && !z.anywhere ? "base" : "");
        return !!f && !!doc?.img?.layers.length && (f === "base" ? floorNow !== null : floorNow !== f);
    };
    const zoneFloorTail = (z) => (z.floor && doc?.img?.layers.length ? ` · ${floorName(z.floor === "base" ? null : z.floor)}` : "");
    // 11-29 층 단축키(설정 › 단축키, 기본 끔): 아래 → 위 순서 = 지하층 · 바닥 · 위층들(높이순). '자동'이면 지금 보이는 층에서 한 칸 —
    // 칩으로 고른 것과 같은 손 선택(맵별 기억, 다음 레이드엔 자동). 하루 요약 mfk
    const floorStepRef = viewRef(() => { });
    floorStepRef.current = (dir) => {
        const ls = doc?.img?.layers ?? [];
        if (!ls.length)
            return;
        const lo = (l) => Math.min(...l.ext.map((e) => e.h[0]), Infinity);
        // 지하층 = 이름(지하·벙커·터널…) 또는 높이 구간이 아주 낮은 층(연구소 Technical -10000) — 10맵 실제 메타로 순서 확인(11-29)
        const under = ls.filter((l) => /under|bunker|basement|tunnel|sewer/i.test(`${l.g} ${l.name ?? ""}`) || lo(l) < -100).sort((a, b) => lo(a) - lo(b));
        const above = ls.filter((l) => !under.includes(l)).sort((a, b) => lo(a) - lo(b));
        const seq = [...under.map((l) => l.g), "base", ...above.map((l) => l.g)];
        const cur = floor === "auto" ? floorAuto ?? "base" : floor;
        const i = Math.max(0, seq.indexOf(cur));
        const next = seq[Math.min(seq.length - 1, Math.max(0, i + dir))];
        stat("mfk");
        if (next !== cur || floor === "auto")
            setFloor(next);
    };
    viewEffect(() => {
        const offs = [listen("hotkey-floor-up", () => floorStepRef.current(1)), listen("hotkey-floor-down", () => floorStepRef.current(-1))];
        return () => {
            offs.forEach((p) => p.then((fn) => fn()).catch(() => { }));
        };
    }, []);
    // 맵 전역 보스·광신도(정해진 자리 없음: 파르티잔·아무 스캐브 스폰)를 놓는 자리 = 지도(그림, 없으면 좌표 범위)의 화면상 왼쪽 맨 위 모서리 안쪽.
    // 지도 안에 그리므로 지도와 같이 움직인다(11-25 사용자 '지도 안 왼쪽 맨위 검은 곳에' — 화면 틀에 고정한 칩은 뺌). i 번째는 아래로 한 줄씩
    const anyZones = [...(layers.spawns ? (doc?.bosses ?? []).map((z) => ({ z, cult: false })) : []), ...(layers.cult ? (doc?.cultists ?? []).map((z) => ({ z, cult: true })) : [])].filter((x) => x.z.anywhere);
    const anyAt = (() => {
        if (!doc || !v || !anyZones.length)
            return null;
        const bb = doc.img && showImg ? doc.img.bounds : doc.bounds ? [[doc.bounds.minx, doc.bounds.minz], [doc.bounds.maxx, doc.bounds.maxz]] : null;
        if (!bb)
            return null;
        const c = [[bb[0][0], bb[0][1]], [bb[0][0], bb[1][1]], [bb[1][0], bb[0][1]], [bb[1][0], bb[1][1]]].map(([x, z]) => toScreen(x, z)).reduce((a, b) => (b.x + b.y < a.x + a.y ? b : a));
        // 12-05 사용자: '공장에 맵 전역 스폰 글씨들이 맵을 살짝 가리니까 올려줘 · 다른 맵들도 가리지 않게, 조금 더 왼쪽 위 모서리 쪽으로' —
        // 그림 안쪽이 아니라 왼쪽 위 모서리 바로 위(그림 바깥)에 쌓는다: 마지막 줄이 그림 윗변 바로 위. 화면 위로 넘치면 그만큼만 내린다
        const n = anyZones.length;
        const down = Math.max(0, 14 - (c.y - 15 - (n - 1) * 24));
        return (i) => ({ x: c.x + 13, y: c.y - 15 - (n - 1 - i) * 24 + down });
    })();
    const labels = new Map();
    const badge = extractBadgeSize(!!mini);
    const zoneShown = new Map(); // 11-23 겹치지 않아 그릴 지역명(구역 이름표) 번호 → 세로 비킴(px)
    if (doc && v) {
        // 도구 버튼(오른쪽 위)·축척/방향 표시(아래 줄) 자리는 미리 막아 이름표가 그 밑에 깔리지 않게
        const boxes = [
            { x1: box.w - (onMapClose ? 245 : 170), y1: 0, x2: box.w, y2: 30 },
            { x1: 0, y1: box.h - 20, x2: box.w, y2: box.h },
        ];
        if (onToggleSide && !mini)
            boxes.push({ x1: box.w - 18, y1: box.h / 2 - 26, x2: box.w, y2: box.h / 2 + 26 });
        // 화면 틀 왼쪽 위에 얹힌 표시(남은 시간·층 이름)도 막는다 — 구석의 이름표·지역명이 그 밑에 깔리지 않게. 미니맵은 지도가 작아 막지 않는다(도구 자리와 같은 취급)
        if (!mini && (doc.img && showImg && floorNow))
            boxes.push({ x1: 0, y1: 0, x2: 90, y2: 30 });
        // 지도 안 왼쪽 위의 맵 전역 표시(아이콘 + 글) 자리
        if (raidLeft != null) boxes.push({ x1: box.w - 73, y1: mini ? 0 : 30, x2: box.w, y2: mini ? 26 : 58 });
        if (anyAt)
            anyZones.forEach((x, i) => { const p = anyAt(i); boxes.push({ x1: p.x - 12, y1: p.y - 11, x2: p.x + 16 + bossLabel(x.z, t, 3).length * 7, y2: p.y + 11 }); });
        if (me) {
            const s = toScreen(me.x, me.z);
            boxes.push({ x1: s.x - 6, y1: s.y - 7, x2: s.x + 6, y2: s.y + 6 }); // 내 화살표 자리(바로 옆 탈출구의 이름표까지 막지 않게 작게)
        }
        // 11-24 실화면: 다른 층 퀘스트의 층 칩('지상'·'2층', 점 오른쪽 위)이 이름표 앞 글자를 덮고, 보스 배지(☠ 원)가 지역명 가운데를 덮었다
        // → 둘 다 그리는 자리를 미리 막는다(아래 렌더와 같은 위치·크기 — 층 칩은 글자 배율을 안 따른다)
        if (layers.quests)
            questTargets.forEach((q) => {
                if (!qOtherFloor(q))
                    return;
                const s = toScreen(q.x, q.z);
                boxes.push({ x1: s.x + 6, y1: s.y - 15, x2: s.x + 8 + textW(floorName(qFloorOf(q)), 10, 6.2), y2: s.y - 2 });
            });
        // 보스 배지는 이름표만 피한다 — 지역명은 배지 위에 그린다(렌더도 배지 다음). 피하게 했더니 배지가 세로로 몰린 시내
        // '클리모프 거리'·'경찰서'는 위·아래로 옮겨도 못 벗어나 통째로 빠졌다. 글자에 검은 테두리가 있어 배지 위에서도 읽힌다.
        const zoneIgnores = new Set();
        // 보스 배지는 보스 층, 광신도 두건은 광신도 층이 켜져 있을 때 — 그리는 조건과 같게(보스 층을 끄고 광신도만 켜도 두건을 이름표가 덮지 않게)
        [...(layers.spawns ? doc.bosses ?? [] : []), ...(layers.cult ? doc.cultists ?? [] : [])].forEach((z) => {
            if (z.main === false || z.anywhere)
                return; // 배지가 없는 무리(윤곽만)는 지역명을 막지 않는다 · 맵 전역은 위 anyAt 자리에서 따로 막는다
            const [cx, cz] = bossAt(z);
            const b = toScreen(cx, cz);
            zoneIgnores.add(boxes.length);
            boxes.push({ x1: b.x - 10, y1: b.y - 10, x2: b.x + 10, y2: b.y + 10 });
        });
        // 11-24 실화면: 퀘스트 점(원)·내 라벨도 다른 이름표가 덮었다('도 로 폐쇄') → 같이 막는다. 단 퀘스트 점은 퀘스트 이름표를 다 놓은
        // 뒤에 막는다(처음부터 막았더니 점이 몰린 곳에서 맵마다 퀘스트 이름표가 하나씩 빠졌다 — 이름표가 없어지는 게 점에 걸치는 것보다 손해).
        const blockQuestDots = () => {
            if (layers.quests)
                questTargets.forEach((q) => {
                    const s = toScreen(q.x, q.z);
                    boxes.push({ x1: s.x - 5, y1: s.y - 5, x2: s.x + 5, y2: s.y + 5 });
                });
        };
        if (layers.names && slug)
            (myLabels[slug] ?? []).forEach((l) => {
                const s = toScreen(l.p[0], l.p[1]);
                const w = textW(l.text, 10, 6.2) * ts;
                boxes.push({ x1: s.x - w / 2, y1: s.y - 5 - 11 * ts, x2: s.x + w / 2, y2: s.y + 3 });
            });
        doc.extracts.forEach((x) => {
            if (!showEx(x))
                return;
            const s = toScreen(x.p[0], x.p[2]);
            boxes.push({ x1: s.x - badge.w / 2, y1: s.y - badge.h / 2, x2: s.x + badge.w / 2, y2: s.y + badge.h / 2 });
        });
        // 11-23 지역명도 겹침 판정에 넣는다 — 전엔 판정 밖이라 이름표와 겹쳐 그려졌다(지도 글자를 키우면 더 심함).
        // 지역명은 자리가 고정이라 비켜 갈 수 없다 → 퀘스트·열쇠 문 이름표(우선순위 0 이하)를 먼저 놓고(점검: 점이 긴 지역명 안에 있으면
        // 자리 후보가 다 막혀 퀘스트 이름표가 사라졌다), 그다음 지역명(놓인 것과 겹치면 뺌), 나머지 이름표는 비어 있는 자리로 비켜 간다.
        // 미니맵은 도구 버튼이 마우스를 올릴 때만 보이므로 지역명은 그 자리(boxes[0])에 막히지 않게.
        const placeZones = () => {
            if (!layers.names || v.s < ZONE_NAME_MIN_S)
                return;
            (doc.zones ?? []).forEach((z, i) => {
                const s = toScreen(z.p[0], z.p[2]);
                const w = textW(z.name, 10, 6.2) * ts;
                // 11-24 실화면: 지역명 한가운데에 보스 배지가 있으면 통째로 빠져 리저브는 지역명이 하나도 안 남았다 →
                // 제자리가 막히면 위·아래로 한 줄(배지 지름 + 글자 높이)씩 비켜 본다. 지역명은 '이 근처'라 조금 옮겨도 뜻이 같다.
                const step = 15 * ts + 6;
                for (const dy of [0, -step, step]) {
                    const b = { x1: s.x - w / 2, y1: s.y + dy - 11 * ts, x2: s.x + w / 2, y2: s.y + dy + 4 * ts }; // 굵은 글자 테두리·아래로 내려오는 부분까지
                    if (b.x2 < 0 || b.x1 > box.w || b.y2 < 0 || b.y1 > box.h)
                        continue;
                    if (boxes.some((o, k) => !(mini && k === 0) && !zoneIgnores.has(k) && b.x1 < o.x2 && b.x2 > o.x1 && b.y1 < o.y2 && b.y2 > o.y1))
                        continue;
                    boxes.push(b);
                    zoneShown.set(i, dy);
                    break;
                }
            });
        };
        // 우선순위: 퀘스트 0 → PMC 탈출구 1 → 스캐브 탈출구 2 → 트랜짓 3, 같은 종류끼리는 가까운 순
        const cands = [];
        if (highlightKey)
            doc.locks.forEach((x, i) => { if (x.key === highlightKey)
                cands.push({ key: `kl${i}`, text: `🔑 ${t.radarKeyDoor}`, p: x.p, off: 12, pr: -1 }); });
        if (layers.transits)
            doc.transits.forEach((x, i) => cands.push({ key: `tr${i}`, text: x.name, p: x.p, off: 5, pr: 1 }));
        // 위험 구역(지뢰·저격수)은 이름표를 안 단다 — 시내처럼 지뢰 구역이 수십 개면 '지뢰' 글자가 지도를 덮는다(점을 누르면 이름이 나온다)
        // 보스 이름표는 구역마다 한 번(main 무리) — 무리마다 달면 삼림 '제재소 · 슈트르만 60%'가 다섯 번 반복됐다(11-24)
        if (layers.spawns)
            (doc.bosses ?? []).forEach((z, i) => { if (z.main === false || z.anywhere)
                return; const c = bossAt(z); cands.push({ key: `bz${i}`, text: bossLabel(z, t, 1) + zoneFloorTail(z), p: [c[0], myY, c[1]], off: 12, pr: 0.5 }); });
        if (layers.cult)
            (doc.cultists ?? []).forEach((z, i) => { if (z.main === false || z.anywhere)
                return; const c = bossAt(z); cands.push({ key: `ct${i}`, text: bossLabel(z, t, 1) + zoneFloorTail(z), p: [c[0], myY, c[1]], off: 12, pr: 0.6 }); });
        doc.extracts.forEach((x, i) => {
            if (!showEx(x))
                return;
            const th = extractFactionTheme(x.faction);
            cands.push({
                key: `ex${i}`,
                text: `${x.name}${extractTags(x, t)}`,
                p: x.p,
                off: Math.round(badge.w / 2) + 3,
                pr: x.faction === "scav" ? 2 : 1,
                cls: th.labelClass,
                fs: mini ? 9.5 : 11,
            });
        });
        // 퀘스트는 이름만(목표 문장은 길어서 다른 이름표를 다 밀어낸다 — 점을 누르면 전문)
        if (layers.quests)
            questTargets.forEach((q, i) => q.alt || cands.push({ key: `q${i}`, text: q.name, p: [q.x, q.y ?? myY, q.z], off: 6, pr: 0 }));
        let zonesPlaced = false;
        cands
            .map((c) => ({ ...c, d: dist(c.p) }))
            .sort((a, b) => a.pr - b.pr || a.d - b.d)
            .forEach((c) => {
            if (!zonesPlaced && c.pr > 0) {
                zonesPlaced = true;
                blockQuestDots();
                placeZones();
            }
            const s = toScreen(c.p[0], c.p[2]);
            if (s.x < 0 || s.y < 0 || s.x > box.w || s.y > box.h)
                return; // 점이 화면 밖이면 이름표도 생략(가장자리에 글자만 잘려 들어오지 않게)
            const fs = c.fs ?? 9;
            const w = textW(c.text, fs, fs * 0.6) * ts;
            const spots = c.fs
                ? [
                    [s.x + c.off, s.y + fs * 0.34 * ts],
                    [s.x - c.off - w, s.y + fs * 0.34 * ts],
                    [s.x - w / 2, s.y + badge.h / 2 + fs * ts + 2],
                    [s.x - w / 2, s.y - badge.h / 2 - 2 - 2.5 * ts],
                    [s.x + c.off, s.y - badge.h / 2 - 2],
                    [s.x + c.off, s.y + badge.h / 2 + fs * ts + 2],
                    [s.x - c.off - w, s.y - badge.h / 2 - 2],
                    [s.x - c.off - w, s.y + badge.h / 2 + fs * ts + 2],
                ]
                : [
                    [s.x + c.off, s.y + 3 * ts], [s.x - c.off - w, s.y + 3 * ts], [s.x - w / 2, s.y + c.off + 9 * ts], [s.x - w / 2, s.y - c.off - 3 * ts],
                    [s.x + c.off, s.y - c.off - 4 * ts], [s.x + c.off, s.y + c.off + 9 * ts], [s.x - c.off - w, s.y - c.off - 4 * ts], [s.x - c.off - w, s.y + c.off + 9 * ts],
                ];
            for (const [lx, ly] of spots) {
                const b = { x1: lx, y1: ly - fs * ts, x2: lx + w, y2: ly + 2.5 * ts };
                if (b.x1 < 2 || b.x2 > box.w - 2 || b.y1 < 2 || b.y2 > box.h - 2)
                    continue;
                if (boxes.some((o) => b.x1 < o.x2 && b.x2 > o.x1 && b.y1 < o.y2 && b.y2 > o.y1))
                    continue;
                boxes.push(b);
                labels.set(c.key, { text: c.text, lx, ly, cls: c.cls });
                break;
            }
        });
        if (!zonesPlaced) {
            blockQuestDots();
            placeZones(); // 이름표가 모두 우선순위 0 이하였거나 하나도 없을 때
        }
    }
    // 지도 그림 ↔ 게임 좌표: tarkov.dev 사이트와 같은 식 — (x, z)를 coordinateRotation 만큼 돌린 뒤 px = t0·rx + t1, py = −t2·rz + t3.
    // 그림은 bounds 두 모서리의 투영 사각형을 꽉 채우므로 그림 픽셀 (u, v) → 투영 (pxmin+u, pymin+v) → 역변환 → 게임 좌표 → 화면.
    // 전부 아핀이라 그림을 SVG <image transform="matrix(…)"> 하나로 놓을 수 있다.
    const chip = (on, id, name, toggle, visible = true, hint) => ({ id, name, on, toggle, visible, hint });
    const navigationChips = [
        chip(layers.pmc, "pmc", t.radarLayerPmc, () => onToggleLayer("pmc")),
        chip(showScav, "scav", t.radarLayerScav, () => onToggleScav(!showScav)),
        chip(myExitsOnly, "mine", t.radarMyExits.replace("{n}", String(mine?.size ?? 0)), toggleMyExits, !!mine),
        chip(layers.transits, "transit", t.radarLayerTransits, () => onToggleLayer("transits")),
        chip(layers.btr, "btr", t.radarLayerBtr, () => onToggleLayer("btr"), !!doc?.btr_model || (doc?.btr?.length ?? 0) > 0),
        chip(layers.switches, "switches", t.radarLayerSwitches, () => onToggleLayer("switches"), (doc?.switches?.length ?? 0) > 0),
        chip(layers.quests, "quest", t.radarLayerQuests, () => onToggleLayer("quests"), showQuestContent),
        chip(layers.qarrows, "qarrow", t.radarLayerQuestArrows, () => onToggleLayer("qarrows"), showQuestContent),
        chip(layers.locks, "lock", t.radarLayerLocks, () => onToggleLayer("locks")),
        chip(layers.entrances, "entrances", t.radarLayerEntrances, () => onToggleLayer("entrances"), !!doc?.entrances?.length),
        chip(layers.untar, "untar", t.radarLayerUntar, () => onToggleLayer("untar"), !!doc?.untar?.some(mark => mark.kind !== "spawn")),
        chip(myKeysOnly, "mykeys", t.radarMyKeysOnly.replace("{n}", String(myKeys.length)), () => setMyKeysOnly((on) => !on), layers.locks && myKeys.length > 0),
        chip(layers.trail, "trail", t.radarLayerTrail, () => onToggleLayer("trail"), trail.length > 1),
        chip(layers.names, "names", t.radarLayerNames, () => onToggleLayer("names"), (doc?.zones?.length ?? 0) > 0 || (!!slug && (myLabels[slug]?.length ?? 0) > 0)),
        chip(showImg, "img", t.radarLayerImg, toggleImg, !!doc?.img),
    ].filter((entry) => entry.visible);
    const spawnChips = [
        chip(layers.untarSpawns, "untarSpawns", t.radarLayerUntarSpawns, () => onToggleLayer("untarSpawns"), !!doc?.untar?.some(mark => mark.kind === "spawn")),
        chip(layers.documents, "documents", t.radarDocumentSpawnsBtn, () => {
            if (layers.documents && sel?.document)
                setSel(null);
            onToggleLayer("documents");
        }, documentSpawns.length > 0 || Boolean(localDocumentSpawns?.length), t.radarDocumentSpawnsHint),
        chip(layers.pmcSpawns, "pmcspn", t.radarLayerPmcSpawns, () => onToggleLayer("pmcSpawns"), pmcSpawns.length > 0),
        chip(layers.pmcThreat, "pmcthreat", t.radarLayerPmcThreat, () => onToggleLayer("pmcThreat"), pmcSpawns.length > 0, t.radarLayerPmcThreatHint),
        chip(layers.spawns, "spawn", t.radarLayerSpawns, () => onToggleLayer("spawns")),
        chip(layers.cult, "cult", t.radarLayerCult, () => onToggleLayer("cult"), (doc?.cultists?.length ?? 0) > 0),
        chip(layers.hazards, "hazard", t.radarLayerHazards, () => onToggleLayer("hazards")),
    ].filter((entry) => entry.visible);
    const toggleChip = (id) => {
        const option = [...navigationChips, ...spawnChips].find((entry) => entry.id === id);
        if (!option)
            return;
        stat(id === "mine" ? "mxt" : "mly");
        if (!option.on && CHIP_STAT[id])
            stat(CHIP_STAT[id]);
        option.toggle();
    };
    const lootFilters = viewMemo(() => {
        const lootRows = doc?.loot ?? [];
        const looseRows = doc?.loose ?? [];
        const tankBatteryRows = doc?.tank_battery ?? [];
        if (!LOOT_ON || mini || (!lootRows.length && !looseRows.length && !tankBatteryRows.length))
            return null;
        const lootChip = (id, label, count, color, icon, title) => ({
            id, label, count, color, icon: icon ? LOOT_ICON_PATH[icon] : null,
            title: title ?? null, active: Boolean(lootG[id]),
        });
        const stashCounts = countStashKinds(lootRows);
        const richCount = countRichContainers(lootRows);
        return {
            rich: richCount > 0 ? lootChip("rich", t.radarLootRich, richCount, "#ffd43b", "safe", t.radarLootRichHint) : null,
            loose: looseRows.length > 0 ? {
                chip: lootChip("loose", t.radarLootLoose, filterRichLoose(looseRows, richLooseMin).length, "#ff922b", undefined, t.radarLootLooseHint),
                minimum: richLooseMin,
                options: RICH_LOOSE_PRICE_OPTIONS.map((value) => ({
                    value, label: `≥${formatLoosePriceShort(value, lang)} ₽ (${filterRichLoose(looseRows, value).length})`,
                })),
            } : null,
            regular: [
                lootChip("tbat", t.radarLootTankBattery, tankBatteryRows.length, "#a3e635", "battery", t.radarLootTankBatteryHint),
                lootChip("gc", t.radarLootGroundCache, stashCounts.ground, STASH_KIND_COLOR["ground-cache"], "cache"),
                lootChip("bb", t.radarLootBarrelCache, stashCounts.barrel, STASH_KIND_COLOR["buried-barrel-cache"], "barrel"),
                ...LOOT_ORDER.map((g) => {
                    const count = g === "c" ? stashCounts.other : lootRows.reduce((n, row) => n + (row[3] === g ? 1 : 0), 0);
                    return lootChip(g, lootName(g, t), count, LOOT_COLOR[g], LOOT_GROUP_ICON[g]);
                }),
            ].filter(({ count }) => count > 0),
        };
    }, [doc?.loot, doc?.loose, doc?.tank_battery, mini, lootG, richLooseMin, lang, t]);
    const layerControls = ({ id, name, on, hint }) => ({ id, name, on, hint });
    const selectMapPoint = (target) => pick({
        name: target.name, p: target.p, en: target.en ?? undefined, sw: target.sw ?? undefined, keyId: target.keyId ?? undefined, labelIdx: target.labelIdx ?? undefined,
        lootKind: target.lootKind ?? undefined, lootRich: target.lootRich ?? undefined,
    });
    const pin = (target, labelKey) => ({ target, opacity: op(...target.p), label: labelKey ? labels.get(labelKey) : undefined });
    const bossPins = (zones, cult) => zones.flatMap((zone, index) => {
        if (zone.anywhere)
            return [];
        const [x, z] = bossAt(zone);
        const prefix = cult ? t.radarLayerCult + " · " : "☠ ";
        return [{
                pin: { target: { name: prefix + bossLabel(zone, t) + zoneFloorTail(zone), p: [x, myY, z] }, opacity: zoneOffFloor(zone) ? 0.38 : 1, label: labels.get(cult ? `ct${index}` : `bz${index}`) },
                cult, badge: zone.main !== false, points: zone.pts, polygon: Boolean(zone.poly), round: zone.round,
            }];
    });
    const questPickName = (q, other, qf) => `${q.name}${q.stale ? ` (${t.radarStoryStale})` : ""}${other ? " · " + floorName(qf) : ""}${q.objective ? " · " + q.objective : ""}${q.cand ? " · " + t.radarCand.replace("{n}", String(q.cand)) : ""}${q.keys?.length ? " · 🔑 " + q.keys.join(", ") : ""}`;
    const partyPoints = new Map();
    for (const { name, color, goals } of partyQuests ?? []) {
        for (const goal of goals) {
            const key = goal.p.join(",");
            let point = partyPoints.get(key);
            if (!point) {
                point = { p: goal.p, color: /^#[\da-f]{3}(?:[\da-f]{3})?$/i.test(color) ? color : "#8edbff", descriptions: new Set() };
                partyPoints.set(key, point);
            }
            point.descriptions.add([name, goal.name, goal.objective].filter(Boolean).join(" · "));
        }
    }
    const partyMarkers = [...partyPoints].map(([key, { p, color, descriptions }]) => {
        const floor = autoFloor(floorLayers, ...p);
        const other = floorLayers.length > 0 && floor !== viewFloor;
        const name = [...descriptions, ...(other ? [floorName(floor)] : [])].join(" / ");
        return { ...toScreen(p[0], p[2]), color, other, target: { p, name, partyQuest: key, floor: other ? floor ?? "base" : null } };
    }).sort((a, b) => Number(b.other) - Number(a.other));
    const selectedPartyQuest = sel?.partyQuest ? partyMarkers.find((marker) => marker.target.partyQuest === sel.partyQuest)?.target : null;
    const selectedLootFloor = sel?.lootKind ? lootFloorAt(sel.p) : null;
    const lootKey = sel?.lootKind ? RICH_LOOT_KEYS[sel.lootKind] : undefined;
    const lootDoors = sel?.lootKind && !lootKey ? nearbyLootDoors(sel.p, doc?.locks ?? [], lootFloorAt) : [];
    const focusedLootDoor = sel?.lootDoorIndex == null ? undefined : lootDoors[sel.lootDoorIndex]?.lock;
    const selectedExit = sel && doc?.extracts.find((exit) => exit.name === sel.name && exit.p.every((value, axis) => value === sel.p[axis]));
    const selInfo = sel && !mini && (!sel.questId || showQuestContent) && (!sel.document || layers.documents) && (!sel.partyQuest || selectedPartyQuest) ? element(WasmPanel, { name: "map-selection", data: {
            t: panelStrings(t, ["radarArrow", "radarMyKey", "radarLoot"], ["radarLabelDel", "radarPlanAdd", "refTitle"]),
            floating: Boolean(hideBottom), name: selectedPartyQuest?.name ?? sel.name, english: sel.en, position: sel.p, player: me ? [me.x, me.y, me.z] : null,
            detail: selectedExit?.rule ? extractRulesText(selectedExit.rule, t) : null,
            switches: sel.sw?.map((step) => swKind(step.kind, t)) ?? [], flat: Boolean(sel.document),
            removeLabel: slug ? sel.labelIdx : null,
            arrow: sel.questId && onToggleArrowFocus ? { id: sel.questId, focused: arrowFocusSet.has(sel.questId) } : null,
            key: sel.keyId ? { id: sel.keyId, owned: myKeys.includes(sel.keyId) } : null,
            addStop: planOpen && !sel.document,
            referenceQuest: onReference && sel.questId && questTargets.some((q) => !q.story && q.task === sel.questId) ? sel.questId : null,
            lootAccess: sel.lootKind && (selectedLootFloor || sel.lootRich || lootKey || lootDoors.length > 0) ? {
                floor: selectedLootFloor ? lootFloorTitle(selectedLootFloor) : null,
                other_floor: selectedLootFloor != null && selectedLootFloor !== (floorNow ?? "base"),
                required_key: lootKey ? { id: lootKey.id, name: t[lootKey.label], link: Boolean(onReference) } : null,
                doors: lootDoors.map(({ lock, metres }) => ({ name: lock.kn ?? null, distance: Math.round(metres) })),
                show_unknown: Boolean(sel.lootRich),
            } : null,
        }, onAction: (event) => {
            switch (event.kind) {
                case "remove_label":
                    if (slug) {
                        saveLabels({ ...myLabels, [slug]: (myLabels[slug] ?? []).filter((_, index) => index !== event.index) });
                        setSel(null);
                    }
                    break;
                case "arrow":
                    onToggleArrowFocus?.(event.id);
                    break;
                case "key":
                    toggleMyKey(event.id);
                    break;
                case "add_stop":
                    addStop(event.p, event.name);
                    break;
                case "reference":
                    onReference?.({ kind: "quest", id: event.id });
                    break;
                case "loot_floor":
                    if (selectedLootFloor)
                        setFloor(selectedLootFloor);
                    break;
                case "loot_door": {
                    const door = lootDoors[event.index]?.lock;
                    if (!door)
                        break;
                    setSel({ ...sel, lootDoorIndex: event.index });
                    if (selectedLootFloor)
                        setFloor(selectedLootFloor);
                    fitTo([[sel.p[0], sel.p[2]], [door.p[0], door.p[2]]], false);
                    break;
                }
                case "loot_key":
                    onReference?.({ kind: "key", id: event.id });
                    break;
            }
        } }) : null;
    return (element("div", { className: `radar-mapblock${mini ? " mini" : ""}` },
        element("div", { ref: wrapRef, className: `radar-mapwrap${dragging ? " drag" : ""}${sizeEdit && !mini ? " editing" : ""}`, style: { height: size, ...(mini ? { width: size } : width ? { width } : {}), ["--map-alpha"]: String(mapAlpha), ["--map-ts"]: String(ts) }, onPointerDown: onDown, onPointerMove: onMove, onPointerUp: onUp, onPointerCancel: onUp, onDoubleClick: centerMe },
            doc && v && (element("svg", { className: "radar-mapsvg", viewBox: `0 0 ${box.w} ${box.h}`, role: "img", "aria-label": doc.name, onClick: onSvgClick },
                element(WasmPanel, { svg: true, name: "map-terrain", data: {
                        viewport, mini: Boolean(mini), shield: EXTRACT_SHIELD, badgeSize: badge, spawnStyle: { ...PMC_SPAWN_STYLE, radius: pmcSpawnRadius(Boolean(mini)) },
                        image: showImg && doc.img ? {
                            href: `${ENGINE_API}${doc.img.url}` + (floorNow ? `&layer=${encodeURIComponent(floorNow)}` : ""),
                            bounds: doc.img.bounds, transform: doc.img.transform, rotation: doc.img.rot, opacity: mapAlpha,
                        } : null,
                        entrances: layers.entrances && !floorNow ? doc.entrances ?? [] : [],
                        untar: (doc.untar ?? []).flatMap((mark) => {
                            if (!(mark.kind === "spawn" ? layers.untarSpawns : layers.untar)) return [];
                            const point = mark.pts?.[0];
                            if (!point) return [];
                            const y = mark.y?.length === 2 ? (mark.y[0] + mark.y[1]) / 2 : myY;
                            const p = [point[0], y, point[1]];
                            if (floorLayers.length && autoFloor(floorLayers, ...p) !== viewFloor) return [];
                            const name = mark.kind === "spawn"
                                ? ({ untarPatrolman: t.radarUntarPatrol, untarSecurity: t.radarUntarSecurity, untarSniper: t.radarUntarSniper, untarQRF: t.radarUntarQrf })[mark.role] ?? t.radarLayerUntarSpawns
                                : mark.name?.[lang] ?? mark.name?.en ?? ({ post: t.radarUntarPost, cache: t.radarUntarCache, sealed: t.radarUntarSealed })[mark.kind] ?? t.radarLayerUntar;
                            return [{ target: { p, name }, kind: mark.kind, outline: mark.pts }];
                        }),
                        hazards: layers.hazards ? doc.hazards.flatMap((hazard, index) => {
                            const p = hazardPt(hazard);
                            return p ? [{ pin: pin({ name: hazard.name, p }, `hz${index}`), kind: hazard.type, outline: hazard.outline, holes: hazard.holes, unmarked: Boolean(hazard.nomark) }] : [];
                        }) : [],
                        transits: layers.transits ? doc.transits.map((transit, index) => ({ pin: pin({ name: transit.name, p: transit.p }, `tr${index}`), outline: transit.outline })) : [],
                        btr: layers.btr ? [
                            ...(doc.btr ?? []).map((stop) => ({ pin: pin({ name: `BTR · ${stop.name}`, p: stop.p }), name: stop.name })),
                            ...btrPredictions.map((guess) => {
                                const stop = btrModel.stops[guess.at ?? guess.to]?.name;
                                const name = `${t.radarBtrForecast} ${guess.routes.join("/")} · ${t[`radarBtr_${guess.state}`]} ${mmss(guess.next)} ±${mmss(guess.err)}${stop ? " · " + stop : ""}`;
                                return { pin: pin({ name, p: [guess.x, myY, guess.z] }), name, forecast: true };
                            })
                        ] : [],
                        btrRanges,
                        switches: layers.switches ? (doc.switches ?? []).map((sw) => ({ pin: pin({ name: sw.name || t.radarLayerSwitches, p: sw.p, sw: sw.exits?.map((exit) => ({ ...exit, kind: "exit" })) }), exits: sw.exits ?? [] })) : [],
                        player: me ? [me.x, me.y, me.z] : null,
                        threats: (showPmcThreat ? nearbySpawns : []).map((threat) => ({
                            p: threat.p, opacity: op(...threat.p), reached: threat.reached, radius: threat.reachM > 15 ? Math.min(threat.reachM, threat.distM + 35) * v.s : 0,
                            caption: threat.reached ? t.radarThreatNow : `~${threat.remainSec}s`,
                        })),
                        spawns: layers.pmcSpawns ? visiblePmcSpawns.map((spawn) => pin({ name: t.radarLayerPmcSpawns, p: spawn.p })) : [],
                        extracts: doc.extracts.flatMap((exit, index) => {
                            if (!showEx(exit))
                                return [];
                            const theme = extractFactionTheme(exit.faction);
                            return [{
                                    pin: pin({ name: exit.name, p: exit.p, en: exit.en !== exit.name ? exit.en : undefined, sw: exit.sw }, `ex${index}`),
                                    badge: theme.badge, zone_fill: theme.zoneFill, outline: exit.outline,
                                }];
                        }),
                        customLabels: layers.names && slug ? (myLabels[slug] ?? []).map((tag, index) => ({
                            target: { name: `🏷 ${tag.text}`, p: [tag.p[0], myY, tag.p[1]], labelIdx: index }, text: tag.text,
                        })) : [],
                        draft: labelDraft?.p, trail: layers.trail ? trail : [],
                    }, onAction: selectMapPoint }),
                plan && plan.stops.length > 0 && element(PlanOverlay, { plan: plan, done: planDone, me: planMe, exit: planEx, warns: planWarn, toScreen: toScreen }),
                (LOOT_ON || Object.keys(kindHits).length > 0) && (() => {
                    const size = lootBadgeSize(v.s);
                    const visible = (center, pad) => center.x >= -pad && center.y >= -pad && center.x <= box.w + pad && center.y <= box.h + pad;
                    const container = (row, hits, center) => {
                        const p = [row[0], row[1], row[2]];
                        const kind = row[4] ?? "";
                        const baseName = (kind && doc.loot_names?.[kind]) || (kind === "ground-cache" ? t.radarLootGroundCache : kind === "buried-barrel-cache" ? t.radarLootBarrelCache : lootName(row[3], t));
                        const name = hits?.length ? `${baseName} · ${t.radarLootFindHere}: ${hits.slice(0, 4).map((hit) => `${hit.name} (${formatLootHitPct(hit.pct)})`).join(", ")}` : baseName;
                        const richKind = isRichLootContainer(row) ? kind : null;
                        const lootKind = kind || row[3] || null;
                        const containerFloor = lootFloorAt(p);
                        const otherFloor = containerFloor != null && containerFloor !== (floorNow ?? "base");
                        const title = containerFloor
                            ? `${name} · ${lootFloorTitle(containerFloor)}${richKind && RICH_LOOT_KEYS[richKind] ? ` · ${t.radarLootKeyNeeded}` : ""}`
                            : richKind
                                ? `${name} · ${t.radarLootFloorUnknown}${RICH_LOOT_KEYS[richKind] ? ` · ${t.radarLootKeyNeeded}` : ""}`
                                : name;
                        return {
                            center, target: { name, p, lootKind, lootRich: Boolean(richKind) },
                            tag: kind || row[3], icon: LOOT_ICON_PATH[lootIconOf(row[4], row[3])], color: lootRowColor(row, LOOT_COLOR),
                            opacity: otherFloor ? (richKind || hits?.length ? 0.45 : 0.28) : 1,
                            rich: !hits?.length && Boolean(lootG.rich) && Boolean(richKind),
                            title,
                            floor_badge: otherFloor ? lootFloorBadge(containerFloor) : null,
                        };
                    };
                    const otherFloors = [];
                    const regular = [];
                    const highlightedOther = [];
                    const highlightedSame = [];
                    for (const row of lootInDrawOrder(doc.loot ?? [])) {
                        const hits = row[4] ? kindHits[row[4]] : undefined;
                        if (!hits?.length && !(LOOT_ON && lootRowVisible(row, lootG)))
                            continue;
                        const center = toScreen(row[0], row[2]);
                        if (!visible(center, size || 6))
                            continue;
                        const marker = container(row, hits, center);
                        if (hits?.length)
                            (marker.floor_badge ? highlightedOther : highlightedSame).push(marker);
                        else
                            (marker.floor_badge ? otherFloors : regular).push(marker);
                    }
                    const highlighted = [...highlightedOther, ...highlightedSame];
                    const loose = LOOT_ON && lootG.loose ? filterRichLoose(doc.loose, richLooseMin).flatMap((row) => {
                        const center = toScreen(row[0], row[2]);
                        if (!visible(center, size || 7))
                            return [];
                        const summary = row[4].map(([name, price]) => `${name} (${formatLoosePriceShort(price, lang)} ₽)`).join(", ");
                        return [{
                                center, target: { name: `${t.radarLootRichLoose} · ${summary}`, p: [row[0], row[1], row[2]] },
                                opacity: op(row[0], row[1], row[2]), style: richLooseStyle(row[3]),
                            }];
                    }) : [];
                    const tankBattery = LOOT_ON && lootG.tbat ? (doc.tank_battery ?? []).flatMap((row) => {
                        const center = toScreen(row[0], row[2]);
                        if (!visible(center, size || 7))
                            return [];
                        return [{
                                center, target: { name: `${t.radarLootTankBattery} · ${row[3]}`, p: [row[0], row[1], row[2]] },
                                opacity: op(row[0], row[1], row[2]), style: TANK_BATTERY_STYLE,
                            }];
                    }) : [];
                    return element(WasmPanel, { svg: true, name: "map-loot", data: { size, regular: [...otherFloors, ...regular], loose: [...loose, ...tankBattery], highlighted }, onAction: selectMapPoint });
                })(),
                element(WasmPanel, { svg: true, name: "map-features", data: {
                        viewport, textScale: ts, switchExit: sel?.sw?.length ? sel.p : null,
                        switches: sel?.sw?.map((step) => ({
                            pin: pin({ name: `${step.kind === "exit" ? t.radarLayerPmc : swKind(step.kind, t)} → ${sel.name}`, p: step.p, sw: sel.sw }),
                            text: step.kind === "exit" ? t.radarLayerPmc : swKind(step.kind, t),
                        })) ?? [],
                        locks: layers.locks ? doc.locks.flatMap((lock) => {
                            const owned = Boolean(lock.key && myKeys.includes(lock.key));
                            if (myKeysOnly && !owned)
                                return [];
                            const lootText = LOCK_LOOT_ON ? lockLootText(lock.loot, t) : "";
                            const name = `${t.radarLayerLocks}${lock.type && lock.type !== "door" ? " · " + lock.type : ""}${lock.kn ? ` · 🔑 ${lock.kn}` : ""}${lootText ? ` · ${t.radarLockLoot}: ${lootText}` : ""}`;
                            return [{ pin: pin({ name, p: lock.p, keyId: lock.key }), owned, has_loot: LOCK_LOOT_ON && Boolean(lock.loot) }];
                        }) : [],
                        bosses: [...bossPins(layers.spawns ? doc.bosses ?? [] : [], false), ...bossPins(layers.cult ? doc.cultists ?? [] : [], true)],
                        roamingBosses: anyAt ? anyZones.map((boss, index) => ({ center: anyAt(index), cult: boss.cult, text: bossLabel(boss.z, t, 3) })) : [],
                        zones: layers.names && v.s >= ZONE_NAME_MIN_S ? (doc.zones ?? []).flatMap((zone, index) => {
                            const offset = zoneShown.get(index);
                            return offset === undefined ? [] : [{ p: zone.p, name: zone.name, offset }];
                        }) : [],
                        matchingLocks: [...(highlightKey ? doc.locks.flatMap((lock, index) => lock.key === highlightKey ? [
                                pin({ name: `🔑 ${t.radarKeyDoor}${lock.type === "trunk" ? " · " + t.radarLockTrunk : ""}`, p: lock.p }, `kl${index}`),
                            ] : []) : []), ...(focusedLootDoor ? [
                                { ...pin({ name: focusedLootDoor.kn ?? t.radarLootDoorsNear, p: focusedLootDoor.p, keyId: focusedLootDoor.key }), opacity: 1 },
                            ] : [])],
                    }, onAction: selectMapPoint }),
                (() => {
                    const documentMarker = (p, floor, name, index) => {
                        const hasFloor = floorLayers.length > 0 && (floor === null || floorLayers.some((layer) => layer.g === floor));
                        const other = hasFloor && floor !== viewFloor;
                        return { ...toScreen(p[0], p[2]), index, otherFloor: other, target: { name: hasFloor ? `${name} · ${floorName(floor)}` : name, p, floor: other ? floor ?? "base" : null, document: true } };
                    };
                    const documents = layers.documents && doc.slug === slug ? [
                        ...documentSpawns.map(([x, z, floor, name], index) => documentMarker([x, 0, z], floor, t[name], index)),
                        ...(localDocumentSpawns ?? []).flatMap(([x, y, z, names], index) => {
                            const additional = names.filter((name) => !documentSpawns.some(([sx, sz, , label]) => t[label] === name && Math.hypot(x - sx, z - sz) <= 2));
                            if (!additional.length)
                                return [];
                            const floor = autoFloor(floorLayers, x, y, z);
                            return [documentMarker([x, y, z], floor, bpDocSummary([x, y, z, additional]), documentSpawns.length + index)];
                        }),
                    ].sort((a, b) => Number(b.otherFloor) - Number(a.otherFloor)) : [];
                    const quests = layers.quests ? questTargets.map((quest, index) => {
                        const other = qOtherFloor(quest);
                        const floor = other ? qFloorOf(quest) : null;
                        return {
                            ...toScreen(quest.x, quest.z), story: Boolean(quest.story), alternative: Boolean(quest.alt), stale: Boolean(quest.stale),
                            floor: other ? floorName(floor) : null, label: labels.get(`q${index}`),
                            target: { name: questPickName(quest, other, floor), p: [quest.x, quest.y ?? myY, quest.z], questId: questArrowId(quest), floor: other ? floor ?? "base" : null, referenceQuest: quest.story ? null : quest.task },
                        };
                    }) : [];
                    const players = friends?.flatMap((friend) => {
                        if (friend.x == null || friend.z == null || friend.at == null)
                            return [];
                        const age = nowMs - friend.at;
                        if (age > FRIEND_HIDE_MS)
                            return [];
                        const name = `${friend.name} · ${friendAgo(age, t)}`;
                        return [{
                                ...toScreen(friend.x, friend.z), mid: friend.mid, color: friend.color, faded: age > FRIEND_DIM_MS,
                                heading: friend.yaw == null ? null : (friend.yaw * 180) / Math.PI - eff,
                                flash: friend.rx != null && nowMs - friend.rx < FRIEND_FLASH_MS,
                                target: { name, p: [friend.x, myY, friend.z] },
                            }];
                    }) ?? [];
                    const arrowRadius = 24 * (bigMe ? 1.25 : 1);
                    const arrows = me && layers.qarrows && arrowTargets.length ? computeQuestArrows({
                        me, toScreen, baseRadius: arrowRadius,
                        quests: arrowTargets.map((quest) => {
                            const other = qOtherFloor(quest);
                            return {
                                questId: questArrowId(quest), name: quest.name, x: quest.x, y: quest.y, z: quest.z, story: quest.story,
                                otherFloor: other, pickName: questPickName(quest, other, other ? qFloorOf(quest) : null),
                            };
                        }),
                    }).map((arrow) => ({ ...arrow, target: { p: arrow.p, name: arrow.pickName, questId: arrow.questId } })) : [];
                    const keySpawns = keySpawnGroups.filter((group) => group.map === slug).flatMap((group) => group.spawns.map((spot) => {
                        const floor = spot.floor ?? autoFloor(floorLayers, spot.p[0], spot.p[1], spot.p[2]);
                        const other = floorLayers.length > 0 && floor !== viewFloor;
                        const name = group.mixed ? `${group.name} · ${t.keySpawnsPileLine.replace("{map}", doc.name ?? slug).replace("{n}", group.spawns.length)}` : group.name;
                        return { ...toScreen(spot.p[0], spot.p[2]), color: group.color, label: group.short || group.name, other,
                            target: { name: `${name}${other ? ` · ${floorName(floor)}` : ""}`, p: spot.p, floor: other ? floor ?? "base" : null } };
                    }));
                    return element(WasmPanel, { svg: true, name: "map-markers", data: {
                            documents, quests, keySpawns, friends: players, partyQuests: partyMarkers, player: me ? { ...toScreen(me.x, me.z), heading: heading == null ? null : heading - eff, big: Boolean(bigMe), arrowRadius, arrows } : null,
                            reference: point ? { ...toScreen(point.p[0], point.p[2]), target: { name: point.name, p: point.p } } : null,
                        }, onAction: (event) => {
                            if (movedRef.current)
                                return;
                            if (event.floor !== null)
                                setFloor(event.floor);
                            if (event.referenceQuest && onReference) {
                                pick(null);
                                onReference({ kind: "quest", id: event.referenceQuest });
                                return;
                            }
                            pick({ name: event.name, p: event.p, questId: event.questId ?? undefined, document: event.document, partyQuest: event.partyQuest });
                        } });
                })())),
            !doc && element("div", { className: "radar-mapmsg" }, err ? t.radarMapError : t.radarMapLoading),
            sizeEdit && onSize && !mini && (element(fragment, null,
                element("div", { className: "radar-sizeedit", onPointerDown: (e) => e.stopPropagation(), onPointerMove: (e) => e.stopPropagation(), onPointerUp: (e) => e.stopPropagation(), onClick: (e) => e.stopPropagation(), onDoubleClick: (e) => e.stopPropagation() },
                    element("span", { className: "radar-size-val", "data-tool": "size-val" },
                        Math.round(shownW ?? wrapRef.current?.offsetWidth ?? 0),
                        " \u00D7 ",
                        Math.round(size)),
                    onSizeReset && element("button", { type: "button", className: "ghost", onClick: () => onSizeReset(), "data-tool": "size-reset" }, t.radarMapSizeReset),
                    element("button", { type: "button", onClick: () => setSizeEdit(false), "data-tool": "size-done" }, t.radarMapSizeDone)),
                onWidth && element("div", { className: "radar-rh r", onPointerDown: onHandleDown("r"), onPointerMove: onHandleMove, onPointerUp: onHandleUp, onPointerCancel: onHandleUp, onDoubleClick: (e) => e.stopPropagation(), "data-tool": "size-r", "aria-hidden": "true" }),
                element("div", { className: "radar-rh b", onPointerDown: onHandleDown("b"), onPointerMove: onHandleMove, onPointerUp: onHandleUp, onPointerCancel: onHandleUp, onDoubleClick: (e) => e.stopPropagation(), "data-tool": "size-b", "aria-hidden": "true" }),
                onWidth && element("div", { className: "radar-rh rb", onPointerDown: onHandleDown("rb"), onPointerMove: onHandleMove, onPointerUp: onHandleUp, onPointerCancel: onHandleUp, onDoubleClick: (e) => e.stopPropagation(), "data-tool": "size-rb", "aria-hidden": "true" }))),
            element(WasmPanel, { name: "map-toolbar", data: {
                    t: panelStrings(t, ["radarMap", "radarExpand", "radarCollapse", "radarAutoShot"], ["radarClose", "radarMinShort", "radarRaidLeftHint", "radarLootRichPriceHint", "refTitle"]),
                    hold, center: Boolean(view), rotate: !headingUp, close: Boolean(!mini && onMapClose), scale: v?.s,
                    age: mini ? null : mapAge, shot: !mini && hideBottom && autoShot?.enabled && onToggleAutoShot ? autoShot : null,
                    reference: !mini && Boolean(onReference),
                    layers: !mini && doc?.slug === slug ? {
                        spawns: spawnChips.map(layerControls), navigation: navigationChips.map(layerControls), loot: lootFilters,
                        side: data.raid_side ? (data.raid_side === "scav" ? t.radarSideScav : t.radarSidePmc) : null,
                        sideHint: t.radarSideHint,
                    } : null,
                    credit: showImg ? doc?.img?.credit : null, floor: doc?.img && showImg && floorNow ? floorName(floorNow) : null,
                    raidLeft, raidExact: Boolean(clock), hideBottom: !mini && onToggleBottom ? Boolean(hideBottom) : null,
                    hideSide: !mini && onToggleSide ? Boolean(hideSide) : null,
                }, onAction: (action) => {
                    if (typeof action !== "string") {
                        if (action.kind === "toggle_map_layer")
                            toggleChip(action.id);
                        else
                            handleLootControl(action);
                        return;
                    }
                    switch (action) {
                        case "reference":
                            onReference?.();
                            break;
                        case "shot":
                            onToggleAutoShot?.();
                            break;
                        case "hold":
                            stat("mth");
                            toggleHold();
                            break;
                        case "center":
                            stat("mtc");
                            centerMe();
                            break;
                        case "fit":
                            stat("mtf");
                            fit();
                            break;
                        case "rotate":
                            stat("mtr");
                            rotate();
                            break;
                        case "close":
                            onMapClose?.();
                            break;
                        case "bottom":
                            onToggleBottom?.();
                            break;
                        case "side":
                            onToggleSide?.();
                            break;
                    }
                } }),
            hideBottom && selInfo,
            !mini && !hideBottom && partyPanel && (element("section", { className: "radar-party-popup", "aria-label": t.partyTitle, onPointerDown: (event) => event.stopPropagation(), onDoubleClick: (event) => event.stopPropagation() }, partyPanel))),
        !mini && !hideBottom && ((doc && slug) || extraTools || onToggleAutoShot) && (element("div", { className: "radar-xtools" },
            doc && slug && (element(fragment, null,
                element("button", { type: "button", className: findOpen || findIds.length > 0 ? "on" : undefined, "aria-pressed": findOpen, onClick: () => setFindOpen((o) => !o), "data-tool": "find-loot" },
                    t.radarLootFindBtn,
                    findIds.length > 0 ? ` · ${findIds.length}` : ""),
                layers.qarrows && arrowQuestsAll.length > 0 && onToggleArrowFocus && (element("button", { type: "button", className: arrowPickOpen || arrowFocusSet.size > 0 ? "on" : undefined, "aria-pressed": arrowPickOpen || arrowFocusSet.size > 0, title: t.radarArrowPickHint, onClick: () => setArrowPickOpen((o) => !o), "data-tool": "arrow-pick" },
                    "\u27A4 ",
                    t.radarArrowPickBtn,
                    ": ",
                    arrowFocusSet.size > 0 ? arrowFocusSet.size : t.radarArrowPickAll)),
                onReference && element("button", { type: "button", onClick: () => { stat("rpo"); onReference("raid"); }, "data-tool": "prep" }, t.refRaid),
                PLAN_ON && element("button", { type: "button", className: planOpen ? "on" : undefined, "aria-pressed": planOpen, onClick: () => { if (!planOpen)
                        stat("plo"); setPlanOpen((o) => !o); }, title: t.radarPlanHint, "data-tool": "plan" }, t.radarPlan),
                LABEL_ON && element("button", { type: "button", className: labelMode ? "on" : undefined, "aria-pressed": labelMode, onClick: () => { setLabelMode((o) => !o); setLabelDraft(null); }, title: t.radarLabelHint, "data-tool": "label" }, t.radarLabelShort),
                onSize && (element("button", { type: "button", className: sizeEdit ? "on" : undefined, "aria-pressed": sizeEdit, onClick: () => { if (!sizeEdit)
                        stat("msz"); setSizeEdit((o) => !o); }, title: t.radarMapSizeHint, "data-tool": "size" }, t.radarMapSize)))),
            onToggleAutoShot && (element(WasmPanel, { name: "auto-shot-button", data: {
                    t: panelStrings(t, ["radarAutoShot"]), status: autoShot ?? null,
                }, onAction: onToggleAutoShot })),
            extraTools)),
        !mini && !hideBottom && arrowPickOpen && layers.qarrows && arrowQuestsAll.length > 0 && onToggleArrowFocus && (element(WasmPanel, { name: "arrow-picker", data: { hint: t.radarArrowPickHint, reset: arrowFocusSet.size > 0 && onClearArrowFocus ? t.radarArrowReset : null, choices: arrowQuestsAll, focused: [...arrowFocusSet] }, onAction: (id) => { if (id === null)
                onClearArrowFocus?.();
            else
                onToggleArrowFocus(id); } })),
        !mini && !hideBottom && (findOpen || findIds.length > 0) && (() => {
            const lootRows = doc?.loot ?? [];
            const search = (() => {
                const docKinds = new Set(lootRows.map((row) => row[4]).filter((kind) => !!kind));
                const unfilteredContainersOf = (item) => filterVisibleLootContainers(item.containers, docKinds);
                const mapContainersOf = (item) => filterVisibleLootContainers(item.containers, docKinds, excludedFindKinds, minFindPct);
                const containerText = (container) => `${container.name} ${formatLootHitPct(container.pct)}`;
                const activeContainers = new Map();
                let hasAnyUnfiltered = false;
                const picks = findPicks.map((item) => {
                    const containers = mapContainersOf(item);
                    const hasUnfiltered = unfilteredContainersOf(item).length > 0;
                    hasAnyUnfiltered ||= hasUnfiltered;
                    for (const container of containers) {
                        const existing = activeContainers.get(container.key);
                        if (!existing || container.pct > existing.pct)
                            activeContainers.set(container.key, container);
                    }
                    const hint = containers.length
                        ? containers.map((container) => `${container.name} (${formatLootHitPct(container.pct)})`).join(", ")
                        : hasUnfiltered ? t.radarLootFilteredOut : t.radarLootFindNone;
                    return { id: item.id, name: item.short_name || item.name, icon: item.icon ?? null, hint };
                });
                const results = findOpen ? findResults.map((item) => {
                    const containers = mapContainersOf(item);
                    const meta = containers.length
                        ? containers.map(containerText).join(" · ")
                        : unfilteredContainersOf(item).length > 0 ? t.radarLootFilteredOut : t.radarLootFindNone;
                    return { id: item.id, name: item.name, icon: item.icon ?? null, active: findIds.includes(item.id), meta };
                }) : [];
                const containerNames = [...activeContainers.values()].sort((a, b) => b.pct - a.pct).map(containerText);
                return {
                    open: findOpen, query: findQuery, hasSelection: findIds.length > 0, hideCaches: hideFindCaches,
                    minimumChance: minFindPct,
                    chanceOptions: FIND_LOOT_PCT_OPTIONS.map((value) => ({
                        value, label: value === 0 ? t.radarLootMinPctAll : `≥ ${value}%`,
                    })),
                    picks, results,
                    summary: containerNames.length ? `${t.radarLootFindHere}: ${containerNames.join(" · ")}`
                        : hasAnyUnfiltered ? t.radarLootFilteredOut : t.radarLootFindNone,
                };
            })();
            return element(WasmPanel, { name: "map-loot-controls", data: {
                    search,
                    t: panelStrings(t, [], [
                        "radarLootMinPctHint", "radarLootNoCachesHint",
                        "radarLootNoCachesBtn", "radarLootFindPlaceholder", "radarLootFindClear",
                    ]),
                }, onAction: handleLootControl });
        })(),
        !mini && !hideBottom && questNote && element("div", { className: "radar-note" }, questNote),
        !mini && !hideBottom && questModeNote && element("div", { className: "radar-note" }, questModeNote),
        !mini && !hideBottom && showQuestContent && layers.quests && data.map?.id && (element("div", { className: "radar-manual" },
            element("button", { type: "button", className: "radar-mini-btn", onClick: () => setPickOpen((v) => !v), "aria-expanded": pickOpen, title: t.radarManualHint },
                t.radarManualBtn,
                manualHere ? ` · ${manualHere}` : "",
                " ",
                pickOpen ? "▴" : "▾"),
            pickOpen && (element("div", { className: "radar-pick-list" },
                element("div", { className: "radar-note" }, t.radarManualHint),
                element("label", { className: "radar-pick-row" }, element("input", { type: "checkbox", checked: pickAll, onChange: (e) => setPickAll(e.target.checked) }), t.radarManualAll),
                element("input", { type: "search", placeholder: t.radarManualSearch, value: pickSearch, onChange: (e) => setPickSearch(e.target.value), style: { width: "100%" } }),
                pickList === "loading" || pickList == null ? (element("div", { className: "radar-note" }, "\u2026")) : pickList.length === 0 ? (element("div", { className: "radar-note" }, t.radarManualNone)) : (pickList.filter((q) => q.name.toLocaleLowerCase().includes(pickSearch.trim().toLocaleLowerCase())).map((q) => (element("label", { key: q.id, className: "radar-pick-row" },
                    element("input", { type: "checkbox", checked: q.started || mineHere.has(q.id), disabled: q.started && !mineHere.has(q.id), onChange: () => toggleManualStarted(qmKey, q.id) }),
                    element("span", null, q.name),
                    q.started && !mineHere.has(q.id) && element("span", { className: "radar-note" },
                        " \u00B7 ",
                        t.radarManualFromLog))))))))),
        !mini && !hideBottom && doc?.img && showImg && doc.img.layers.length > 0 && (element(WasmPanel, { name: "map-chips", data: {
                heading: t.radarFloor, floors: true,
                chips: [{ id: "auto", name: t.radarFloorAuto + (floor === "auto" ? ` · ${floorName(floorAuto)}` : ""), on: floor === "auto" }, { id: "base", name: t.radarFloorBase, on: floor === "base" }, ...doc.img.layers.map(({ g }) => ({ id: g, name: floorName(g), on: floor === g }))],
            }, onAction: pickFloorChip })),
        !hideBottom && selInfo,
        labelMode && !mini && !hideBottom && slug && (element("div", { className: "radar-labelrow" }, labelDraft ? (element(fragment, null,
            element("input", { autoFocus: true, value: labelDraft.text, maxLength: 24, placeholder: t.radarLabelText, onChange: (e) => setLabelDraft({ ...labelDraft, text: e.target.value }), onKeyDown: (e) => { if (e.key === "Enter" && labelDraft.text.trim()) {
                    stat("lbl");
                    saveLabels({ ...myLabels, [slug]: [...(myLabels[slug] ?? []), { p: labelDraft.p, text: labelDraft.text.trim() }] });
                    setLabelDraft(null);
                } } }),
            element("button", { type: "button", disabled: !labelDraft.text.trim(), onClick: () => { stat("lbl"); saveLabels({ ...myLabels, [slug]: [...(myLabels[slug] ?? []), { p: labelDraft.p, text: labelDraft.text.trim() }] }); setLabelDraft(null); } }, t.radarLabelSave),
            element("button", { type: "button", onClick: () => setLabelDraft(null) }, t.radarLabelCancel))) : (element("span", null, t.radarLabelPick)))),
        PLAN_ON && planOpen && !mini && !hideBottom && slug && (element(PlanPanel, { t: t, plans: plans.filter((p) => p.map === slug), plan: plan, done: planDone, hereGroup: hereGroup, me: planMe, exit: planEx, warns: planWarn, autoLeftSec: raidLeft, keys: planKeys, onSelect: setPlanId, onNew: () => {
                const np = { id: newPlanId(), map: slug, name: "", spawn: null, stops: [] };
                upPlans((o) => [...o, np]);
                setPlanId(np.id);
            }, onChange: (np) => {
                // 11-17 정류장을 지우거나 순서를 바꾸면 '지남' 표시도 그 정류장을 따라간다(순번만 기억해 옆 정류장으로 옮겨 붙었다)
                if (plan && np.id === plan.id && np.stops !== plan.stops && planDone.size)
                    setPlanDone(remapDone(plan.stops, np.stops, planDone));
                upPlans((o) => o.map((x) => (x.id === np.id ? np : x)));
            }, onDelete: (id) => {
                upPlans((o) => o.filter((x) => x.id !== id));
                setPlanId(null);
            }, onAddMe: () => me && addStop([me.x, me.y, me.z], t.radarPlanMe), onImport: (np) => {
                stat("pli");
                upPlans((o) => [...o, np]);
                if (np.map === slug)
                    setPlanId(np.id);
            }, onResetDone: () => setPlanDone(new Set()) }))));
}
