import { PEEK_OFF, peekStep, peekModRecord } from "./miniPeek.js";
import { element, fragment } from "./view.js";
import { cssPixelScale } from "./cssScale.js";
import { effect as viewEffect, memo as viewMemo, reference as viewRef, state as viewState } from "./view.js";
import { syncManualStarted, onManualStartedChange, clearManualStarted } from "./manualStarted.js";
import { RepeatableTasks } from "./RepeatableTasks.js";
import { ForkUpdates, forkUpdateOffer } from "./ForkUpdates.js";
import { ENGINE_API, enginePort, DEFAULT_ENGINE_PORT } from "./engine.js";
import { emit, emitTo, listen } from "./desktop.js";
import { invoke, getAppVersion } from "./desktop.js";
import { getCurrentWindow, PhysicalPosition, PhysicalSize, LogicalSize, primaryMonitor, currentMonitor, availableMonitors, Window as TauriWindow } from "./desktop.js";
import { openUrl } from "./desktop.js";
import { open as openFolderDialog, ask } from "./desktop.js";
import { T, dataLang } from "./i18n.js";
import { useParty, setPartyRemoteOff, partyQuestsForMap } from "./party.js";
import { setStatSink, stat } from "./statBus.js";
import { holdStep, HOLD_START } from "./cursorHold.js";
import { effectiveFaction, filterFactionQuests } from "./factionQuests.js";
import { diag, diagBlock } from "./diagLog.js";
import { RadarPanel, RADAR_SIZE_KEY, loadRadarSize, RADAR_WIDTH_KEY, loadRadarWidth, RADAR_MINI_KEY, RADAR_MINI_SIZE_KEY, RADAR_MAP_ALPHA_KEY, RADAR_PIP_POS_KEY, loadMiniSize, loadMapAlpha } from "./Radar.js";
import { prefetchMap, loadMapTextScale, saveMapTextScale } from "./RadarMap.js";
import { SetupCheck, SafetyNote } from "./SetupCheck.js";
import { QuestScreenshotImport } from "./QuestScreenshotImport.js";
import { MAP_SHARE_ASKED_KEY, MAP_SHARE_KEY, MapShareSettings, fetchMapShareClosed, loadMapShareAsked, loadMapShareOn, useMapShareAuto } from "./MapShare.js";
import { Icon } from "./Icon.js";
import { chooseHelpMode, captureScale, boxMismatch, refitBox, refitStreak, defaultScaleOf, nextScanStreak, scanFitBox, resetGeo, SCAN_STREAK_N, SCAN_STREAK_USER } from "./captureHelp.js";
import { CARD_FONT_BUMP_KEY, CARD_FONT_DEFAULT, cardFontOptions, resolveCardFontSize } from "./cardFont.js";
import { PLAYER_LEVEL_MAX, PLAYER_LEVEL_MIN, loadPlayerLevel, parsePlayerLevelInput, savePlayerLevel } from "./fleaLevel.js";
import { itemPriceColorTier } from "./priceColor.js";
import { sameAutoShot } from "./autoShot.js";
import { MINI_LABEL, detachedMapBounds } from "./MiniWindow.js";
import { sellAdvice, stillNeeded, WEAK_ALTERNATIVES } from "./sellAdvice.js";
import { isPermissionGranted, requestPermission, sendNotification } from "./desktop.js";
import { loadAlarms, saveAlarms, upsertAlarm, removeAlarm } from "./priceAlarm.js";
import { AlarmLine, AlarmList } from "./AlarmPanels.js";
import { currentWebUi, loadWebUi, rustUi, panelStrings, WasmPanel } from "./WasmPanel.js";
import { loadLead, loadTraders, minutesLeft, RST_LEAD_KEY, RST_LEADS, RST_ON_KEY, RST_TRADERS_KEY } from "./traderReset.js";
const APP_VERSION = await getAppVersion();
// 11-04 첫 설정 도움: 한 번이라도 F2 로 아이템을 읽은 적 있음 / 도움 상자를 닫은 시각
const EVER_OK_KEY = "tarkov.everReadItem";
const CAPTURE_HELP_DISMISS_KEY = "tarkov.captureHelpDismissedAt";
// 11-19 도움 상자에서 누른 뒤 아직 회복 못 한 행동(설치 단위) — {"n":횟수,"last":"capture"|"autoscale"|"manual"}.
// 통계: 캡처·배율 버튼 누름의 절반이 설치 3곳에서 나왔고 회복은 2~6회뿐(배율 자동 1인 평균 6.5회). 세션마다 0 으로 돌아가
// 껐다 켜면 같은 버튼을 또 권했다 → 앱을 다시 켜도 기억하고, 3번이 넘으면 캡처 버튼 대신 툴팁 안내·설명서만 보인다
const HELP_ACTIONS_KEY = "tarkov.captureHelp.actions";
function loadHelpActions() {
    try {
        const j = JSON.parse(localStorage.getItem(HELP_ACTIONS_KEY) || "null");
        if (j && typeof j.n === "number" && typeof j.last === "string")
            return { n: Math.max(0, Math.min(99, j.n)), last: j.last };
    }
    catch { }
    return { n: 0, last: "" };
}
function saveHelpActions(v) {
    try {
        if (v.n > 0)
            localStorage.setItem(HELP_ACTIONS_KEY, JSON.stringify(v));
        else
            localStorage.removeItem(HELP_ACTIONS_KEY);
    }
    catch { }
}
// One-shot dismiss for the "run as administrator" diagnostic banner. We
// remember it forever per machine so users who already moved to elevated
// shortcuts never see it again. Clearing localStorage brings it back.
const ADMIN_BANNER_DISMISS_KEY = "tarkov.adminBannerDismissed";
// 11-19 이번 실행에 조회 키(F2)가 한 번이라도 앱에 닿았나 — 게임이 관리자 권한으로 돌면 일반 권한 앱엔 키가 안 온다
let f2Reached = false;
// 게임이 앞에 있던 분(이번 실행) — 이만큼 지나도 F2 가 없으면 관리자 안내를 다른 배너보다 먼저 띄운다
const ADMIN_FIRST_AFTER_GM_MIN = 2;
// Server-driven announcement (editable live via /announcement-admin, no app
// release). Shown at most once per local day, and again whenever the content
// changes. ANNOUNCE_SEEN_KEY stores {id, date} of the last time we showed it.
// Hideout levels: {[stationId]: currentLevel}. Persisted across sessions.
const HIDEOUT_LEVELS_KEY = "tarkov.hideoutLevels";
// 카드에서 직접 '달성' 표시한 퀘스트 id — 서버(모드)별 (피드백 #49-②).
// 이미 안내한 프레스티지 시각(모드별) — 같은 프레스티지로 두 번 묻지 않도록.
// 11-27 이미 처리한 퀘스트 초기화(와이프·새 시즌) 감지 시각(모드별) — 엔진 reset_by_mode
function computeLootTier(rubPerSlot, hasQuestOrHideout, hasKappa, rare) {
    return rustUi().compute_loot_tier(rubPerSlot, hasQuestOrHideout, hasKappa, rare);
}
// 마지막 진단 호출이 왜 실패했는지(사이드카가 끝내 안 뜰 때 sidecar_fail 에 실어 보낸다)
let lastDiagErr = "";
async function fetchDiagnostics() {
    const result = await rustUi().game_diagnostics(ENGINE_API);
    lastDiagErr = result.error;
    return result.data;
}
const FEEDBACK_EMAIL = "floe9235@gmail.com";
const KAKAOPAY_URL = "https://qr.kakaopay.com/Ej8AkkdEJ";
const PAYPAL_URL = "https://paypal.me/tarkovoverlay";
// Anonymous usage stats — user-controlled, opt-in. Points at the user's
// own Cloudflare Worker (api.aquapado.com → D1) so all data lives on their
// own infra; no third-party analytics service is involved. Failures are
// always silent so a network blip never affects UX.
// 11-07 시작 카드(처음 5분: F2·스크린샷 키·⚙ + 사용 설명서) — 첫 조회가 성공하거나 "알겠어요"를 누르면 끝. 이미 조회 기록이 있는 PC 는 안 띄움
const START_DONE_KEY = "tarkov.startCardDone";
// 11-08 첫 사용자 둘러보기 — 머리글 버튼을 하나씩 짚는 단계 패널. 처음 PC 에서 자동, 설정에서 다시 보기.
const TOUR_DONE_KEY = "tarkov.tourDone";
const TOUR = [
    { id: "welcome", sel: null },
    { id: "f2", sel: '[data-tour="f2"]' },
    { id: "drag", sel: '[data-tour="drag"]' },
    { id: "hist", sel: '[data-tour="hist"]' },
    { id: "map", sel: '[data-tour="map"]' },
    // 11-19 통계: 15단계 중 지도 안 3단계(칩·내 탈출구·도구)와 나란히 3단계를 각각 하나로 — 끝까지 본 사람 42%
    { id: "mapin", sel: ".radar-layers", open: "map" },
    { id: "party", sel: ".radar-party-btn", open: "map" },
    { id: "wideall", sel: ".wide-pane", open: "wide" },
    { id: "gear", sel: '[data-tour="gear"]' },
    { id: "hide", sel: '[data-tour="hide"]' },
    { id: "end", sel: null },
];
const FEEDBACK_DIAG_KEY = "tarkov.feedbackDiag";
// 피드백 #58(11-07) '마우스를 올리면 비켜 주기' — 게임이 앞에 있을 때 커서가 카드·미니맵 위면 투명 + 클릭은 게임으로(기본 꺼짐).
// 예전(1.3.0 전)엔 #55 버그로 카드에 마우스를 올리면 게임이 앞으로 와 오버레이를 덮었는데, 그걸 '장비창 위 미니맵 치우기'로 쓰던 사용자가 있었다.
// 포커스를 뺏는 옛 방식은 전체 화면 최소화(#55)가 같이 오므로 쓰지 않고, 투명 + 클릭 투과로만 비켜 준다.
const HOVER_DODGE_KEY = "tarkov.hoverDodge";
// 11-08 비켜 주기 예외 키 — 누른 채 올리면 비키지 않고 평소처럼 누를 수 있다. ctrl|shift|alt|none(기본 ctrl, 사용자 제안)
const HOVER_DODGE_MOD_KEY = "tarkov.hoverDodgeMod";
const DODGE_MOD_BIT = { ctrl: 1, shift: 2, alt: 4, none: 0 };
// 11-08 피드백 개인 답장 — 공지 응답(6시간 공용 캐시)에 실린 암호문 중 내 설치 ID 로 풀리는 것만 '개발자 답장'으로.
// 꼬리표 = SHA-256("reply-id:"+설치ID) 앞 16자, 키 = SHA-256("reply-key:"+설치ID)(AES-GCM). 본 것(n = 답장 시각)은 기억.
// 1.3.1 자동 조회(F2 없이 툴팁이 뜨면) — 기본 꺼짐. 0.25초마다 커서를 보고, 멈춰 있을 때만 사이드카에 툴팁 여부를 묻는다
const AUTO_LOOKUP_KEY = "tarkov.autoLookup";
const AUTO_HOTKEY_KEY = "tarkov.autoHotkey"; // 12-04 자동 조회 켜고 끄기 단축키(빈 값 = 없음, 기본)
const AUTO_TICK_MS = 250;
const STATUS_PAGE_URL = "https://tarkov.aquapado.com/status/";
const GUIDE_URL = "https://tarkov.aquapado.com/guide/";
// 11-04 앱 → 가이드 연결. UI 언어별 가이드(ko=/guide/, 그 밖은 /guide/<lang>/ — en·ru·zh),
// src=app 은 GA4 에서 앱발 방문을 세려는 표식(페이지는 무시한다).
function guideBase(lang) {
    return GUIDE_URL + (lang === "ko" ? "" : `${lang}/`);
}
// 11-20 GA4 채널 분리: src=app(콘솔이 셈)은 그대로 두고 utm 을 더한다. utm_content = 버튼(경로 첫 부분: key·item·quest·hideout·manual…)
const appUtm = (content) => `utm_source=overlay&utm_medium=app&utm_content=${encodeURIComponent(content || "home")}`;
function guideUrl(lang, path) {
    const [p, hash] = path.split("#");
    return `${guideBase(lang)}${p}${p.includes("?") ? "&" : "?"}src=app&${appUtm(p.split(/[/?]/)[0])}${hash ? "#" + hash : ""}`;
}
// 사이드카 연결 실패 문구(F2·이름 조회 공통). 파일 없음(백신 격리 추정) > 복구 포기 > 켜지는 중(시작 45초 안) > 자동 복구 중(3번 연속이면 백신 한 줄 덧붙임)
// 11-09 통계: 시세 엔진이 24초 안에 못 뜨는 PC(sidecar_fail probe_refused, 14일 16명)에선 첫 조회가 '연결 실패 — 자동 복구 중'으로
// 보였다 — 고장이 아니라 첫 실행 OCR 모델 로딩(백신 검사까지 1분 가까이). 시작 직후엔 '켜지는 중'으로.
const APP_STARTED_AT = Date.now();
const SIDECAR_STARTING_MS = 45_000;
function sidecarErrorText(s, dead, missing, fails, blocked = false, portBusy = false, reason = "") {
    if (dead && reason.includes("1073741795")) return s.sidecarCpuUnsupported;
    if (blocked)
        return s.sidecarBlocked;
    if (missing)
        return s.sidecarMissing;
    if (portBusy)
        return s.sidecarPortBusy;
    if (dead)
        return s.sidecarDead;
    if (Date.now() - APP_STARTED_AT < SIDECAR_STARTING_MS)
        return s.connStarting;
    return fails >= 3 ? `${s.connError} ${s.connErrorAvHint}` : s.connError;
}
function openGuide(lang, path) {
    stat("gd"); // 11-09 하루 요약: 앱에서 가이드를 연 횟수
    openUrl(guideUrl(lang, path)).catch((e) => {
        console.warn("guide: openUrl failed", e);
    });
}
function getRemoteAnnouncementText(lang, a) {
    switch (lang) {
        case "ko":
            return a.ko || a.en;
        case "ru":
            return a.ru || a.en || a.ko;
        case "zh":
            return a.zh || a.en || a.ko;
        case "en":
            return a.en || a.ko;
    }
}
// 11-28 통계 세션 요청(사람들이 서비스 상태를 본 이유): where = 아래 줄(status_bar)·오류 안내(status_err) — GA4 utm_content.
// why = 오류 안내일 때 그 오류 종류 한 단어(개인정보 아님)
const openStatusPage = (lang, where = "status", why = "") => {
    openUrl(`${STATUS_PAGE_URL}?lang=${lang}&src=app&${appUtm(where)}${why ? `&why=${encodeURIComponent(why)}` : ""}`).catch((e) => {
        log(`status: openUrl failed — ${String(e)}`);
    });
};
const RELEASES_PAGE_URL = "https://github.com/matt14509/tarkov-price-overlay/releases";
function openDownloads() {
    void openUrl(RELEASES_PAGE_URL).catch((error) => log(`update: open releases page failed: ${String(error)}`));
}
// Application identity and telemetry are owned by Rust. Browser events only
// report user actions and forward counters from secondary windows.
const STATS_NOTICE_KEY = "tarkov.statsNoticeShown";
const IS_MAIN_WINDOW = !new URLSearchParams(window.location.search).get("window");
const initInstallId = () => rustUi().init_install_id();
const loadStatsEnabled = () => rustUi().telemetry_enabled();
const loadStatsNoticeShown = () => localStorage.getItem(STATS_NOTICE_KEY) === "true";
const reportEvent = (type, detail, ts) => rustUi().telemetry_report(type, detail, ts);
function dailyAdd(key, n = 1) {
    if (!IS_MAIN_WINDOW) {
        void emitTo("main", "daily-add", { k: key, n }).catch(() => {});
        return;
    }
    rustUi().telemetry_count(key, n);
}
const dailyLat = (ms) => rustUi().telemetry_latency(ms);
const dailySample = (key, value) => rustUi().telemetry_sample(key, value);
const dailyStages = (timing) => rustUi().telemetry_stages(timing);
const countLookupMeta = (result) => rustUi().telemetry_lookup(result);
const takeSiteCounts = (counts) => rustUi().telemetry_site_counts(counts);
const markFirstRun = () => rustUi().telemetry_mark_first_run();
const noteFirstOutcome = (ok) => rustUi().telemetry_first_outcome(ok);
function lookupFailKey(e) {
    return e instanceof Error && e.name === "AbortError" ? "fto" : e instanceof TypeError ? "fcr" : "fhe";
}
function countDetailsOpen(e) {
    if (!e.currentTarget.parentElement?.open) dailyAdd("dop");
}
setStatSink(dailyAdd);
rustUi().telemetry_start(APP_VERSION, IS_MAIN_WINDOW);
if (IS_MAIN_WINDOW) {
    const onErr = () => rustUi().telemetry_error();
    window.addEventListener("error", onErr);
    window.addEventListener("unhandledrejection", onErr);
    window.addEventListener("beforeunload", () => rustUi().telemetry_persist());
}
// Privacy-preserving nomatch reason for telemetry — NEVER the raw OCR text,
// just a coarse category so the dashboard can tell a capture/alignment miss
// ("empty" = nothing read, "junk" = too short / no letters → region likely
// misaligned) apart from a genuine OCR misread or new item ("no_match").
const hideToTray = () => {
    invoke("hide_to_tray").catch(() => { });
};
// Mailto fallback — kept as a secondary option for users who'd rather email
// (e.g. to attach a screenshot). The primary path is now the in-app form
// that POSTs to FEEDBACK_ENDPOINT so feedback lands in the DB directly.
const sendFeedback = (lang) => {
    const t = T[lang];
    const subject = encodeURIComponent(t.feedbackSubject);
    const body = encodeURIComponent(t.feedbackBody.replace("{version}", APP_VERSION));
    const url = `mailto:${FEEDBACK_EMAIL}?subject=${subject}&body=${body}`;
    openUrl(url).catch((e) => {
        log(`feedback: openUrl failed — ${String(e)}`);
    });
};
// Downscale + compress an image blob to a JPEG data URL so feedback
// screenshots stay small (~100KB) for the base64-in-DB store. Caps the
// longest edge at 1280px; falls back to the original data URL if anything
// in the canvas path throws.
const compressImage = (blob) => rustUi().compress_feedback_image(blob);
// In-app feedback → user's own backend (api.aquapado.com → Neon). Explicit
// user action, so NOT gated on stats consent. install_id is attached so the
// dev can spot duplicate reports from one user; it's an anonymous UUID.
const submitFeedback = (message, image) => rustUi().submit_feedback(APP_VERSION, message, image);
// 11-23 공식 빌드 확인 표식(bp)을 서버 기능에 붙인다(통계 세션 넘김 — 지금은 서버가 기록만, 막기는 나중 판).
// 파티 = 입장 주소 · 엔진 = 사이트 연동(/health)·백업 내보내기·지도 자료 보내기. 키는 Tauri 쪽에서 관리한다.
// 시작 때와 30분마다 앱이 계산해 넘긴다(같은 PC 안 요청). 지도 자료는 설치 번호를 보내지 않으므로 익명 ID 로 계산한 값을 따로 준다.
const refreshBuildIdent = () => rustUi().refresh_identity(ENGINE_API, APP_VERSION, IS_MAIN_WINDOW);
// 11-23 점검: 엔진은 표식·손 '진행 중' 표시를 메모리에만 들고 있어, 엔진만 다시 뜨면(충돌 뒤 재시작·포트를 바꿔 다시 뜸·
// 포트가 풀려 늦게 뜸) 다음 주기(표식 30분·손 표시 3분)까지 비었다 → 그런 알림을 받으면 엔진이 뜰 즈음 두 번 다시 보낸다(같은 PC 안 요청).
function resendEngineState() {
    for (const ms of [12000, 35000]) {
        window.setTimeout(() => {
            void refreshBuildIdent();
            void syncManualStarted();
        }, ms);
    }
}
const RADAR_POLL_MS = 150;
// 시세 나이 배지 — 사이드카가 네트워크 대신 디스크 스냅샷을 쓰고 있거나(패치 당일 등) 카탈로그가 3시간 넘게 못 갱신됐을 때만
function staleNote(result, t) {
    const notice = rustUi().price_freshness_notice(result);
    if (!notice) return null;
    return element("div", { className: "price-stale", title: t.priceStaleHint },
        element(Icon, { name: "clock" }), " ", t[notice.key].replace("{n}", String(notice.n)));
}
const log = (msg) => {
    invoke("log_msg", { msg }).catch(() => { });
};
/** fetch with ONE retry on a pure network failure ("Failed to fetch" =
 *  connection refused). That's the window where the sidecar is
 *  restarting (crash recovery) or still cold-starting — a second attempt
 *  1.5s later usually lands. Abort (user timeout) is NOT retried. */
function overlayFleaPrices(result) {
    return rustUi().overlay_flea_prices(result?.flea_last_low, result?.flea_price);
}
const fetchAmmo = (lang) => rustUi().load_ammo(ENGINE_API, lang);
// 카드 블록 키(설정 '표시 순서'와 secStyle 이 같이 쓴다). 기본값 = 지금까지의 JSX 순서.
const SECTION_KEYS = [
    "buyFor",
    "bartersFor",
    "bartersUsing",
    "craftsFor",
    "craftsUsing",
    "gunsmith",
    "hideoutNeeds",
    "ammoMatrix",
    "quests",
];
const ALARM_ON_KEY = "tarkov.priceAlarmOn"; // 11-08 가격 알람(기본 꺼짐) — 알람 목록은 priceAlarm.js
// 11-20 사용자: 이 판에서는 가격 알람을 뺀다(설정 줄·카드 🔔·판정 모두 숨김, 코드는 그대로). 다른 판에서 이 값을 켜서 쓴다.
const PRICE_ALARM_ON = false;
// 11-19 넓은 범위 찾기로 자동 조정한 상자의 값 — 지금 상자가 이것과 같으면 사용자가 손댄 상자가 아니므로 다시 조정해도 된다
const SCAN_FIT_KEY = "tarkov.capture.scanFit";
const scanFitText = (b) => `${b.offsetX},${b.offsetY},${b.width},${b.height}`;
function loadScanFit() {
    try {
        return localStorage.getItem(SCAN_FIT_KEY);
    }
    catch {
        return null;
    }
}
function saveScanFit(b) {
    try {
        localStorage.setItem(SCAN_FIT_KEY, scanFitText(b));
    }
    catch { /* 저장 못 해도 이번 조정은 유지 */ }
}
// 11-19 '되돌리기'로 돌아간 상자 — 이 상자 그대로면 다시 자동으로 옮기지 않는다(사용자가 고른 것)
const SCAN_FIT_OFF_KEY = "tarkov.capture.scanFitOff";
function loadScanFitOff() {
    try {
        return localStorage.getItem(SCAN_FIT_OFF_KEY);
    }
    catch {
        return null;
    }
}
// 11-19 마지막 조회 때 게임 모니터 크기 — '초기화' 버튼이 이 모니터 배율의 기본값으로 되돌린다
const LAST_MON_KEY = "tarkov.capture.lastMon";
function saveLastMon(w, h) {
    try {
        localStorage.setItem(LAST_MON_KEY, `${w}x${h}`);
    }
    catch { /* 없으면 주 모니터로 */ }
}
async function gameMonitorScale() {
    try {
        const m = /^(\d+)x(\d+)$/.exec(localStorage.getItem(LAST_MON_KEY) ?? "");
        if (m)
            return captureScale(+m[1], +m[2]);
    }
    catch { /* 아래로 */ }
    try {
        const mon = await primaryMonitor();
        if (mon)
            return captureScale(mon.size.width, mon.size.height);
    }
    catch { /* 아래로 */ }
    return 1;
}
function initialUiLanguage() {
    for (const language of navigator.languages?.length ? navigator.languages : [navigator.language]) {
        const base = language?.toLowerCase().split("-")[0];
        if (["ko", "en", "ru", "zh"].includes(base)) return base;
    }
    return "en";
}
const DEFAULT_REGION = {
    offsetX: 10,
    offsetY: -75,
    width: 300,
    height: 70,
    groundOffsetX: -80,
    groundOffsetY: 30,
    groundWidth: 160,
    groundHeight: 30,
    lang: initialUiLanguage(),
    gameMode: "regular",
    hideDelaySec: 5,
    autoHide: true,
    showCraftsUsing: true,
    showBuyFor: true,
    showBartersFor: true,
    showBartersUsing: true,
    showCraftsFor: true,
    showHideoutNeeds: true,
    showQuests: true,
    completedQuestDisplay: "dim",
    faction: "auto",
    detailsOpenDefault: true,
    fontSize: CARD_FONT_DEFAULT,
    opacity: 100,
    bgOpacity: 85,
    showLootTier: true,
    showSellAdvice: true,
    showAmmoMatrix: true,
    sectionOrder: [...SECTION_KEYS],
};
const STORAGE_KEY = "tarkov.captureRegion";
const POSITION_KEY = "tarkov.windowPosition";
const RADAR_SCAV_KEY = "tarkov.radar.showScav";
const RADAR_STORY_KEY = "tarkov.radar.story"; // 지도에 띄울 스토리 챕터 id("" = 안 띄움, "all" = 전부) — 게임이 스토리 진행을 로그에 안 남겨 사용자가 고른다
// 새 스크린샷이 이보다 오래됐으면 지도를 자동으로 띄우지 않는다(앱을 늦게 켰을 때 옛 스크린샷으로 뜨지 않게)
const RADAR_MIN_OPACITY = 90;
// 지도 나란히 모드: 창을 지금 있는 모니터에 꽉 채우고 왼쪽 카드 + 오른쪽 전체 지도. 끄면 저장해 둔 위치·원래 크기로
const WIDE_KEY = "tarkov.wideMode";
// 11-28 피드백 #67: "0" = 레이드가 끝나도 미니맵 그대로(기본 = 레이드 끝에 숨기고 다음 레이드 로딩 때 다시 띄움)
const WIDE_PREV_POS_KEY = "tarkov.wideMode.prevPos";
// 나란히 모드 창을 사용자가 끌어서 바꾼 크기·위치(물리 px). 없으면 모니터 전체(11-04 피드백 #54)
const WIDE_RECT_KEY = "tarkov.wideMode.rect";
const HOTKEY_KEY = "tarkov.hotkey";
const TOGGLE_HOTKEY_KEY = "tarkov.toggleHotkey";
const FLEA_HOTKEY_KEY = "tarkov.fleaHotkey";
const DEFAULT_FLEA_HOTKEY = "Alt+Shift";
const FLEA_PRICE_GAP_KEY = "tarkov.fleaPriceGap";
const DEFAULT_FLEA_PRICE_GAP = 20;
// "조회 키를 게임에도 전달": RegisterHotKey 대신 키 상태만 엿들어 게임 스크린샷 키와 같은 키를 쓸 수 있게
const HOTKEY_PASSTHROUGH_KEY = "tarkov.hotkeyPassthrough";
const SOUND_KEY = "tarkov.soundOn";
const PIN_KEY = "tarkov.pinned";
// 11-07 사용자: "트레이로만 있으니 사람들이 찾기 어렵다" → 기본은 작업표시줄에 보이고, 설정에서 끄면 트레이로만(tauri.conf skipTaskbar=false)
const TASKBAR_KEY = "tarkov.showInTaskbar";
const SETTINGS_HEIGHT_KEY = "tarkov.settingsHeight";
const QUEST_DISPLAY_MODE_KEY = "tarkov.questDisplayMode";
const HIDEOUT_MGMT_LEVEL_KEY = "tarkov.hideoutMgmtLevel";
// User-overridden card width (px). null = auto (scales with fontSize).
// Set by dragging the resize handle in the card's bottom-right corner.
const CARD_WIDTH_KEY = "tarkov.cardWidth";
// User-overridden card height (px). null = auto (fits content, clamped to
// screen). Set by dragging the resize handle in the card's bottom-right corner.
const CARD_HEIGHT_KEY = "tarkov.cardHeight";
const REFERENCE_HEIGHT_KEY = "tarkov.referenceHeight";
// Capture-region preview anchor mode. "center" pins the rectangles to the
// primary monitor center while the user adjusts sliders (so rectangles stay
// put for fine adjustment); "cursor" keeps the legacy cursor-following
// behavior for users who prefer to align against a real hover. Persisted
// because the user usually settles on one approach and keeps it.
const PREVIEW_ANCHOR_KEY = "tarkov.previewAnchorMode";
function loadPreviewAnchorMode() {
    const v = localStorage.getItem(PREVIEW_ANCHOR_KEY);
    return v === "cursor" ? "cursor" : "center";
}
function loadCardWidth() {
    const raw = localStorage.getItem(CARD_WIDTH_KEY);
    if (raw == null)
        return null;
    const n = parseInt(raw, 10);
    if (!Number.isFinite(n))
        return null;
    return Math.max(CARD_W_MIN, Math.min(CARD_W_MAX, n));
}
function loadCardHeight() {
    const raw = localStorage.getItem(CARD_HEIGHT_KEY);
    if (raw == null)
        return null;
    const n = parseInt(raw, 10);
    if (!Number.isFinite(n))
        return null;
    return Math.max(CARD_H_MIN, n);
}
function loadQuestDisplayMode() {
    const v = localStorage.getItem(QUEST_DISPLAY_MODE_KEY);
    return v === "pvp" ? "pvp" : v === "season" ? "season" : v === "pve" ? "pve" : "follow";
}
const questModeOfGameMode = (g) => g === "pve" ? "pve" : g === "pvp-season" ? "season" : "pvp";
const WIN_BASE_W = 800;
// 나란히 모드 창 최소 크기(논리 px) — 이보다 작으면 시세 카드와 지도가 한 줄에 안 들어간다
const FONT_DEFAULT = 13;
// Card width drag-resize bounds (px). Min keeps the layout from collapsing;
// max stays within the 800px logical window so the card never clips at the
// right edge. Auto width (no override) is 280×fontSize/13 ≈ 280–431px.
const CARD_W_MIN = 240;
const CARD_W_MAX = 760;
// Card height drag-resize floor (px). The ceiling is the screen height
// (screenMaxH) computed at runtime. null = auto (fits content).
const CARD_H_MIN = 80;
const REFERENCE_H_MIN = 220;
// Overlay padding (12px top + 12px bottom) — kept in sync with .overlay in App.css.
const WIN_VPAD = 24;
// Leave a small margin from the screen edge so the OS taskbar / window chrome
// doesn't clip the bottom of the card at large font sizes.
const WIN_SCREEN_MARGIN = 40;
const screenMaxH = () => {
    // window.screen.availHeight is in CSS pixels which matches Tauri LogicalSize.
    const h = typeof window !== "undefined" ? window.screen?.availHeight : 0;
    return h && h > 0 ? Math.max(300, h - WIN_SCREEN_MARGIN) : 2000;
};
const DEFAULT_HOTKEY = "F2";
const DEFAULT_TOGGLE_HOTKEY = "Shift+F2";
// 11-29 지도 층 단축키(통계 세션 넘김 — 게임 중 층 칩을 마우스로만 바꿨다). 기본 끔: 전역 단축키는 앱이 켜진 동안 다른
// 프로그램에서 그 키를 가로채므로(Ctrl+PageUp = 브라우저 탭 이동·Ctrl+숫자패드 +/- = 브라우저 확대) 고른 사람만. 값 = 아래 표의 id
const FLOOR_HOTKEY_KEY = "tarkov.floorHotkey";
const FLOOR_HOTKEYS = {
    ctrlpg: { up: "Ctrl+PageUp", down: "Ctrl+PageDown", label: "Ctrl + PageUp / PageDown" },
    ctrlnum: { up: "Ctrl+NumpadAdd", down: "Ctrl+NumpadSubtract", label: "Ctrl + Num + / Num −" },
    altpg: { up: "Alt+PageUp", down: "Alt+PageDown", label: "Alt + PageUp / PageDown" },
};
const loadHistory = () => rustUi().load_lookup_history();
const addToHistory = (result) => rustUi().add_lookup_history(result);
const clearHistory = () => rustUi().clear_lookup_history();
// Scale capture region defaults by primary-monitor width. Defaults assume
// 1920×1080; QHD (2560×1440) and 4K (3840×2160) need bigger boxes because
// EFT's hover tooltip itself scales with display resolution. Only scales up
// (never below 1.0) — sub-1080p users keep the existing defaults that fit
// in their smaller hover boxes. Primary monitor (not the window's current
// monitor) so dual-monitor setups where the overlay sits on a secondary
// screen still get sensible defaults for the gameplay monitor.
// 11-07: the tooltip follows the screen's vertical size, so ultrawide screens
// (3440×1440, 2560×1080) used to get oversized boxes from a width-only ratio
// (1.79 / 1.33 instead of 1.33 / 1.0) that picked up neighbouring text — use
// the smaller of the two ratios (captureScale). 16:9 screens get exactly the same scale as before.
function scaleRegionForMonitor(base, monitorWidth, monitorHeight) {
    const scale = captureScale(monitorWidth, monitorHeight);
    const r = Math.round;
    return {
        ...base,
        offsetX: r(base.offsetX * scale),
        offsetY: r(base.offsetY * scale),
        width: r(base.width * scale),
        height: r(base.height * scale),
        groundOffsetX: r(base.groundOffsetX * scale),
        groundOffsetY: r(base.groundOffsetY * scale),
        groundWidth: r(base.groundWidth * scale),
        groundHeight: r(base.groundHeight * scale),
    };
}
// Compute scaled defaults for the primary monitor. With force=false, no-op
// when a Region is already saved (used on first launch). With force=true,
// always overwrite — used by the "현재 해상도로 자동 조정" button so
// existing users with stale 1080p defaults can recover in one click.
// Returns the new Region on apply, or null when skipped/failed.
async function applyMonitorScaling(force) {
    if (!force && localStorage.getItem(STORAGE_KEY))
        return null;
    try {
        const mon = await primaryMonitor();
        if (!mon)
            return null;
        const scaled = scaleRegionForMonitor(DEFAULT_REGION, mon.size.width, mon.size.height);
        // Only overwrite the CAPTURE GEOMETRY. This button's job is to recompute
        // offsets/sizes for the monitor — it must never wipe the user's other
        // ~20 settings (lang, gameMode, fontSize, display toggles, autoHide,
        // bgOpacity, …), which a whole-Region overwrite silently did.
        const merged = {
            ...loadRegion(),
            offsetX: scaled.offsetX,
            offsetY: scaled.offsetY,
            width: scaled.width,
            height: scaled.height,
            groundOffsetX: scaled.groundOffsetX,
            groundOffsetY: scaled.groundOffsetY,
            groundWidth: scaled.groundWidth,
            groundHeight: scaled.groundHeight,
        };
        localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
        return merged;
    }
    catch {
        return null;
    }
}
const getGameLang = (r) => r.gameLang ?? dataLang(r.lang);
function loadRegion() {
    try {
        const raw = localStorage.getItem(STORAGE_KEY);
        if (raw) {
            const merged = { ...DEFAULT_REGION, ...JSON.parse(raw) };
            const bumpedBefore = localStorage.getItem(CARD_FONT_BUMP_KEY) === "1";
            const resolved = resolveCardFontSize(merged.fontSize, bumpedBefore);
            merged.fontSize = resolved.fontSize;
            if (resolved.migrated) {
                try {
                    localStorage.setItem(CARD_FONT_BUMP_KEY, "1");
                    localStorage.setItem(STORAGE_KEY, JSON.stringify(merged));
                }
                catch { }
            }
            // Clamp opacity to safe range (20-100). 0% would hide the card with
            // no way for the user to bring it back via the settings panel.
            merged.opacity = Math.max(20, Math.min(100, merged.opacity ?? 100));
            // bgOpacity may go to 0 (text stays visible, so it's recoverable).
            merged.bgOpacity = Math.max(0, Math.min(100, merged.bgOpacity ?? 85));
            // sectionOrder: 저장된 순서를 지키되 새로 생긴 블록 키는 기본 순서대로 뒤에 붙이고, 모르는 키는 버린다.
            const saved = Array.isArray(merged.sectionOrder) ? merged.sectionOrder : [];
            const seen = new Set();
            const order = [];
            for (const k of [...saved, ...SECTION_KEYS]) {
                if (SECTION_KEYS.includes(k) && !seen.has(k)) {
                    seen.add(k);
                    order.push(k);
                }
            }
            merged.sectionOrder = order;
            // 언어 값 검증: 모르는 UI 언어는 기본값, 게임 언어는 OCR 이 읽는 ko/en/ru 만(zh 는 UI 전용).
            if (!(merged.lang in T))
                merged.lang = DEFAULT_REGION.lang;
            if (merged.gameLang != null && !["ko", "en", "ru"].includes(merged.gameLang))
                merged.gameLang = undefined;
            return merged;
        }
    }
    catch { }
    try {
        localStorage.setItem(CARD_FONT_BUMP_KEY, "1");
    }
    catch { }
    return DEFAULT_REGION;
}
function loadHotkey() {
    return localStorage.getItem(HOTKEY_KEY) || DEFAULT_HOTKEY;
}
function loadToggleHotkey() {
    return localStorage.getItem(TOGGLE_HOTKEY_KEY) || DEFAULT_TOGGLE_HOTKEY;
}
function loadSoundOn() {
    const raw = localStorage.getItem(SOUND_KEY);
    return raw == null ? true : raw === "true";
}
// Synthesized "ding" via Web Audio — no asset bundling needed.
let _audioCtx = null;
function playDing(success) {
    try {
        _audioCtx ??= new (window.AudioContext ||
            window
                .webkitAudioContext)();
        const ctx = _audioCtx;
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();
        osc.connect(gain);
        gain.connect(ctx.destination);
        osc.type = "sine";
        osc.frequency.value = success ? 880 : 330;
        gain.gain.setValueAtTime(0.08, ctx.currentTime);
        gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.25);
        osc.start();
        osc.stop(ctx.currentTime + 0.25);
    }
    catch { }
}
function isMouseHotkey(s) {
    return s === "MouseMiddle" || s === "MouseX1" || s === "MouseX2";
}
/** Coarse classification of the lookup hotkey for anonymous telemetry — never
 *  the raw key, just whether the user is on the default F2, a custom keyboard
 *  key, or a mouse button. Powers the "are the 'never pressed F2' users just
 *  people who rebound the key?" analysis. */
function hotkeyKind(hk) {
    if (hk === DEFAULT_HOTKEY)
        return "default";
    if (isMouseHotkey(hk))
        return "custom_mouse";
    return "custom_key";
}
/** MouseEvent.button → our hotkey string, or null for buttons we refuse to
 *  bind. Left/right click are reserved for normal UI / game input — binding
 *  them would steal every click. */
function mouseEventToAccelerator(e) {
    switch (e.button) {
        case 1:
            return "MouseMiddle";
        case 3:
            return "MouseX1";
        case 4:
            return "MouseX2";
        default:
            return null;
    }
}
/** Pretty label for the recorded hotkey button shown in settings. Mouse
 *  bindings get a 🖱 prefix so the user instantly tells them apart from
 *  keyboard accelerators. Localized — an English UI must not show Korean
 *  labels (user-reported bug). Structural param type (not `Strings`): the
 *  ko/en literal objects aren't mutually assignable, plain strings are. */
function formatHotkeyLabel(s, t) {
    switch (s) {
        case "MouseMiddle":
            return t.mouseMiddle;
        case "MouseX1":
            return t.mouseX1;
        case "MouseX2":
            return t.mouseX2;
        default:
            return s;
    }
}
function eventToAccelerator(e) {
    let key = null;
    const c = e.code;
    if (/^F([1-9]|1\d|2[0-4])$/.test(c))
        key = c;
    else if (/^Key[A-Z]$/.test(c))
        key = c.slice(3);
    else if (/^Digit[0-9]$/.test(c))
        key = c.slice(5);
    else if (/^(Space|Enter|Tab|Delete|Insert|Home|End|PageUp|PageDown|Backspace|Arrow(Up|Down|Left|Right)|ScrollLock)$/.test(c))
        key = c;
    if (!key)
        return null;
    return [...hotkeyModifiers(e), key].join("+");
}
function hotkeyModifiers(e) {
    const mods = [];
    if (e.ctrlKey)
        mods.push("Ctrl");
    if (e.shiftKey)
        mods.push("Shift");
    if (e.altKey)
        mods.push("Alt");
    if (e.metaKey)
        mods.push("Meta");
    return mods;
}
function normalizeHotkey(accelerator) {
    return accelerator.toLowerCase().split("+").sort().join("+");
}
/** Slider + click-to-edit numeric field. Same UX as the opacity row:
 *  drag the slider for coarse adjustment, click the readout number to
 *  switch to a focused text input for precise values. Used for all eight
 *  capture-region offsets and sizes. */
function App() {
    const [status, setStatus] = viewState("idle");
    const [result, setResult] = viewState(null);
    // 같은 키로 찍힌 스크린샷이 시세 카드를 덮지 않도록 마지막 조회 시각을 보관한다.
    const sharedPressAtRef = viewRef(-1e12);
    const toggleAtRef = viewRef(-1e12); // 마지막 Shift+F2(숨기기 토글) 시각 — 같은 키면 그 누름도 게임 스크린샷을 만든다
    const [error, setError] = viewState("");
    const [region, setRegion] = viewState(loadRegion);
    const [autoMode, setAutoMode] = viewState(() => localStorage.getItem("tarkov.autoGameMode") !== "false");
    const [autoSwitch, setAutoSwitch] = viewState(null);
    function setModeFollowing(value) {
        localStorage.setItem("tarkov.autoGameMode", String(value));
        setAutoMode(value);
    }
    viewEffect(() => {
        const from = result?.mode_followed_from;
        const to = result?.live_game_mode;
        if (autoMode && from === region.gameMode && to && from !== to) {
            setAutoSwitch({ from, to, result });
            setRegion((r) => ({ ...r, gameMode: to }));
        }
    }, [result, region.gameMode, autoMode]);
    // 11-26 시세 카드 '설정 모드 ≠ 지금 하는 게임 모드' 안내 — 닫으면 이번 실행 동안 안 보임, 바꾸면 '바꿨어요' 한 줄
    const [modeHintClosed, setModeHintClosed] = viewState(false);
    const [modeHintSwitched, setModeHintSwitched] = viewState(null);
    const modeHintCountedRef = viewRef(false);
    const modeMismatch = !!result?.live_game_mode && result.live_game_mode !== region.gameMode && !result.mode_followed_from && !modeHintClosed;
    viewEffect(() => {
        if (modeMismatch && !modeHintCountedRef.current) {
            modeHintCountedRef.current = true;
            dailyAdd("gmh"); // 하루 요약: 모드 다름 안내를 본 세션
        }
    }, [modeMismatch]);
    // 11-28 12-07 시즌 1 종료 대비: 시즌 설정인데 시즌 시장이 멈춤 → PVP·PVE 로 바꾸기 안내(모드 다름 안내가 떠 있으면 그쪽이 우선)
    const [seasonHintClosed, setSeasonHintClosed] = viewState(false);
    const seasonHintCountedRef = viewRef(false);
    // 11-30: 목록을 방금(3시간 안) 받았을 때만 — 오래된 디스크 목록으로 시작한 첫 조회는 시장 나이가 그 목록만큼 늙어 보여
    // (이 PC 실측: 11-27 에 저장된 시즌 목록 → 첫 조회 49시간, 새로 받은 뒤 9.3시간) 정상인 시즌에 '모드 바꾸기'를 잘못 권했다
    const seasonFrozen = rustUi().season_market_frozen(result, region.gameMode) && !modeMismatch && !seasonHintClosed;
    viewEffect(() => {
        if (seasonFrozen && !seasonHintCountedRef.current) {
            seasonHintCountedRef.current = true;
            dailyAdd("ssf"); // 하루 요약: 시즌 시세 멈춤 안내를 본 세션
        }
    }, [seasonFrozen]);
    // 12-02 시즌 대비 점검: tarkov.dev 가 시즌 자료를 아예 내리면(12-07 시즌 1 종료) 시즌 목록을 못 받아 목록 나이·출처가 없는 채
    // 못 찾음만 나온다 — 위 안내는 찾은 카드에만 있어 아무 설명이 없었다(11-28 '알려진 빈틈'). 그 못 찾음 카드에 일반 안내 대신 이것.
    const seasonMissing = region.gameMode === "pvp-season" && !!result && !result.item_name && result.price_age_sec == null &&
        !result.price_source && !modeMismatch && !seasonHintClosed;
    const seasonMissingCountedRef = viewRef(false);
    viewEffect(() => {
        if (seasonMissing && !seasonMissingCountedRef.current) {
            seasonMissingCountedRef.current = true;
            dailyAdd("ssm"); // 하루 요약: 시즌 목록을 못 받아 안내를 본 세션
        }
    }, [seasonMissing]);
    const scanStreakRef = viewRef(null); // 11-19 넓은 범위 찾기로 연달아 읽은 툴팁 위치
    // 11-19 사용자: '내 탈출구만' 인식이 잘 안 됨 → 게임에서 O(탈출구 목록)를 누른 시각을 받아 그 뒤 스크린샷을 목록으로 읽게 한다
    const gameKeyOAtRef = viewRef(0);
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        const un = listen("game-key-o", (e) => {
            gameKeyOAtRef.current = e.payload;
            dailyAdd("gko"); // 하루 요약: 게임에서 O 를 누른 횟수(탈출구 목록 보기)
        });
        return () => {
            un.then((f) => f()).catch(() => { });
        };
    }, []);
    const [scanMoved, setScanMoved] = viewState(null); // 11-19 자동으로 옮기기 전 상자 — 카드의 '되돌리기'
    // 11-08 가격 알람(기본 꺼짐) — 켜져 있고 지금 모드 알람이 있으면 5분마다 사이드카의 메모리 시세로 판정, 넘는 순간 윈도우 알림 한 번
    // (사이드카 /prices 는 이미 받아 둔 시세 목록만 본다 — 네트워크 호출 없음)
    const [alarmOn, setAlarmOn] = viewState(() => {
        if (!PRICE_ALARM_ON)
            return false;
        try {
            return localStorage.getItem(ALARM_ON_KEY) === "1";
        }
        catch {
            return false;
        }
    });
    const [alarms, setAlarms] = viewState(loadAlarms);
    const alarmBandTimerRef = viewRef(0); // 11-20 가격 알람 화면 띠를 내리는 타이머(띠는 재입고 알림과 같은 rstToast)
    const alarmsRef = viewRef(alarms);
    alarmsRef.current = alarms;
    const putAlarms = (list) => {
        setAlarms(list);
        saveAlarms(list);
    };
    const modeAlarmIds = rustUi().price_alarm_ids(alarms, region.gameMode);
    viewEffect(() => {
        if (!PRICE_ALARM_ON)
            return; // 꺼진 판에서는 저장값도 건드리지 않는다(같은 PC 의 다른 판과 저장소를 같이 쓴다)
        try {
            localStorage.setItem(ALARM_ON_KEY, alarmOn ? "1" : "0");
        }
        catch { }
        if (!alarmOn || !modeAlarmIds)
            return;
        let dead = false;
        const mode = region.gameMode;
        dailyAdd("pao"); // 하루 요약: 알람을 건 채 쓴 세션
        const tick = async () => {
            try {
                const result = await rustUi().poll_price_alarms(ENGINE_API, mode, getGameLang(region), () => alarmsRef.current);
                if (dead || !result) return;
                const { next, fired } = result;
                putAlarms(next);
                if (!fired.length)
                    return;
                let ok = await isPermissionGranted().catch(() => false);
                if (!ok)
                    ok = (await requestPermission().catch(() => "denied")) === "granted";
                const bodies = [];
                for (const a of fired) {
                    const body = (a.dir === "above" ? T[region.lang].alarmFiredAbove : T[region.lang].alarmFiredBelow)
                        .replace("{name}", a.name)
                        .replace("{p}", `${(a.last ?? 0).toLocaleString()} ₽`)
                        .replace("{t}", `${a.price.toLocaleString()} ₽`);
                    log(`Frontend: alarm ${a.id} ${a.dir} ${a.price} now=${a.last}`);
                    dailyAdd("paf"); // 하루 요약: 가격 알람이 뜬 횟수
                    bodies.push(body);
                    if (ok)
                        sendNotification({ title: T[region.lang].alarmFiredTitle, body });
                }
                // 11-20 실기: 윈도우 알림만 쓰면 게임 중엔 윈도우 '방해 금지'에 가려 안 보인다 → 재입고 알림처럼 화면 띠도 띄운다
                if (!dead) {
                    setRstToast(`🔔 ${bodies.join(" · ")}`);
                    window.clearTimeout(alarmBandTimerRef.current);
                    alarmBandTimerRef.current = window.setTimeout(() => setRstToast(null), 15000);
                }
            }
            catch { }
        };
        const first = window.setTimeout(() => void tick(), 15000);
        const id = window.setInterval(() => void tick(), 5 * 60 * 1000);
        return () => {
            dead = true;
            window.clearTimeout(first);
            window.clearInterval(id);
        };
    }, [alarmOn, modeAlarmIds, region.gameMode]);
    // 11-16 상인 재입고 알림(기본 꺼짐) — 고른 상인의 초기화 n분 전에 윈도우 알림 + (창이 보이면) 화면 띠.
    // 시각은 사이드카가 tarkov.dev 에서 받는다. 주기 폴링 없음: 시작 때 한 번 + 가장 이른 초기화 1분 뒤, 값이 그대로면 2·4·8·10분(traderReset.js)
    const [rstOn, setRstOn] = viewState(() => {
        try {
            return localStorage.getItem(RST_ON_KEY) === "1";
        }
        catch {
            return false;
        }
    });
    const [rstLead, setRstLead] = viewState(() => loadLead(localStorage));
    const [rstTraders, setRstTraders] = viewState(() => loadTraders(localStorage));
    const [rstList, setRstList] = viewState([]); // 설정의 상인 고르기용(고른 것 + 안 고른 것)
    const [rstToast, setRstToast] = viewState(null);
    const [fleaSaleToast, setFleaSaleToast] = viewState(null);
    const [fleaSaleStatus, setFleaSaleStatus] = viewState(null);
    viewEffect(() => {
        let timer = 0;
        const unlisten = listen("flea-sale-status", ({ payload }) => {
            setFleaSaleToast(payload.message);
            setFleaSaleStatus(payload.message);
            window.clearTimeout(timer);
            if (payload.finished)
                timer = window.setTimeout(() => setFleaSaleToast(null), 6500);
        });
        return () => {
            window.clearTimeout(timer);
            unlisten.then((off) => off()).catch(() => { });
        };
    }, []);
    const rstKeys = [...rstTraders].sort().join(",");
    viewEffect(() => {
        try {
            localStorage.setItem(RST_ON_KEY, rstOn ? "1" : "0");
            localStorage.setItem(RST_LEAD_KEY, String(rstLead));
            localStorage.setItem(RST_TRADERS_KEY, JSON.stringify(rstTraders));
        }
        catch { }
        // 11-19 실기: 상인을 전부 끄면 목록도 안 받아 칩이 하나도 안 보였다(다시 켤 길이 없음) → 전부 꺼도 목록은 받는다(알림은 없음)
        if (!rstOn)
            return;
        let toastTimer = 0;
        const lang = region.lang;
        const fire = async (r) => {
            const body = T[lang].traderRstBody.replace("{name}", r.name).replace("{m}", String(minutesLeft(r, Date.now() / 1000)));
            log(`Frontend: trader reset alert ${r.key} in ${Math.round(r.reset - Date.now() / 1000)}s`);
            setRstToast(body);
            window.clearTimeout(toastTimer);
            toastTimer = window.setTimeout(() => setRstToast(null), 15000); // 11-19 실기: 8초는 짧고 작아 놓쳤다
            let ok = await isPermissionGranted().catch(() => false);
            if (!ok)
                ok = (await requestPermission().catch(() => "denied")) === "granted";
            if (ok)
                sendNotification({ title: T[lang].traderRstTitle, body });
        };
        const session = rustUi().start_trader_alerts(() => ENGINE_API, dataLang(lang), region.gameMode, rstKeys, rstLead, setRstList, fire);
        return () => {
            session.free();
            window.clearTimeout(toastTimer);
            setRstToast(null);
        };
    }, [rstOn, rstLead, rstKeys, region.gameMode, region.lang]);
    const resetCaptureBox = async (part) => {
        const s = await gameMonitorScale();
        setRegion((r) => ({ ...r, ...resetGeo(r, DEFAULT_REGION, s, part) }));
    };
    const refitPrevRef = viewRef(null); // 11-17 캡처 상자 다시 맞추기 — 직전 조회가 어긋났던 모니터("가로x세로")
    // 피드백 #51: 카드 블록 CSS order (시세 줄은 order 0으로 항상 위)
    const secStyle = (k) => ({ order: Math.max(0, region.sectionOrder.indexOf(k)) + 1 });
    const moveSection = (k, dir) => setRegion((r) => {
        const arr = [...r.sectionOrder];
        const i = arr.indexOf(k);
        const j = i + dir;
        if (i < 0 || j < 0 || j >= arr.length)
            return r;
        [arr[i], arr[j]] = [arr[j], arr[i]];
        return { ...r, sectionOrder: arr };
    });
    const [showSettings, setShowSettings] = viewState(false);
    const [forkUpdate, setForkUpdate] = viewState(null);
    viewEffect(() => {
        const check = () => void forkUpdateOffer(APP_VERSION).then((release) => setForkUpdate(release ?? null)).catch(() => {});
        const startup = window.setTimeout(check, 30000);
        const interval = window.setInterval(check, 6 * 60 * 60 * 1000);
        return () => {
            window.clearTimeout(startup);
            window.clearInterval(interval);
        };
    }, []);
    const [reference, setReference] = viewState(null);
    const [referenceMap, setReferenceMap] = viewState(null);
    const referencePoint = referenceMap?.point ?? null;
    const referenceOpenRef = viewRef(false);
    referenceOpenRef.current = reference !== null;
    const [hotkey, setHotkey] = viewState(loadHotkey);
    const [toggleHotkey, setToggleHotkey] = viewState(loadToggleHotkey);
    const [fleaHotkey, setFleaHotkey] = viewState(() => localStorage.getItem(FLEA_HOTKEY_KEY) || DEFAULT_FLEA_HOTKEY);
    const [fleaHotkeyFailed, setFleaHotkeyFailed] = viewState(false);
    const [fleaPriceGap, setFleaPriceGap] = viewState(() => {
        const stored = localStorage.getItem(FLEA_PRICE_GAP_KEY);
        const value = stored === null || stored.trim() === "" ? DEFAULT_FLEA_PRICE_GAP : Number(stored);
        return Number.isInteger(value) && value >= 0 && value <= 100 ? value : DEFAULT_FLEA_PRICE_GAP;
    });
    const [soundOn, setSoundOn] = viewState(loadSoundOn);
    const [recordingTarget, setRecordingTarget] = viewState(null);
    const recordingHotkey = recordingTarget !== null;
    const [miniHotkey, setMiniHotkey] = viewState(() => localStorage.getItem("tarkov.radar.miniHotkey") ?? "");
    const [peekKey, setPeekKey] = viewState(() => localStorage.getItem("tarkov.radar.peekKey") ?? "");
    const [peekMode, setPeekMode] = viewState(() => localStorage.getItem("tarkov.radar.peekMode") === "toggle" ? "toggle" : "hold");
    const [peek, setPeek] = viewState(PEEK_OFF);
    const [peekFailed, setPeekFailed] = viewState(false);
    const [miniHotkeyFailed, setMiniHotkeyFailed] = viewState(false);
    viewEffect(() => {
        if (!showSettings && recordingTarget != null) setRecordingTarget(null);
    }, [showSettings, recordingTarget]);
    // Mirror into a ref so the click-through poll (a stable [cardVisible] effect)
    // can read the current recording state without going stale — while recording
    // a hotkey we must not auto-hide the card.
    const recordingHotkeyRef = viewRef(recordingHotkey);
    recordingHotkeyRef.current = recordingHotkey;
    // Brief inline error shown on the recording button when the user tries to
    // bind a mouse button that's already on the other slot. Cleared when
    // recording ends or after a short timeout so the user gets a noticeable
    // hint without a modal/toast layer.
    const [hotkeyConflict, setHotkeyConflict] = viewState(false);
    // Modal-style capture-region editor. When open, renders the editor as
    // an absolute-positioned dialog over the card content and shows the
    // preview rectangles at a stable anchor (see PREVIEW_ANCHOR_KEY).
    const [captureModalOpen, setCaptureModalOpen] = viewState(false);
    // 11-04 첫 설정 도움: F2 가 연달아 못 읽으면 못 찾음 카드 아래에 캡처 영역 맞추기 안내.
    // 통계상 신규 사용자 실패율 13~27%(기존 4~7%) — 대부분 캡처 영역이 아이템 이름을 못 덮는 경우.
    // mode "tip" (11-07): 평소엔 잘 읽히는데 빈 화면만 이어지면 캡처 영역이 아니라 툴팁 없는 곳(빈 칸·인벤토리 밖·툴팁 뜨기 전)에서
    // 누른 것 — 통계상 이런 사람이 '캡처 맞추기'를 수십 번 눌러도 회복 0이었다 → 그땐 툴팁 안내를 먼저 보인다
    const [captureHelp, setCaptureHelp] = viewState(null);
    const failStreakRef = viewRef(0);
    const recentF2Ref = viewRef([]); // 최근 F2 결과(true = 읽음), 최대 10개
    const recentFailKindsRef = viewRef([]); // 최근 실패 종류(empty/junk/no_match), 최대 10개
    const sessionOkRef = viewRef(0); // 이번 세션 성공 수
    const helpActionsRef = viewRef(loadHelpActions().n); // 상자의 캡처 맞추기·자동 조정을 누른 뒤 아직 회복 못 한 횟수(11-19 설치 단위로 기억)
    const helpLastRef = viewRef(loadHelpActions().last); // 그중 마지막 행동 — 회복 이벤트 recovered:<행동>
    const helpModeRef = viewRef(null); // 지금 떠 있는 도움 상자 모드(행동 없이 회복하면 tip/none 구분)
    const noteHelpAction = (what) => {
        if (what !== "manual")
            helpActionsRef.current += 1;
        helpLastRef.current = what;
        saveHelpActions({ n: helpActionsRef.current, last: what });
    };
    const helpShownRef = viewRef(false); // 이번 세션에 상자를 띄운 적 있음 → 다음 성공을 'recovered' 로 보고
    const trackF2Outcome = (ok, failKind) => {
        noteFirstOutcome(ok);
        const recent = [...recentF2Ref.current, ok].slice(-10);
        recentF2Ref.current = recent;
        if (ok) {
            failStreakRef.current = 0;
            sessionOkRef.current += 1;
            helpActionsRef.current = 0;
            try {
                localStorage.setItem(EVER_OK_KEY, "1");
            }
            catch { }
            if (helpShownRef.current) {
                helpShownRef.current = false;
                // 11-19 회복 직전 행동: capture·autoscale·manual(상자에서 누른 것) · tip(툴팁 안내만 보고) · none(캡처 안내만 보고 아무것도 안 누름)
                const how = helpLastRef.current || (helpModeRef.current === "tip" ? "tip" : "none");
                reportEvent("help", `recovered:${how}`);
            }
            helpLastRef.current = "";
            saveHelpActions({ n: 0, last: "" });
            setCaptureHelp(null);
            return;
        }
        if (failKind)
            recentFailKindsRef.current = [...recentFailKindsRef.current, failKind].slice(-10);
        failStreakRef.current += 1;
        const streak = failStreakRef.current;
        if (streak < 3)
            return;
        const everOk = localStorage.getItem(EVER_OK_KEY) === "1";
        const okRate = recent.filter(Boolean).length / recent.length;
        // 성공해 본 사람은 최근 10번 중 성공이 30% 미만일 때만(인벤토리 밖에서 누른 연타는 무시)
        if (everOk && (recent.length < 6 || okRate >= 0.3))
            return;
        // 닫은 지 7일 안이면 다시 안 띄운다(한 번도 성공 못 한 사람은 예외)
        const dismissedAt = Number(localStorage.getItem(CAPTURE_HELP_DISMISS_KEY) || 0);
        if (everOk && Date.now() - dismissedAt < 7 * 86400000)
            return;
        const mode = chooseHelpMode(everOk, sessionOkRef.current, recentFailKindsRef.current, helpActionsRef.current);
        setCaptureHelp((h) => {
            if (!h || h.mode !== mode) {
                helpShownRef.current = true;
                reportEvent("help", `${mode === "tip" ? "shown_tip" : "shown"}:${streak}`);
            }
            helpModeRef.current = mode;
            return { streak, scaled: h?.scaled ?? false, mode };
        });
    };
    const [previewAnchorMode, setPreviewAnchorMode] = viewState(loadPreviewAnchorMode);
    // Click-to-edit toggle for the opacity readout next to the slider.
    // Click-to-edit toggle for capture-region slider readouts. Stores the
    // currently-editing field name (e.g. "offsetX"). Null = all readouts
    // are showing as click-to-edit spans.
    // Settings panel resize: CSS `resize: vertical` lets the user drag the
    // bottom-right corner. We attach a ResizeObserver to persist the chosen
    // height across sessions. The initial height is applied via ref on
    // mount (avoids fighting view state on every drag event).
    const settingsRef = viewRef(null);
    // Slider bounds for capture-region offsets/sizes. Static practical
    // values: EFT inventory hover tooltips appear within ~500px of the
    // cursor and rarely exceed 1000×1000 even for large backpacks. Wider
    // ranges (full monitor extent) made the slider so coarse that small
    // drags caused huge jumps — users couldn't dial in exact placement.
    // Users who genuinely need values past these bounds can still type
    // them in the click-to-edit number input (SliderField clamps to the
    // slider min/max on blur, but the typed-while-dragging value passes
    // through to the region state for the brief moment before the slider
    // re-snaps it).
    const sliderBounds = {
        offsetMaxX: 500,
        offsetMaxY: 500,
        widthMax: 1000,
        heightMax: 1000,
    };
    // "Run as administrator" diagnostic: shown when sidecar reports we are
    // not elevated. Hidden once the user dismisses (persisted via
    // ADMIN_BANNER_DISMISS_KEY).
    const [adminInfo, setAdminInfo] = viewState(null);
    const [adminDismissed, setAdminDismissed] = viewState(() => localStorage.getItem(ADMIN_BANNER_DISMISS_KEY) === "true");
    // 11-19 통계: 첫날 인식 성공 = 일반 권한만 77% · 관리자로 다시 켠 사람 93%. 관리자 안내는 통계 안내·업데이트 뒤 순서라
    // 첫 실행에 늦게 보였다 → 게임이 앞에 있었는데 F2 가 한 번도 안 왔으면(키가 앱에 안 닿는 정황) 맨 앞으로
    const [adminFirst, setAdminFirst] = viewState(false);
    const adminShownRef = viewRef(false);
    const announceShownRef = viewRef(false); // 11-20 하루 요약 ans: 공지 배너가 실제로 보임(anl·anx 의 분모)
    // Server-driven announcement to show on launch (null = nothing to show).
    const [remoteAnnounce, setRemoteAnnounce] = viewState(null);
    const [maintenance, setMaintenance] = viewState(null);
    viewEffect(() => {
        if (!maintenance) return;
        const timeout = window.setTimeout(() => setMaintenance(null), 10000);
        return () => window.clearTimeout(timeout);
    }, [maintenance]);
    // Anonymous stats are opt-out: enabled by default, with a one-time
    // informational notice (not a blocking consent gate).
    const [statsEnabled, setStatsEnabled] = viewState(loadStatsEnabled);
    // 11-07 시작 카드 — 처음 켠 PC(기록 없음·끝낸 적 없음)에만. 기록이 있으면 조용히 끝난 것으로 적어 둔다(업데이트한 기존 사용자에게 안 뜨게)
    const [startCard, setStartCard] = viewState(() => {
        try {
            if (localStorage.getItem(START_DONE_KEY) === "1")
                return false;
            if (loadHistory().length > 0) {
                localStorage.setItem(START_DONE_KEY, "1");
                return false;
            }
        }
        catch { }
        markFirstRun();
        return true;
    });
    const startCardRef = viewRef(startCard);
    startCardRef.current = startCard;
    const markStartDone = (why) => {
        if (!startCardRef.current)
            return;
        try {
            localStorage.setItem(START_DONE_KEY, "1");
        }
        catch { }
        setStartCard(false);
        reportEvent("help", `start:${why}`);
    };
    const markStartDoneRef = viewRef(markStartDone);
    markStartDoneRef.current = markStartDone;
    // 둘러보기: null = 꺼짐, 0..8 = 단계. 처음 PC(시작 카드 조건)에서 한 번 자동으로
    const [tourStep, setTourStep] = viewState(() => {
        try {
            return startCard && localStorage.getItem(TOUR_DONE_KEY) !== "1" ? 0 : null;
        }
        catch {
            return null;
        }
    });
    const tourStepRef = viewRef(tourStep);
    tourStepRef.current = tourStep;
    const scheduleHideRef = viewRef(null); // 아래 scheduleHide 를 둘러보기 끝에서 부르려고
    const endTour = (why) => {
        if (tourStepRef.current === null)
            return;
        try {
            localStorage.setItem(TOUR_DONE_KEY, "1");
        }
        catch { }
        reportEvent("help", `tour:${why}`);
        tourStepRef.current = null;
        setTourStep(null);
        scheduleHideRef.current?.();
    };
    const endTourRef = viewRef(endTour);
    endTourRef.current = endTour;
    // 11-19 통계: 둘러보기 35% 가 첫 조회 성공으로 닫혀(tour:lookup) 지도·파티·나란히 단계를 못 봤다 → 닫지 않고 멈춘 뒤
    // 결과 카드 위에 '잘 읽었어요 — 이어서 볼까요?'를 둔다. 값 = 멈춘 단계(이어 보기는 F2 단계 다음부터)
    const [tourPaused, setTourPaused] = viewState(null);
    const pauseTour = () => {
        const at = tourStepRef.current;
        if (at === null)
            return;
        try {
            localStorage.setItem(TOUR_DONE_KEY, "1"); // 다음 실행에 처음부터 다시 뜨지 않게(이어 보기는 이번 실행에서만)
        }
        catch { }
        reportEvent("help", `tour:lookup:${at}`); // 어느 단계에서 성공해 멈췄는지(예전 tour:lookup 과 앞부분이 같다)
        tourStepRef.current = null;
        setTourStep(null);
        setTourPaused(at);
    };
    const pauseTourRef = viewRef(pauseTour);
    pauseTourRef.current = pauseTour;
    const tourOpenedRef = viewRef({ map: false, wide: false }); // 둘러보기가 연 화면(끝나거나 다른 단계로 가면 이것만 닫는다)
    viewEffect(() => {
        if (tourStep === 0 && startCard)
            reportEvent("help", "tour:shown");
    }, []);
    viewEffect(() => {
        if (startCard)
            reportEvent("help", "start:shown");
    }, []);
    const [statsNoticeShown, setStatsNoticeShown] = viewState(loadStatsNoticeShown);
    const [hideoutLevels, setHideoutLevels] = viewState(() => {
        try {
            return JSON.parse(localStorage.getItem(HIDEOUT_LEVELS_KEY) ?? "{}");
        }
        catch {
            return {};
        }
    });
    // 11-05 은신처 관리 스킬 레벨(0~51) — 정보 센터 3단계의 플리 수수료 할인(-30%)을 레벨당 1%씩 키운다
    const [hideoutMgmtLevel, setHideoutMgmtLevel] = viewState(() => {
        try {
            const v = Number(localStorage.getItem(HIDEOUT_MGMT_LEVEL_KEY) ?? "0");
            return Number.isFinite(v) ? Math.max(0, Math.min(51, Math.floor(v))) : 0;
        }
        catch {
            return 0;
        }
    });
    const updateHideoutMgmtLevel = (v) => {
        const n = Math.max(0, Math.min(51, Math.floor(v)));
        setHideoutMgmtLevel(n);
        try {
            localStorage.setItem(HIDEOUT_MGMT_LEVEL_KEY, String(n));
        }
        catch {
            /* 저장 실패는 이번 실행에만 반영 */
        }
    };
    const [manualQuestDone, setManualQuestDone] = viewState(() => rustUi().load_manual_done());
    const [hideoutStations, setHideoutStations] = viewState([]);
    // Ammo matrix data is fetched once per language on mount/lang-change.
    // Null while loading; {calibers: {}} after a failed fetch (we still treat
    // both as "no matrix" for rendering).
    const [ammoData, setAmmoData] = viewState(null);
    const [cardVisible, setCardVisible] = viewState(true);
    // 토글 핫키가 '지금 보이는지'를 상태 업데이터 밖에서 읽기 위한 거울(업데이터 안에서 타이머를 거는 부작용을 없앤다)
    const cardVisibleRef = viewRef(cardVisible);
    cardVisibleRef.current = cardVisible;
    // Pin: locks window move (drag region off), resize (handle hidden) and the
    // ✕ button so a mid-raid misclick can't displace or close the overlay.
    // Unpinning stays available in settings.
    const [showInTaskbar, setShowInTaskbar] = viewState(() => {
        try {
            return localStorage.getItem(TASKBAR_KEY) !== "0";
        }
        catch {
            return true;
        }
    });
    viewEffect(() => {
        try {
            localStorage.setItem(TASKBAR_KEY, showInTaskbar ? "1" : "0");
        }
        catch { }
        invoke("set_show_in_taskbar", { show: showInTaskbar }).catch((e) => log(`set_show_in_taskbar failed: ${String(e)}`));
    }, [showInTaskbar]);
    const [pinned, setPinned] = viewState(() => localStorage.getItem(PIN_KEY) === "true");
    const [playerLevel, setPlayerLevel] = viewState(() => loadPlayerLevel(localStorage));
    const [playerLevelDraft, setPlayerLevelDraft] = viewState(() => {
        const lvl = loadPlayerLevel(localStorage);
        return lvl == null ? "" : String(lvl);
    });
    const [levelEditOpen, setLevelEditOpen] = viewState(false);
    const updatePlayerLevelInput = (raw) => {
        setPlayerLevelDraft(raw);
        const parsed = parsePlayerLevelInput(raw);
        setPlayerLevel(parsed);
        savePlayerLevel(localStorage, parsed);
    };
    const commitPlayerLevelBlur = () => {
        const parsed = parsePlayerLevelInput(playerLevelDraft);
        setPlayerLevel(parsed);
        savePlayerLevel(localStorage, parsed);
        setPlayerLevelDraft(parsed == null ? "" : String(parsed));
    };
    viewEffect(() => {
        localStorage.setItem(PIN_KEY, String(pinned));
    }, [pinned]);
    // User-dragged card width override (px). null = auto (scales with fontSize).
    const [cardWidth, setCardWidth] = viewState(loadCardWidth);
    // User-dragged card height override (px). null = auto (fits content).
    const [cardHeight, setCardHeight] = viewState(loadCardHeight);
    const [referenceHeight, setReferenceHeight] = viewState(() => {
        const value = Number(localStorage.getItem(REFERENCE_HEIGHT_KEY));
        return Number.isFinite(value) && value >= REFERENCE_H_MIN ? value : null;
    });
    const referenceHeightRef = viewRef(referenceHeight);
    referenceHeightRef.current = referenceHeight;
    // Mirror of cardHeight for the ResizeObserver callback (closures capture a
    // stale state value; the observer must read the current override).
    const cardHeightRef = viewRef(cardHeight);
    cardHeightRef.current = cardHeight;
    // Mirrors for the window-resize observer (its closure is created once on
    // mount with [] deps, so it must read refs to see current values rather
    // than stale captures).
    const showSettingsRef = viewRef(showSettings);
    showSettingsRef.current = showSettings;
    const captureModalOpenRef = viewRef(captureModalOpen);
    captureModalOpenRef.current = captureModalOpen;
    const cardHeightOverrideForResize = () => {
        if (referenceOpenRef.current)
            return referenceHeightRef.current;
        if (showSettingsRef.current || captureModalOpenRef.current || radarActiveRef.current)
            return null;
        return cardHeightRef.current;
    };
    // True while the bottom-right resize handle is being dragged. Keeps the
    // click-through poll from re-enabling pass-through when the cursor briefly
    // leaves the card rect mid-drag (the window would otherwise eat the drag).
    const resizingRef = viewRef(false);
    const [historyVisible, setHistoryVisible] = viewState(false);
    // ── 지도(미니맵) — 게임 스크린샷을 찍으면 그 위치 기준으로 띄운다(Radar.js, radar.py)
    const [radarActive, setRadarActive] = viewState(false);
    const [detachedMap, setDetachedMap] = viewState(() => localStorage.getItem("tarkov.radar.detached") === "true");
    // 지도 자료 보내기(선택·기본 꺼짐) — 켰을 때만 하루 한 번쯤 스크린샷 좌표를 보낸다(MapShare.js·map_share.py)
    const [mapShareOn, setMapShareOn] = viewState(loadMapShareOn);
    viewEffect(() => {
        try {
            localStorage.setItem(MAP_SHARE_KEY, mapShareOn ? "1" : "0");
        }
        catch { }
    }, [mapShareOn]);
    // 11-11 서버 닫힘(받기 멈춤) — null = 확인 중. 실행 때 한 번, 아직 안 물었거나 켜 둔 사람만 Cloudflare /status 를 본다(그 밖엔 부르지 않음)
    // 11-19 묻는 창을 없앴으니 켜 둔 사람만 확인한다(설정의 '지금은 받지 않아요' 표시용)
    const [mapShareClosed, setMapShareClosed] = viewState(() => (loadMapShareOn() ? null : false));
    viewEffect(() => {
        if (mapShareClosed !== null)
            return;
        let alive = true;
        fetchMapShareClosed().then((c) => alive && setMapShareClosed(c));
        return () => {
            alive = false;
        };
    }, []);
    useMapShareAuto(mapShareOn && statsEnabled, (closed, first) => {
        if (first)
            reportEvent("help", "mapshare:closed_seen"); // 11-11 통계: 닫힘 응답을 이 PC 가 처음 받음
        setMapShareClosed(closed);
    });
    // 앱을 켜면 카드 맨 위에서 한 번 묻기 — 답하면 다시 안 물음(설정 체크로 변경). 둘러보기 중엔 묻지 않는다. 서버가 닫혔으면 묻지 않음(다시 열리면 다시 물음)
    const [mapShareAsked, setMapShareAsked] = viewState(loadMapShareAsked);
    const radarActiveRef = viewRef(false); // 창 크기 계산 클로저용(아래 cardHeightOverrideForResize)
    radarActiveRef.current = radarActive;
    const [radarData, setRadarData] = viewState(null);
    const radarDataRef = viewRef(null); // 폴링 클로저용(넓게 보기에서 아직 못 받았으면 다시 받기)
    radarDataRef.current = radarData;
    viewEffect(() => {
        sendShotRef.current(false);
    }, [radarData?.shot?.id, radarData?.map?.id]);
    const [radarLoading, setRadarLoading] = viewState(false);
    const [autoShot, setAutoShot] = viewState(null);
    const [screenshotKeysSaving, setScreenshotKeysSaving] = viewState(false);
    const [screenshotKeysFailed, setScreenshotKeysFailed] = viewState(false);
    const autoShotRef = viewRef(null);
    autoShotRef.current = autoShot;
    // ── 파티 방(친구 위치 공유, 11-05) — 스크린샷을 찍을 때마다 내 위치를 방으로(party.js, ops/party-worker) ──
    const sendShotRef = viewRef(() => { });
    const party = useParty({ onCount: (k) => dailyAdd(k), onHello: () => sendShotRef.current(true) });
    const [myPartyQuests, setMyPartyQuests] = viewState(null);
    const [partyRecommendations, setPartyRecommendations] = viewState([]);
    const [sessionQuestMode, setSessionQuestMode] = viewState(null);
    const [radarEnabled, setRadarEnabled] = viewState(() => currentWebUi()?.load_map_preference("radar_enabled") ?? true);
    const sharedQuestMode = (radarEnabled ? sessionQuestMode : result?.live_game_mode) ?? region.gameMode;
    viewEffect(() => {
        if (!party.code || party.status !== "on") {
            setMyPartyQuests(null);
            party.setMyQuests(null);
            return;
        }
        let active = true;
        const refresh = () => rustUi().system_json(ENGINE_API, "party_mine", { game_mode: sharedQuestMode }).then((list) => {
            if (active && Array.isArray(list?.s)) {
                setMyPartyQuests((old) => JSON.stringify(old) === JSON.stringify(list) ? old : list);
                party.setMyQuests(list);
            }
        }).catch(() => {});
        void refresh();
        const timer = setInterval(refresh, 15000);
        return () => { active = false; clearInterval(timer); };
    }, [party.code, party.status, sharedQuestMode, radarData?.active_quests]);
    const friendQuestsSignature = JSON.stringify(party.friendQuests ?? {});
    viewEffect(() => {
        let active = true;
        const members = Object.entries(party.friendQuests ?? {}).filter(([, list]) => list.m === myPartyQuests?.m).map(([mid, list]) => ({ mid, s: list.s }));
        if (!party.code || party.status !== "on" || !myPartyQuests || !members.length) {
            setPartyRecommendations([]);
            return;
        }
        rustUi().system_json(ENGINE_API, "party_recommend", { game_mode: sharedQuestMode, lang: dataLang(region.lang), members }).then((data) => {
            if (active) setPartyRecommendations(data?.maps ?? []);
        }).catch(() => { if (active) setPartyRecommendations([]); });
        return () => { active = false; };
    }, [party.code, party.status, sharedQuestMode, myPartyQuests, friendQuestsSignature, region.lang]);

    const partyRef = viewRef(party);
    partyRef.current = party;
    const partySentRef = viewRef(null); // 이미 보낸 스크린샷 id(같은 위치 두 번 안 보냄)
    sendShotRef.current = (force) => {
        const d = radarDataRef.current;
        const p = partyRef.current;
        if (!p.code || !d?.shot || !d.map)
            return;
        // 새 스크린샷은 2분 안의 것만(앱을 늦게 켠 옛 스크린샷 제외), 방에 막 들어왔을 땐 30분 안의 마지막 위치
        if (d.shot.age > (force ? 1800 : 120))
            return;
        if (!force && partySentRef.current === d.shot.id)
            return;
        const yaw = d.shot.heading == null ? 0 : (d.shot.heading * Math.PI) / 180; // 방위(도) → 라디안
        if (p.sendPos(d.map.id, d.shot.x, d.shot.z, yaw, Date.now() - d.shot.age * 1000))
            partySentRef.current = d.shot.id;
    };
    const [keyLocks, setKeyLocks] = viewState(null);
    viewEffect(() => {
        const id = status === "success" ? result?.item_id : null;
        if (!id || !radarEnabled) {
            setKeyLocks(null);
            return;
        }
        let dead = false;
        rustUi().system_json(ENGINE_API, "keylocks", { item_id: id, lang: dataLang(region.lang), game_mode: region.gameMode })
            .then((d) => {
            if (!dead)
                setKeyLocks(d && d.map && d.locks.length ? d : null);
        })
            .catch(() => {
            if (!dead)
                setKeyLocks(null);
        });
        return () => {
            dead = true;
        };
    }, [status, result?.item_id, radarEnabled]);
    const [keySpawns, setKeySpawns] = viewState(null);
    const [keySpawnsOn, setKeySpawnsOn] = viewState(() => localStorage.getItem("tarkov.keySpawns.on") !== "false");
    const [keyPins, setKeyPins] = viewState(() => {
        try {
            const saved = JSON.parse(localStorage.getItem("tarkov.keySpawns.pinned") || "[]");
            return Array.isArray(saved) ? saved.filter((pin) => typeof pin?.id === "string" && typeof pin.name === "string").slice(0, 8) : [];
        } catch { return []; }
    });
    const [pinnedSpawns, setPinnedSpawns] = viewState([]);
    const keyMapId = radarData?.map?.id ?? null;
    const saveKeyPins = (pins) => {
        setKeyPins(pins);
        localStorage.setItem("tarkov.keySpawns.pinned", JSON.stringify(pins));
    };
    const keySpawnsRequest = (id, map) => rustUi().system_json(ENGINE_API, "keyspawns", { item_id: id, map: map ?? "", lang: dataLang(region.lang), game_mode: region.gameMode });
    viewEffect(() => {
        const id = status === "success" ? result?.item_id : null;
        let active = true;
        setKeySpawns(null);
        if (id && radarEnabled) keySpawnsRequest(id, keyMapId).then((data) => {
            if (active && data?.item_id === id && (data.reason === null || data.reason === "no_coords")) setKeySpawns(data);
        }).catch(() => {});
        return () => { active = false; };
    }, [status, result?.item_id, radarEnabled, keyMapId, region.lang, region.gameMode]);
    viewEffect(() => {
        let active = true;
        setPinnedSpawns([]);
        const colors = ["#4dd0e1", "#f06292", "#c5e1a5", "#ffb74d", "#b39ddb", "#fff176", "#ff8a65", "#90caf9"];
        if (radarEnabled && keyPins.length) Promise.all(keyPins.map((pin, index) =>
            keySpawnsRequest(pin.id, keyMapId).then((data) => data?.total > 0 ? {
                ...pin, map: data.map?.id, color: colors[index], short: data.short || pin.short || pin.name, spawns: data.spawns ?? [],
                spawnMaps: [...(data.spawns?.length ? [data.map] : []), ...(data.others ?? [])], mixed: data.mixed,
            } : null).catch(() => null)
        )).then((groups) => { if (active) setPinnedSpawns(groups.filter(Boolean)); });
        return () => { active = false; };
    }, [keyMapId, keyPins, radarEnabled, region.lang, region.gameMode]);
    const keySpawnGroups = [
        ...pinnedSpawns.filter((group) => group.spawns.length && keyPins.some((pin) => pin.id === group.id)),
        ...(keySpawnsOn && keySpawns?.map && keySpawns.spawns?.length && !keyPins.some((pin) => pin.id === keySpawns.item_id) ? [{
            id: keySpawns.item_id, name: result?.item_name || keySpawns.short, short: keySpawns.short || result?.short_name || result?.item_name,
            color: "#4dd0e1", map: keySpawns.map.id, spawns: keySpawns.spawns, mixed: keySpawns.mixed,
        }] : []),
    ];
    const displayedKeyPins = keyPins.map((pin) => pinnedSpawns.find((group) => group.id === pin.id) ?? pin);
    const showKeyMap = (map) => {
        radarMapRef.current = map;
        setKeySpawnsOn(true);
        localStorage.setItem("tarkov.keySpawns.on", "true");
        if (wideModeRef.current) void loadRadar();
        else void openRadar(false, false);
    };
    const removeKeyPin = (id) => saveKeyPins(keyPins.filter((pin) => pin.id !== id));

    // 지도가 보는 스크린샷 폴더(사이드카가 기억; 자동 탐색 또는 사용자 지정)
    const [radarFolder, setRadarFolder] = viewState(null);
    const [radarFolderMsg, setRadarFolderMsg] = viewState("");
    const [hotkeyPassthrough, setHotkeyPassthrough] = viewState(() => localStorage.getItem(HOTKEY_PASSTHROUGH_KEY) === "true");
    const hotkeyPassthroughRef = viewRef(hotkeyPassthrough);
    hotkeyPassthroughRef.current = hotkeyPassthrough;
    const [radarShowScav, setRadarShowScav] = viewState(() => localStorage.getItem(RADAR_SCAV_KEY) === "true");
    // 지도 높이(px). 패널 슬라이더로 바꾸고, 열려 있는 동안 카드 폭을 여기에 맞춘다(Radar.js)
    const [radarSize, setRadarSize] = viewState(loadRadarSize);
    const [radarWidth, setRadarWidth] = viewState(loadRadarWidth); // 11-17 카드 지도 가로(0 = 카드 폭)
    // 미니맵 모드(11-05 피드백): 카드 머리글·목록·칩 없이 정사각형 지도만 — 크기·지도 불투명도는 따로 저장
    const [radarMini, setRadarMini] = viewState(() => localStorage.getItem(RADAR_MINI_KEY) === "1");
    const [miniSize, setMiniSize] = viewState(loadMiniSize);
    const [mapAlpha, setMapAlpha] = viewState(loadMapAlpha);
    // 11-12 피드백 #61: 미니맵을 끌어 화면 모서리·가장자리 가까이 놓으면 자석처럼 붙는다(기본 켬, 설정에서 끄면 자유 이동)
    const [miniSnap, setMiniSnap] = viewState(() => currentWebUi()?.load_map_preference("mini_snap") ?? true);
    const miniSnapRef = viewRef(miniSnap);
    miniSnapRef.current = miniSnap;
    // 11-12 피드백 #61-5: 나란히 보기(옆 모니터 큰 지도)를 켠 채 게임 화면 위에도 작은 미니맵 — 따로 띄운 창(MiniWindow.js)
    const [miniWithWide, setMiniWithWide] = viewState(() => currentWebUi()?.load_map_preference("mini_with_wide") ?? false);
    // 11-29 지도 층 단축키(설정 › 단축키) — 본 창만 등록한다(전역 단축키는 앱에 하나)
    const [floorHotkey, setFloorHotkey] = viewState(() => {
        const v = localStorage.getItem(FLOOR_HOTKEY_KEY) || "";
        return FLOOR_HOTKEYS[v] ? v : "";
    });
    const [floorHotkeyFailed, setFloorHotkeyFailed] = viewState(false);
    const registerFloorHotkeys = (id) => {
        if (!IS_MAIN_WINDOW)
            return;
        const k = FLOOR_HOTKEYS[id];
        invoke("register_floor_hotkeys", { up: k?.up ?? "", down: k?.down ?? "" })
            .then(() => {
            setFloorHotkeyFailed(false);
            if (k)
                log(`Frontend: floor hotkeys = ${k.up} / ${k.down}`);
        })
            .catch((e) => {
            setFloorHotkeyFailed(true);
            log(`Frontend: floor hotkeys FAILED (${id}): ${e}`);
        });
    };
    viewEffect(() => {
        registerFloorHotkeys(floorHotkey);
    }, [floorHotkey]);
    // 11-28 피드백 #67 레이드가 끝나면 미니맵 숨기기(기본 켬) · miniAutoHiddenRef = 지금 미니맵이 '우리가 숨긴' 상태(다음 레이드에 다시 띄움)
    const [miniAutoHide, setMiniAutoHide] = viewState(() => currentWebUi()?.load_map_preference("mini_auto_hide") ?? true);
    const miniAutoHideRef = viewRef(miniAutoHide);
    miniAutoHideRef.current = miniAutoHide;
    const miniAutoHiddenRef = viewRef(false);
    // 11-29 나란히 보기 창을 레이드 끝에 '우리가 내린' 상태 — 다음 레이드 로딩·첫 스크린샷에 다시 띄운다
    const wideAutoHiddenRef = viewRef(false);
    // 12-04 사용자 '나란히+미니맵이면 레이드가 끝나도 미니맵이 남음': 나란히 창만 내리고 따로 띄운 미니맵 창(MINI_LABEL)은 안 숨겼다.
    // true = 레이드가 끝나 우리가 숨긴 상태 — 아래 1.5초 확인이 본 창이 보인다고 다시 띄우지 않게, 다음 레이드 로딩·첫 스크린샷에 푼다
    const companionAutoHiddenRef = viewRef(false);
    const wideAutoShow = async (why) => {
        wideAutoHiddenRef.current = false;
        try {
            const win = getCurrentWindow();
            // 12-04 사용자 '게임이 시작되면 다시 떠야 하는데 내려가 있음': 최소화한 창도 isVisible 은 true 이고, 내리기 단추(작업 표시줄)·토글로
            // 내린 것은 창은 보이는 채 카드만 숨은 상태라 '이미 떠 있음'으로 알고 아무 일도 안 했다 → 셋 다 되살린다
            const gone = !(await win.isVisible()) || (await win.isMinimized().catch(() => false));
            if (gone || !cardVisibleRef.current) {
                log(`radar: wide auto-show (${why})`);
                dailyAdd("was"); // 하루 요약: 다음 레이드에 나란히 보기 창을 다시 띄움
                if (gone)
                    await invoke("show_overlay_passive"); // 포커스를 뺏지 않고(게임 입력 그대로)
                showCard();
            }
        }
        catch (e) {
            log(`radar: wide auto-show failed ${String(e)}`);
        }
    };
    viewEffect(() => {
        if (!miniAutoHide)
            dailyAdd("mao"); // 하루 요약: 이 설정을 끈 채 켠 세션
    }, []);
    const pickRadarMini = (v) => {
        if (v)
            setReferenceMap(null);
        dailyAdd(v ? "mmn" : "mmf"); // 11-10 통계: 미니 지도로 줄임·다시 펼침
        if (!v)
            miniReturnRef.current = false;
        setRadarMini(v);
        try {
            localStorage.setItem(RADAR_MINI_KEY, v ? "1" : "0");
        }
        catch { }
    };
    const pickMiniSize = (px) => {
        setMiniSize(px);
        try {
            localStorage.setItem(RADAR_MINI_SIZE_KEY, String(px));
        }
        catch { }
    };
    // 11-22 지도 글자 크기(피드백 #65-1). 끌면 onChange 가 연달아 오므로 하루 요약 mtz 는 1.5초 묶음당 한 번만 센다
    const [mapTextScale, setMapTextScale] = viewState(loadMapTextScale);
    const mtzTimerRef = viewRef(null);
    const pickMapTextScale = (v) => {
        setMapTextScale(v);
        saveMapTextScale(v);
        if (mtzTimerRef.current == null) {
            mtzTimerRef.current = window.setTimeout(() => {
                mtzTimerRef.current = null;
                dailyAdd("mtz");
            }, 1500);
        }
    };
    const pickMapAlpha = (v) => {
        setMapAlpha(v);
        try {
            localStorage.setItem(RADAR_MAP_ALPHA_KEY, String(v));
        }
        catch { }
    };
    const [wideMode, setWideMode] = viewState(() => localStorage.getItem(WIDE_KEY) === "1");
    // 11-18 나란히 보기를 켜고 끌 때(앱을 나란히로 시작할 때 포함) 창 크기가 바뀔 때까지 내용을 감춘다 — 감추지 않으면 창이 아직
    // 작은 카드 크기(세로가 더 김)일 때 한 프레임이 '세로 모니터용 위아래 배치'로 그려졌다가 바뀌어 번쩍였다(사용자 지적·감시 기록).
    const [wideSettling, setWideSettling] = viewState(() => localStorage.getItem(WIDE_KEY) === "1");
    viewEffect(() => {
        if (!wideSettling)
            return;
        const t = window.setTimeout(() => setWideSettling(false), 2500); // 안전장치: 어떤 경로로든 감춤이 남지 않게
        return () => window.clearTimeout(t);
    }, [wideSettling]);
    const [wideMapSide, setWideMapSide] = viewState(() => currentWebUi()?.load_wide_side() ?? "right");
    const wideModeRef = viewRef(wideMode);
    wideModeRef.current = wideMode;
    // PiP(11-05 피드백 '진짜 아무것도 안 뜨고 미니맵만 게임 위에'): 미니맵일 때 창 자체를 지도 크기로 줄여 화면 오른쪽에.
    // 창은 평소 폭 800 고정(높이만 카드에 맞춤)이라 카드만 줄여서는 '창이 안 줄어든다'. F2 조회로 지도가 닫히면 저절로 풀리고
    // 원래 자리에 시세 카드가 뜬다(다음 스크린샷으로 지도가 다시 열리면 다시 PiP).
    // 11-06 사용자 결정: 미니맵 모드와 PiP 를 하나로 — 미니맵 모드를 켜면 늘 이 방식(창 = 지도 크기, 따로 둔 자리, 자동으로 안 숨김).
    // F2 조회 땐 원래 카드 자리·크기로 시세를 보여 주고, 카드 숨김 시간이 지나면 작은 지도로 돌아온다(miniReturnRef).
    const pipActive = radarMini && radarActive && !detachedMap && !showSettings && !wideMode && !reference && !referenceMap;
    const pipActiveRef = viewRef(pipActive);
    pipActiveRef.current = pipActive;
    const pipPrevRef = viewRef(null); // PiP 들어가기 전 창 위치(물리 px)
    const pipMoveArmedAtRef = viewRef(0); // 이 시각 전의 창 이동은 PiP 가 옮긴 것 — 사용자 위치로 저장하지 않는다
    const radarMiniRef = viewRef(radarMini);
    radarMiniRef.current = radarMini;
    // 미니맵(작은 지도)이 떠 있을 때 누른 F2 → 시세 카드를 다 보면(숨김 시간) 작은 지도로 돌아간다
    const miniReturnRef = viewRef(false);
    viewEffect(() => {
        if (pipActive)
            miniReturnRef.current = false; // 작은 지도로 돌아옴(또는 스크린샷으로 다시 열림)
        if (pipActive)
            miniAutoHiddenRef.current = false; // 11-28 #67 어떤 길로든 미니맵이 다시 떴으면 '우리가 숨긴 것' 표시를 푼다
    }, [pipActive]);
    const paneRef = viewRef(null);
    // 세로 모니터(높이 > 폭)에서 나란히 모드 = 카드 위·지도 아래 전체 폭·목록은 지도 밑(11-04 피드백 "세로 서브모니터에서 공간 활용이 아쉽다")
    const [portrait, setPortrait] = viewState(false);
    const [sideH, setSideH] = viewState(0); // 세로 배치에서 대상 목록에 주는 높이(px)
    const [sideWant, setSideWant] = viewState(null);
    const [paneSize, setPaneSize] = viewState(400); // 오른쪽 지도 패널의 지도 높이(패널 높이에서 머리글·칩·안내 줄을 뺀 값)
    // 맵 수동 선택은 이번 실행 동안만(다음 레이드는 로그로 다시 감지)
    const radarMapRef = viewRef(null);
    const radarManualFallbackRef = viewRef(null); // 11-17 새 스크린샷이 풀어 버린 수동 맵 — 로그로 맵을 못 찾으면 되돌린다
    const [radarStory, setRadarStory] = viewState(() => {
        try {
            return localStorage.getItem(RADAR_STORY_KEY) ?? "auto"; // 기본 = 로그 추정(자동)
        }
        catch {
            return "auto";
        }
    });
    const radarStoryRef = viewRef(radarStory);
    const pickRadarStory = (id) => {
        radarStoryRef.current = id;
        setRadarStory(id);
        try { localStorage.setItem(RADAR_STORY_KEY, id); } catch { }
        void loadRadarRef.current();
    };
    const [history, setHistory] = viewState(loadHistory);
    const [forcedMinVersion, setForcedMinVersion] = viewState(null);
    // 11-20 옛 버전 안내 칸: 공지 응답의 notice_below {version, ko, en, ru, zh} — 내 버전이 더 낮으면 조회 카드에 한 줄.
    // 닫으면 그 조회에서만 숨고 다음 조회에 다시 보인다. 칸이 없으면 아무것도 안 한다(서버 쪽은 필요할 때 추가)
    const [noticeBelow, setNoticeBelow] = viewState(null);
    const [noticeBelowClosed, setNoticeBelowClosed] = viewState(false);
    viewEffect(() => {
        if (!result || !noticeBelow)
            return;
        setNoticeBelowClosed(false);
        dailyAdd("nbs"); // 하루 요약: 옛 버전 안내가 조회 카드에 보인 횟수
    }, [result, noticeBelow]);
    const [questStatus, setQuestStatus] = viewState(null);
    const questCfgReportedRef = viewRef(false);
    const [questPathInput, setQuestPathInput] = viewState("");
    const [questDisplayModeSetting, setQuestDisplayModeSetting] = viewState(loadQuestDisplayMode);
    // 실제로 카드·배지가 쓰는 서버 — follow 면 게임 모드에서 파생
    const followedQuestMode = questModeOfGameMode(sharedQuestMode);
    const questDisplayMode = questDisplayModeSetting === "follow" ? followedQuestMode : questDisplayModeSetting;
    // 와이프 리셋 대상(설정 › 퀘스트). 버튼 4개 나열 대신 선택 + 버튼 하나(11-02 설정 재편)
    const [wipeScope, setWipeScope] = viewState(() => questDisplayMode);
    viewEffect(() => setWipeScope(questDisplayMode), [questDisplayMode]);
    // In-app feedback form (posts to the DB). Mutually exclusive with the
    // donate panel so the two don't stack.
    const [showFeedback, setShowFeedback] = viewState(false);
    const [devReplies, setDevReplies] = viewState([]);
    const ackDevReply = (n) => {
        rustUi().acknowledge_dev_reply(n);
        setDevReplies((rs) => rs.filter((r) => r.n !== n));
    };
    const [feedbackText, setFeedbackText] = viewState("");
    // Attached screenshot as a compressed JPEG data URL (null = none).
    const [feedbackImage, setFeedbackImage] = viewState(null);
    // 1.3.1 사이드카에 지금 쓰는 (게임 언어, 모드)를 알린다 — 그 조합만 10분마다 시세 목록 갱신(예전 9개 전부).
    // 사이드카가 막 켜지는 중이면 2초 간격으로 몇 번 더 시도.
    const activeLang = getGameLang(region);
    viewEffect(() => {
        const sync = rustUi().sync_catalog(() => ENGINE_API, activeLang, region.gameMode);
        return () => sync.free();
    }, [activeLang, region.gameMode]);
    const [autoLookup, setAutoLookup] = viewState(() => {
        try {
            return localStorage.getItem(AUTO_LOOKUP_KEY) === "1";
        }
        catch {
            return false;
        }
    });
    const autoMissAtRef = viewRef(0); // 자동 조회가 마지막으로 이름을 못 읽은 시각(Date.now, 같은 자리 재시도용)
    const autoShownAtRef = viewRef(0); // 자동 조회로 카드가 마지막으로 뜬 시각(Date.now) — 뜬 뒤 F2·바로 숨김 계측
    const [autoTipOff, setAutoTipOff] = viewState(false); // 이 PC 에서 툴팁 판정이 꺼짐 → 자동 조회가 거의 안 뜬다(설정 안내)
    // 12-02 하루 요약: alo 켠 채 시작한 세션 · alx 설정에서 끔(12-04 단축키로 끈 것은 alx 에 안 셈) · alb 단축키를 정해 둔 세션 · alh 단축키로 켜고 끔
    const [autoHotkey, setAutoHotkey] = viewState(() => {
        try {
            return localStorage.getItem(AUTO_HOTKEY_KEY) || "";
        }
        catch {
            return "";
        }
    });
    const [autoHotkeyFailed, setAutoHotkeyFailed] = viewState(false);
    const autoLookupRef = viewRef(autoLookup);
    autoLookupRef.current = autoLookup;
    const autoByKeyRef = viewRef(false); // 이번 바뀜이 단축키 때문인가(alx 에서 뺌)
    // 12-04 사용자 '시세 오버레이가 내려가 있을 때는 자동 조회 안 되게': 사용자가 카드를 직접 내린 상태(토글 단축키·내리기 단추).
    // 시간이 지나 저절로 숨은 카드는 '내린 것'이 아니다 — 그때도 멈추면 자동 조회가 한 번 뜨고 다시는 안 뜬다
    const userLoweredRef = viewRef(false);
    const loweredInRaidRef = viewRef(false); // 레이드 중에 직접 내렸나 — 그때는 다음 레이드에도 저절로 안 띄운다(게임을 가리지 않게)
    const autoHkAtRef = viewRef(0);
    const autoHkCountedRef = viewRef(false);
    // 마우스 버튼이면 키보드 칸을, 키보드면 마우스 칸을 비운다(조회·토글과 같은 방식)
    const registerAutoHotkey = (key) => {
        if (!IS_MAIN_WINDOW)
            return;
        const mouse = isMouseHotkey(key);
        invoke(mouse ? "register_auto_hotkey" : "register_auto_mouse", mouse ? { accelerator: "" } : { button: "" }).catch(() => { });
        invoke(mouse ? "register_auto_mouse" : "register_auto_hotkey", mouse ? { button: key } : { accelerator: key })
            .then(() => {
            setAutoHotkeyFailed(false);
            if (key)
                log(`Frontend: auto hotkey = ${key}`);
        })
            .catch((e) => {
            setAutoHotkeyFailed(true);
            log(`Frontend: auto hotkey FAILED (${key}): ${e}`);
        });
    };
    viewEffect(() => {
        try {
            localStorage.setItem(AUTO_HOTKEY_KEY, autoHotkey);
        }
        catch { }
        if (autoHotkey && !autoHkCountedRef.current) {
            autoHkCountedRef.current = true;
            dailyAdd("alb");
        }
        registerAutoHotkey(autoHotkey);
    }, [autoHotkey]);
    // 12-04 사용자 '단축키로 온오프': 창·카드는 그대로 두고 자동 조회만 켜고 끈다. 창이 보이면 위쪽 띠로, 숨어 있으면 윈도우 알림으로 알린다
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        const un = listen("hotkey-auto", async () => {
            if (Date.now() - autoHkAtRef.current < 250)
                return; // 키 되풀이(누르고 있기)로 두 번 뒤집히지 않게
            autoHkAtRef.current = Date.now();
            const on = !autoLookupRef.current;
            autoLookupRef.current = on;
            autoByKeyRef.current = true;
            setAutoLookup(on);
            dailyAdd("alh");
            log(`Frontend: auto lookup ${on ? "on" : "off"} (hotkey)`);
            const tt = T[loadRegion().lang];
            const text = on ? tt.autoHotkeyOn : tt.autoHotkeyOffMsg;
            const visible = await getCurrentWindow().isVisible().catch(() => true);
            if (visible) {
                setRstToast(text);
                window.setTimeout(() => setRstToast((cur) => (cur === text ? null : cur)), 2500);
            }
            else if (await isPermissionGranted().catch(() => false)) {
                sendNotification({ title: "Tarkov Price Overlay", body: text });
            }
        });
        return () => {
            un.then((f) => f());
        };
    }, []);
    const autoCountedRef = viewRef(false);
    const autoPrevRef = viewRef(autoLookup);
    viewEffect(() => {
        if (autoLookup && !autoCountedRef.current) {
            autoCountedRef.current = true;
            dailyAdd("alo");
        }
        if (autoPrevRef.current && !autoLookup && !autoByKeyRef.current)
            dailyAdd("alx");
        autoByKeyRef.current = false;
        autoPrevRef.current = autoLookup;
    }, [autoLookup]);
    viewEffect(() => {
        if (!showSettings || !autoLookup)
            return;
        rustUi().system_json(ENGINE_API, "autoscan_status", null)
            .then((d) => setAutoTipOff(!!d?.tooltip_off))
            .catch(() => { });
    }, [showSettings, autoLookup]);
    viewEffect(() => {
        try {
            localStorage.setItem(AUTO_LOOKUP_KEY, autoLookup ? "1" : "0");
        }
        catch { }
        if (!autoLookup)
            return;
        let dead = false;
        let busy = false;
        const gate = new (rustUi().AutoLookupGate)(autoMissAtRef.current);
        let fg = "other";
        let fgAt = 0;
        let lowered = false; // 오버레이가 내려가 있음(카드를 직접 내림·창이 숨김/최소화) — 자동 조회를 쉰다
        const tick = async () => {
            if (dead || busy)
                return;
            busy = true;
            try {
                const now = performance.now();
                if (now - fgAt > 1000) {
                    fg = await invoke("get_foreground_kind").catch(() => "other");
                    fgAt = now;
                    const win = getCurrentWindow();
                    const gone = !(await win.isVisible().catch(() => true)) || (await win.isMinimized().catch(() => false));
                    if (dead) return;
                    const was = lowered;
                    lowered = gone || userLoweredRef.current;
                    if (lowered !== was) {
                        log(`auto: ${lowered ? "paused (overlay lowered)" : "resumed"}`);
                        if (lowered && fg === "game")
                            dailyAdd("alw"); // 하루 요약: 게임 중 오버레이를 내려 자동 조회가 쉰 횟수
                        gate.reset_misses();
                    }
                }
                if (lowered || userLoweredRef.current)
                    return;
                // 개발 시험용: localStorage tarkov.autoLookupAnyWindow=1 이면 게임이 앞에 없어도 돈다(게임 없이 루프 확인)
                const anyWin = localStorage.getItem("tarkov.autoLookupAnyWindow") === "1";
                if ((fg !== "game" && !anyWin) || rustUi().lookup_in_flight() || showSettingsRef.current || captureModalOpenRef.current)
                    return;
                const c = await invoke("get_cursor_position");
                if (dead) return;
                if (!gate.should_peek(c.x, c.y, !!c.left, now, autoMissAtRef.current, Date.now()))
                    return;
                const tooltip = await rustUi().auto_lookup_peek(ENGINE_API, loadRegion(), c.x, c.y);
                if (dead) return;
                const waited = gate.peek_result(c.x, c.y, now, tooltip);
                if (waited == null) return;
                log(`auto: tooltip after stop ${waited}`);
                diag(`auto ${waited}`);
                await emit("hotkey-lookup", { x: c.x, y: c.y, auto: true });
            }
            catch {
            }
            finally {
                busy = false;
            }
        };
        const id = window.setInterval(() => void tick(), AUTO_TICK_MS);
        return () => {
            dead = true;
            window.clearInterval(id);
            gate.free();
        };
    }, [autoLookup]);
    // 11-06 진단 정보 함께 보내기 — 11-07 인게임 메모: "기본으로 체크돼 있는 건 별로" → 기본 꺼짐, 마지막 선택 기억
    const [feedbackDiag, setFeedbackDiag] = viewState(() => {
        try {
            return localStorage.getItem(FEEDBACK_DIAG_KEY) === "1";
        }
        catch {
            return false;
        }
    });
    // 진단 덩어리: 버전·설정·모니터·창·게임 화면 모드 + 최근 사건(diagLog). 남은 글자(room)에 맞춰 자른다
    const buildDiag = async (room) => {
        const head = [`앱 ${APP_VERSION} · ${navigator.userAgent.match(/Windows NT [\d.]+/)?.[0] ?? ""}`];
        try {
            head.push("설정 " + Object.entries(region).filter(([, v]) => typeof v !== "object").map(([k, v]) => `${k}=${v}`).join(",").slice(0, 700));
        }
        catch { }
        head.push(`단축키=${hotkey} 공유=${hotkeyPassthrough ? 1 : 0} 나란히=${wideMode ? 1 : 0} 미니맵=${radarMini ? 1 : 0} 지도열림=${radarActive ? 1 : 0}`);
        try {
            const mons = await availableMonitors();
            head.push("모니터 " + mons.map((m) => `${m.size.width}x${m.size.height}@${Math.round(m.scaleFactor * 100)}%(${m.position.x},${m.position.y})`).join(" "));
            const win = getCurrentWindow();
            const [p, z, sf] = await Promise.all([win.outerPosition(), win.outerSize(), win.scaleFactor()]);
            head.push(`창 ${z.width}x${z.height}@${Math.round(sf * 100)}%(${p.x},${p.y})`);
        }
        catch { }
        try {
            const env = await rustUi().read_environment(ENGINE_API);
            const d = env.eft_display;
            head.push(`OS ${env.os ?? "?"} · 게임 화면 ` + (d ? `mode=${d.fullscreen_mode}(0전체·1테두리없음·2최대화·3창) ${d.resolution?.Width}x${d.resolution?.Height} 모니터#${d.display}` : env.eft_display_error ?? "?"));
        }
        catch {
            head.push("게임 화면 설정: 사이드카 응답 없음");
        }
        // 11-26 피드백 #66(프레스티지 뒤 옛 퀘스트가 지도에 남음): 모드별 프레스티지 감지 시각·옛 기록 무시 기준 시각
        // — 감지가 됐는지(못 됐는지)를 제보만 보고 가르려고. 0 = 없음
        try {
            const day = (s) => (s ? new Date(s * 1000).toISOString().slice(0, 16).replace("T", " ") : "0");
            const pr = questStatus?.prestige_by_mode ?? {};
            const ib = questStatus?.ignore_before_by_mode ?? {};
            head.push("퀘스트 " + ["pvp", "pve", "season"].map((m) => `${m}:프레스티지=${day(pr[m])},무시기준=${day(ib[m])}`).join(" "));
        }
        catch { }
        return diagBlock(head, Math.max(200, room));
    };
    // "empty" = 내용 없이 보내기를 눌렀을 때(전송 실패와 다른 안내 — t.feedbackEmpty)
    const [feedbackStatus, setFeedbackStatus] = viewState("idle");
    const [showDonate, setShowDonate] = viewState(false);
    // Default donate tab follows the user's UI language (Korean → KakaoPay first,
    // others → PayPal first). They can flip with the tabs.
    const [donateTab, setDonateTab] = viewState(region.lang === "ko" ? "kakao" : "paypal");
    const [donateCopied, setDonateCopied] = viewState(false);
    const hideTimerRef = viewRef(null);
    // Lookup generation counter + in-flight flag. The counter lets a late
    // response (e.g. the 1.5s network retry losing a race against a newer F2
    // press) detect it's stale and skip setResult/setHistory — without it the
    // retry could overwrite a fresher result. The flag keeps auto-hide from
    // firing mid-lookup (a settings-close used to schedule a hide DURING a
    // slow OCR fetch and the result arrived on a hidden card).
    // 11-21 실기: 앱 화면이 새로고침되면(F5·백업 복원 뒤 다시 불러오기 등) 0 부터 다시 세어, 엔진이 기억하는 더 큰 번호보다
    // 작아진 뒤의 조회가 전부 '밀린 조회'(superseded)로 버려졌다 → F2 를 눌러도 아무 반응 없음. 지금 시각(ms)에서 시작해
    // 다시 불러와도 번호가 늘 앞의 것보다 크게 한다(엔진은 큰 정수를 그대로 비교).
    // Abort handle of the lookup in flight. A new press ABORTS the old request
    // (not just ignores its result): without this, spamming F2 stacked real
    // concurrent OCR passes in the sidecar's threadpool — measured 383ms →
    // 1078ms per pass at 4-way concurrency, exactly when the user is in-game
    // and CPU-sensitive. The seq token still guards against stragglers.
    // Set when Rust gives up restarting the sidecar (budget exhausted). From
    // then on "auto-recovering, try again" would be a LIE — connection errors
    // switch to an honest "restart the app" instruction instead.
    const sidecarDeadRef = viewRef(false);
    const sidecarExitReasonRef = viewRef("");
    // 11-08 통계 후속: 사이드카 실행 파일이 없음(백신 격리 추정) — 다시 실행해도 소용없으니 복원·예외·재설치 안내
    const sidecarMissingRef = viewRef(false);
    // 11-15 releases 이슈 #5: Windows 스마트 앱 컨트롤이 서명 없는 새 시세 엔진을 막음(os error 4551) — 다시 실행해도 같으니 바로 알린다
    const sidecarBlockedRef = viewRef(false);
    const sidecarPortBusyRef = viewRef(false); // 11-19 다른 프로그램이 포트 8765 를 잡아 엔진을 못 띄움
    const connFailRef = viewRef(0); // 연결 실패 연속 횟수(조회 성공하면 0)
    viewEffect(() => {
        const un = listen("sidecar-dead", (e) => {
            log("Frontend: sidecar-dead received — restart budget exhausted");
            sidecarDeadRef.current = true;
            sidecarExitReasonRef.current = String(e.payload ?? "");
            // 이유(spawn failed: … / unexpected exit code=…)를 짧은 태그로. 경로·개인정보 없음.
            // 11-18 셸이 엔진의 마지막 오류 이름·번호를 '|' 뒤에 붙인다(예: unexpected exit code=1|OSError_10048) — 그 부분도 담는다
            const [head, tag] = String(e.payload ?? "").split("|");
            // 11-20 서버는 64자를 넘는 detail 을 통째로 버린다 → 'dead:' + 앞부분 + '|태그' 를 64자 안에. 꼬리 태그를 살리고 앞부분을 줄인다
            const tagPart = tag ? "|" + tag.replace(/[^A-Za-z0-9_]+/g, "").slice(0, 40) : "";
            const why = head.toLowerCase().replace(/[^a-z0-9_:=\-]+/g, "_").slice(0, Math.max(8, 64 - 5 - tagPart.length)) + tagPart;
            reportEvent("sidecar_fail", `dead:${why || "unknown"}`.slice(0, 64));
        });
        const onMissing = async () => {
            if (sidecarMissingRef.current)
                return;
            log("Frontend: sidecar-missing — tarkov-server.exe not found (AV quarantine?)");
            sidecarMissingRef.current = true;
            // F2 를 기다리지 않고 바로 카드로 알린다
            try {
                if (!(await getCurrentWindow().isVisible()))
                    await invoke("show_overlay_passive");
            }
            catch { }
            showCard();
            setShowSettings(false);
            setRadarActive(false);
            setError(T[loadRegion().lang].sidecarMissing);
            setStatus("error");
        };
        const unMissing = listen("sidecar-missing", () => void onMissing());
        const onBlocked = async () => {
            if (sidecarBlockedRef.current)
                return;
            log("Frontend: sidecar-blocked — Windows application control (Smart App Control?) blocked tarkov-server.exe");
            sidecarBlockedRef.current = true;
            reportEvent("sidecar_fail", "blocked:app_control");
            try {
                if (!(await getCurrentWindow().isVisible()))
                    await invoke("show_overlay_passive");
            }
            catch { }
            showCard();
            setShowSettings(false);
            setRadarActive(false);
            setError(T[loadRegion().lang].sidecarBlocked);
            setStatus("error");
        };
        const unBlocked = listen("sidecar-blocked", () => void onBlocked());
        // 11-19 다른 프로그램이 포트를 잡으면 엔진은 재시도하지 않고 포트가 빌 때까지 기다린다(lib.rs wait_port_then_spawn).
        // 하루 요약 spw = 포트 대기에 들어간 세션(엔진이 못 뜬 원인 중 '다른 프로그램' 몫)
        let portWaitCounted = false;
        const onPortBusy = () => {
            log("Frontend: sidecar-port-busy — another program holds the engine port");
            sidecarPortBusyRef.current = true;
            if (!portWaitCounted) {
                portWaitCounted = true;
                dailyAdd("spw");
            }
        };
        const unPortBusy = listen("sidecar-port-busy", onPortBusy);
        const unPortFree = listen("sidecar-port-free", () => {
            log("Frontend: sidecar-port-free — engine starting");
            sidecarPortBusyRef.current = false;
            resendEngineState();
        });
        const unRestart = listen("sidecar-restart", () => {
            dailyAdd("sr"); // 11-09 조용한 재시작 횟수(하루 요약 sr)
            resendEngineState();
        });
        const unEnginePort = listen("engine-port", () => resendEngineState()); // 11-23 다른 포트로 다시 뜸
        // 사이드카는 웹뷰가 듣기 전에 띄우므로 첫 실패 이벤트는 지나간다 → 뜰 때 한 번, 잠시 뒤 한 번 더 묻는다
        const ask = () => {
            invoke("sidecar_missing_state")
                .then((m) => {
                if (m)
                    void onMissing();
            })
                .catch(() => { });
            invoke("sidecar_blocked_state")
                .then((b) => {
                if (b)
                    void onBlocked();
            })
                .catch(() => { });
            invoke("sidecar_port_busy_state")
                .then((b) => {
                if (b)
                    onPortBusy();
            })
                .catch(() => { });
        };
        ask();
        const again = window.setTimeout(ask, 3000);
        return () => {
            un.then((fn) => fn());
            unMissing.then((fn) => fn());
            unBlocked.then((fn) => fn());
            unPortBusy.then((fn) => fn());
            unPortFree.then((fn) => fn());
            unRestart.then((fn) => fn());
            unEnginePort.then((fn) => fn());
            window.clearTimeout(again);
        };
    }, []);
    const hideDelayRef = viewRef(region.hideDelaySec);
    viewEffect(() => {
        hideDelayRef.current = region.hideDelaySec;
    }, [region.hideDelaySec]);
    /** 설정 패널이 지금 가질 수 있는 최대 높이(px) = 창이 커질 수 있는 한계(화면 아래 여백까지) − 오버레이 여백 −
     *  패널을 뺀 카드 내용(헤더·배너·카드 안쪽 여백). 이 값 이하면 카드는 스크롤되지 않고 패널만 스크롤된다.
     *  나란히 모드는 창이 모니터 크기로 고정이라 창 높이 자체가 한계. */
    const settingsMaxH = () => {
        const el = settingsRef.current;
        const cardEl = cardRef.current;
        if (!el || !cardEl)
            return 2000;
        const others = cardEl.scrollHeight + (cardEl.offsetHeight - cardEl.clientHeight) - el.offsetHeight; // 카드 테두리 포함
        const limit = wideModeRef.current ? window.innerHeight : maxWinHRef.current;
        return Math.max(200, Math.min(2000, Math.floor(limit - WIN_VPAD - others)));
    };
    // Settings panel: restore user's last-chosen height from localStorage
    // (CSS `resize: vertical`). Effect runs whenever the panel mounts (i.e.
    // every time showSettings flips to true). A ResizeObserver writes the
    // height back to storage on each drag — and ALSO triggers the card's
    // window-resize logic, because the card's own ResizeObserver doesn't
    // fire when an inner element's height changes via inline style (the
    // card's box stays capped at max-height, so its observed box never
    // changes, but the natural content grew).
    viewEffect(() => {
        if (!showSettings)
            return;
        const el = settingsRef.current;
        const cardEl = cardRef.current;
        if (!el || !cardEl)
            return;
        // 저장된 높이는 '원하는 높이'일 뿐 — 지금 화면에 들어가는 높이로 잘라 넣는다. 넓은 모니터·나란히 모드에서
        // 키워 둔 값(예: 1,600px)을 작은 창에서 그대로 쓰면 카드도 스크롤되고 패널도 스크롤돼 막대가 둘 보였다(11-02 제보)
        const stored = localStorage.getItem(SETTINGS_HEIGHT_KEY);
        const n = stored ? parseInt(stored) : NaN;
        const want = !isNaN(n) && n >= 200 && n <= 2000 ? n : el.offsetHeight;
        el.style.height = `${Math.min(want, settingsMaxH())}px`;
        const ro = new ResizeObserver(() => {
            // 높이 저장은 사용자가 손잡이를 끌었을 때(onResizeHandleDown 의 onUp)만 — 여기서 저장하면 화면에 맞춰
            // 잘린 값이 '원하는 높이'를 덮어써 큰 화면으로 돌아가도 작은 패널로 남는다
            // 지도 나란히 모드: 창은 모니터 크기 그대로(여기서 800×내용 높이로 되돌리면 패널이 카드를 눌러 버린다)
            if (wideModeRef.current)
                return;
            // 카드 크기 맞춤과 같은 함수로(11-07 2차: 여기서 따로 LogicalSize 로 setSize 하던 것이 카드 쪽 apply 와 다른 값을 넣어
            // 125% 에서 732↔734 무한 왕복 — 1px 넘침 → 카드 스크롤 막대 → 패널 폭 변화 → 이 감시 → 다른 높이 요청)
            applySizeRef.current?.();
        });
        ro.observe(el);
        return () => ro.disconnect();
    }, [showSettings]);
    // Esc closes the capture-region modal. Doesn't interfere with hotkey
    // recording (that uses key recording handlers attached only while
    // recordingTarget != null) or other modals.
    viewEffect(() => {
        if (!captureModalOpen)
            return;
        const onKey = (e) => {
            if (e.key === "Escape") {
                e.preventDefault();
                setCaptureModalOpen(false);
            }
        };
        window.addEventListener("keydown", onKey);
        return () => window.removeEventListener("keydown", onKey);
    }, [captureModalOpen]);
    // First-launch: scale capture-region defaults to the primary monitor.
    // 1080p users get the original defaults (scale=1.0). QHD/4K users get
    // proportionally larger boxes so the inventory hover tooltip lands
    // inside the capture area. No-op on subsequent launches.
    viewEffect(() => {
        let cancelled = false;
        applyMonitorScaling(false).then((r) => {
            if (r && !cancelled)
                setRegion(r);
        });
        return () => {
            cancelled = true;
        };
    }, []);
    // Anonymous launch ping. Opt-out: fires by default, suppressed only if the
    // user previously turned stats off. reportEvent rechecks at call-time, so
    // toggling off mid-session also stops future pings.
    viewEffect(() => {
        // Resolve the machine-wide install id FIRST so a reinstalled PC reports its
        // original id instead of a fresh localStorage one (see initInstallId).
        void (async () => {
            await initInstallId();
            reportEvent("launch");
            // 11-22 앞 실행이 비정상으로 끝났으면(충돌·강제 종료 — 그사이 재부팅은 제외) 하루 요약 ucx 로 한 번 센다(run_marker.rs, 서버 호출 없음)
            invoke("take_unclean_exit")
                .then((d) => {
                if (d) {
                    dailyAdd("ucx");
                    console.log(`[run] unclean exit before this launch: ${d}`);
                }
            })
                .catch(() => { });
            // 11-23 엔진이 기본 포트가 아닌 포트로 떴다(8765 를 다른 프로그램이 씀 — 깃허브 이슈 #3) → 하루 요약 epo
            if (enginePort !== DEFAULT_ENGINE_PORT)
                dailyAdd("epo");
            // 11-23 공식 빌드 확인 표식: 지금 · 엔진이 늦게 뜰 때를 위해 15초 뒤 · 그 뒤 30분마다(UTC 날짜가 바뀌면 새 값)
            void refreshBuildIdent();
            window.setTimeout(() => void refreshBuildIdent(), 15000);
            // 11-23 손으로 '진행 중' 표시한 퀘스트를 엔진에(엔진은 메모리에만 들고 있어 다시 켜지면 비므로 3분마다도)
            void syncManualStarted();
            window.setTimeout(() => void syncManualStarted(), 15000);
            window.setInterval(() => void syncManualStarted(), 3 * 60 * 1000);
            // 11-23 점검: 30분 → 5분 — bp 는 UTC 날짜별 값이라 자정(한국 09:00) 뒤 최대 30분 동안 엔진이 어제 값을 들고 있었다
            // (같은 PC 안 요청 두 번, 계산은 날짜별 캐시라 서버·외부 사용량 영향 없음)
            window.setInterval(() => void refreshBuildIdent(), 5 * 60 * 1000);
            // Hotkey binding at session start (default / custom_key / custom_mouse).
            // Read straight from storage so it reflects the persisted choice, not a
            // mid-session edit. Lets the dashboard split the "never looked up" cohort
            // into "rebound the key" vs. a true activation gap.
            reportEvent("hotkey", hotkeyKind(loadHotkey()));
            // 11-03 화면 해상도·배율(물리 픽셀): 빈 캡처·오독 실패가 특정 환경에 몰리는지 보기 위해
            try {
                const dpr = window.devicePixelRatio || 1;
                const w = Math.round((window.screen?.width ?? 0) * dpr);
                const h = Math.round((window.screen?.height ?? 0) * dpr);
                if (w > 0 && h > 0)
                    reportEvent("display", `${w}x${h}@${Math.round(dpr * 100)}`);
            }
            catch { }
            // 11-03 설정 한 줄: 언어·게임 언어·모드·지도·나란히·단축키·키 공유·자동 숨김·퀘스트 표시(≤64자)
            try {
                const r = loadRegion();
                reportEvent("config", [
                    `l=${r.lang}`,
                    `g=${r.gameLang ?? "-"}`,
                    `m=${r.gameMode}`,
                    `map=${Number(currentWebUi()?.load_map_preference("radar_enabled") ?? true)}`,
                    `w=${localStorage.getItem(WIDE_KEY) === "1" ? 1 : 0}`,
                    `hk=${hotkeyKind(loadHotkey())}`,
                    `s=${localStorage.getItem(HOTKEY_PASSTHROUGH_KEY) === "true" ? 1 : 0}`,
                    `ah=${r.autoHide ? 1 : 0}`,
                    `q=${r.showQuests ? 1 : 0}`,
                ].join(";").slice(0, 64));
            }
            catch { }
        })();
    }, []);
    viewEffect(() => {
        reportEvent("install_mode", "portable");
    }, []);
    // Fetch the server-driven announcement on launch. Show it at most once per
    // local day, and again whenever the content (id = updated_at) changes —
    // even same day. Marking it seen the moment we decide to show it means a
    // same-day relaunch won't repeat it. Silent on any failure.
    viewEffect(() => {
        rustUi().load_announcement(APP_VERSION).then((data) => {
            if (!data) return;
            if (data.force) {
                setForcedMinVersion(data.force);
                log(`update: forced — ${APP_VERSION} < min ${data.force}`);
            }
            setPartyRemoteOff(data.partyOff);
            if (data.notice) setNoticeBelow(data.notice);
            if (data.replies.length) {
                setDevReplies(data.replies);
                log(`reply: ${data.replies.length} new`);
            }
            if (data.announcement) {
                if (["ko", "en", "ru", "zh"].some((lang) => String(data.announcement[lang] ?? "").trimStart().startsWith("🛠"))) setMaintenance(data.announcement);
                else setRemoteAnnounce(data.announcement);
            }
        }).catch(() => dailyAdd("anf"));
    }, []);
    // 11-20 데이터 백업(1.3.6): 백업 대상(src/backup.js 허용 목록)이 바뀌면 5초 안에 엔진에 스냅샷을 올리고(로컬, 외부 요청 0),
    // 사이트가 보낸 복원이 기다리고 있으면 확인 창을 띄운다. 수락 = 허용 키만 덮어쓰고 다시 불러오기(설치 번호는 그대로).
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        const backup = new (rustUi().BackupSession)();
        let asking = false;
        // 11-20 사용자 시험 '앱에선 반응이 없어 된 건지 모르겠다' → 결과를 화면 띠(재입고 알림과 같은 자리)로 한 줄 알린다.
        // 수락은 다시 불러온 뒤에 보여야 하므로 바뀐 것 요약을 잠깐 저장해 두고(백업 대상 아님), 켜질 때 꺼내 보여 주고 지운다.
        const showBackupBand = (text) => {
            setRstToast(text);
            window.setTimeout(() => setRstToast((cur) => (cur === text ? null : cur)), 12000);
        };
        const done = rustUi().take_backup_summary();
        if (done) showBackupBand(T[region.lang].backupDoneToast.replace("{items}", done));
        let dead = false;
        const tick = async () => {
            if (dead || asking)
                return;
            try {
                const candidate = await backup.poll(ENGINE_API, APP_VERSION);
                if (!candidate || dead) return;
                asking = true;
                const L = T[region.lang];
                const { pending, plan, nSet, takeId } = candidate;
                const parts = [
                    nSet ? L.backupItemSettings.replace("{n}", String(nSet)) : "",
                    plan.hideout ? L.backupItemHideout.replace("{n}", String(Object.keys(plan.hideout).length)) : "",
                    plan.questsAdd.length ? L.backupItemQuests.replace("{n}", String(plan.questsAdd.length)) : "",
                    plan.faction ? L.backupItemFaction : "",
                    plan.promoAdd.length ? L.backupItemPromo.replace("{n}", String(plan.promoAdd.length)) : "",
                    takeId ? L.backupItemId : "",
                ].filter(Boolean);
                const when = pending.saved_at ? new Date(pending.saved_at).toLocaleString() : "?";
                const yes = await ask(L.backupAskBody.replace("{when}", when).replace("{ver}", pending.app_version || "?").replace("{items}", parts.join(" · ") || "—"), { title: L.backupAskTitle, kind: "warning", okLabel: L.backupAskOk, cancelLabel: L.backupAskCancel }).catch(() => false);
                await rustUi().resolve_backup(ENGINE_API, candidate, !!yes, parts.join(" · ") || "—");
                if (!yes) {
                    showBackupBand(L.backupRejectedToast);
                    asking = false;
                    return;
                }
                window.setTimeout(() => window.location.reload(), 300);
            }
            catch {
                // 엔진이 아직 안 떴거나 재시작 중 — 다음 틱에
            }
        };
        const first = window.setTimeout(() => void tick(), 4000);
        const iv = window.setInterval(() => void tick(), 5000);
        return () => {
            dead = true;
            window.clearTimeout(first);
            window.clearInterval(iv);
            backup.free();
        };
    }, [region.lang]);
    // Live capture-region preview: while the user is editing offsets, two
    // small transparent windows (red = primary, yellow = ground) show on the
    // screen so it's visually obvious where each capture box will land.
    //
    // Two anchor modes (see PREVIEW_ANCHOR_KEY):
    //   "center" (default) — rectangles pin to the primary monitor center,
    //     regardless of cursor movement. Lets the user freely move the mouse
    //     to reach sliders or look at game UI without the preview jumping.
    //   "cursor" (legacy) — rectangles track the cursor when it's over the
    //     game, freezing only when the cursor enters the card. Useful for
    //     aligning against a real inventory hover.
    const previewRefRef = viewRef(null);
    viewEffect(() => {
        // Hide if settings closed, modal not open, OR the card itself is
        // invisible (auto-hide). Otherwise the rectangles linger on screen
        // with no UI to dismiss them. Modal open is the new gate — the old
        // inline `showCaptureRegion` toggle is no longer the trigger.
        if (!showSettings || !captureModalOpen || !cardVisible) {
            previewRefRef.current = null;
            invoke("hide_preview_rect", { label: "preview-primary" }).catch(() => { });
            invoke("hide_preview_rect", { label: "preview-ground" }).catch(() => { });
            invoke("hide_preview_rect", { label: "preview-anchor" }).catch(() => { });
            return;
        }
        let cancelled = false;
        // Keep the crosshair centered on the simulated cursor position.
        const ANCHOR_SIZE = 24;
        // Anchor-center path: pin the reference to the primary monitor center
        // once and show the rectangles + the crosshair marker. No polling
        // needed — re-positions only when slider values change via deps.
        if (previewAnchorMode === "center") {
            (async () => {
                try {
                    const mon = await primaryMonitor();
                    if (cancelled || !mon)
                        return;
                    const ref = {
                        x: mon.position.x + Math.floor(mon.size.width / 2),
                        y: mon.position.y + Math.floor(mon.size.height / 2),
                    };
                    previewRefRef.current = ref;
                    await invoke("show_preview_rect", {
                        label: "preview-anchor",
                        x: ref.x - Math.floor(ANCHOR_SIZE / 2),
                        y: ref.y - Math.floor(ANCHOR_SIZE / 2),
                        width: ANCHOR_SIZE,
                        height: ANCHOR_SIZE,
                    });
                    if (cancelled)
                        return;
                    await invoke("show_preview_rect", {
                        label: "preview-primary",
                        x: ref.x + region.offsetX,
                        y: ref.y + region.offsetY,
                        width: region.width,
                        height: region.height,
                    });
                    if (cancelled)
                        return;
                    await invoke("show_preview_rect", {
                        label: "preview-ground",
                        x: ref.x + region.groundOffsetX,
                        y: ref.y + region.groundOffsetY,
                        width: region.groundWidth,
                        height: region.groundHeight,
                    });
                }
                catch { }
            })();
            return () => {
                cancelled = true;
                invoke("hide_preview_rect", { label: "preview-primary" }).catch(() => { });
                invoke("hide_preview_rect", { label: "preview-ground" }).catch(() => { });
                invoke("hide_preview_rect", { label: "preview-anchor" }).catch(() => { });
            };
        }
        // Anchor-cursor path: keep the legacy poll loop.
        const tick = async () => {
            try {
                // Defensive: bail out if the main overlay was hidden (X button,
                // Alt+F4, tray Exit, etc.) while polling is still active. The
                // viewEffect cleanup also handles this, but state updates can
                // race with mid-flight invokes — checking here guarantees we
                // never call show_preview_rect after the windows were hidden
                // natively.
                const win = getCurrentWindow();
                const visible = await win.isVisible();
                if (cancelled || !visible) {
                    invoke("hide_preview_rect", { label: "preview-primary" }).catch(() => { });
                    invoke("hide_preview_rect", { label: "preview-ground" }).catch(() => { });
                    return;
                }
                const pos = await invoke("get_cursor_position");
                if (cancelled)
                    return;
                // Check whether the cursor is over the visible CARD specifically,
                // not the whole 800×600 overlay window. The window is mostly
                // transparent / click-through; using its bounds treats invisible
                // empty area as "inside overlay" and freezes the preview when the
                // user is actually pointing at the game. Use the card element's
                // bounding rect translated to screen coordinates, accounting for
                // DPI (getBoundingClientRect is in CSS px, cursor pos is in
                // physical px).
                const wp = await win.outerPosition();
                const cardEl = cardRef.current;
                let inside = false;
                if (cardEl) {
                    const rect = cardEl.getBoundingClientRect();
                    const dpr = window.devicePixelRatio || 1;
                    const cx = wp.x + Math.floor(rect.left * dpr);
                    const cy = wp.y + Math.floor(rect.top * dpr);
                    const cw = Math.ceil(rect.width * dpr);
                    const ch = Math.ceil(rect.height * dpr);
                    inside =
                        pos.x >= cx && pos.x < cx + cw &&
                            pos.y >= cy && pos.y < cy + ch;
                }
                if (!inside) {
                    previewRefRef.current = pos;
                }
                // First-tick fallback: if the user just clicked "Edit" their cursor
                // is on the overlay itself, so `pos` is over our own UI and the
                // boxes would render behind the settings panel — invisible. Use
                // the primary monitor's center as a discoverable initial location
                // until the user moves the cursor to the game.
                let ref = previewRefRef.current;
                if (!ref) {
                    if (inside) {
                        try {
                            const mon = await primaryMonitor();
                            if (mon) {
                                ref = {
                                    x: Math.floor(mon.size.width / 2),
                                    y: Math.floor(mon.size.height / 2),
                                };
                            }
                        }
                        catch { }
                    }
                    ref = ref ?? pos;
                }
                if (cancelled)
                    return;
                await invoke("show_preview_rect", {
                    label: "preview-anchor",
                    x: ref.x - Math.floor(ANCHOR_SIZE / 2),
                    y: ref.y - Math.floor(ANCHOR_SIZE / 2),
                    width: ANCHOR_SIZE,
                    height: ANCHOR_SIZE,
                });
                if (cancelled)
                    return;
                await invoke("show_preview_rect", {
                    label: "preview-primary",
                    x: ref.x + region.offsetX,
                    y: ref.y + region.offsetY,
                    width: region.width,
                    height: region.height,
                });
                if (cancelled)
                    return;
                await invoke("show_preview_rect", {
                    label: "preview-ground",
                    x: ref.x + region.groundOffsetX,
                    y: ref.y + region.groundOffsetY,
                    width: region.groundWidth,
                    height: region.groundHeight,
                });
            }
            catch { }
        };
        tick();
        const id = window.setInterval(tick, 100);
        return () => {
            cancelled = true;
            window.clearInterval(id);
            invoke("hide_preview_rect", { label: "preview-primary" }).catch(() => { });
            invoke("hide_preview_rect", { label: "preview-ground" }).catch(() => { });
            invoke("hide_preview_rect", { label: "preview-anchor" }).catch(() => { });
        };
    }, [
        showSettings,
        captureModalOpen,
        previewAnchorMode,
        cardVisible,
        region.offsetX,
        region.offsetY,
        region.width,
        region.height,
        region.groundOffsetX,
        region.groundOffsetY,
        region.groundWidth,
        region.groundHeight,
    ]);
    const cardRef = viewRef(null);
    // Window-height ceiling for the card's current on-screen position, and a
    // handle to the resize-recompute fn so the move listener can refresh it when
    // the window is dragged (see the window-resize effect + id20 fix).
    const maxWinHRef = viewRef(screenMaxH());
    const applyRef = viewRef(null);
    // 11-07 창 높이 맞춤 함수(apply) 자체 — 설정 패널 쪽도 같은 규칙(3px 여유·실제 픽셀 올림)을 쓰게. 따로 setSize 하면 두 경로가 732/733/916px 로 싸웠다
    const applySizeRef = viewRef(null);
    // 11-09 창을 옮기는 중·배율이 바뀌는 중(마지막 이벤트 뒤 0.2초까지)엔 창 크기를 맞추지 않는다 — 아래 move/배율 감시가 켜고 끈다
    const windowSettlingRef = viewRef(false);
    // 11-09 배율이 다른 두 모니터에 걸친 창: 폭 800(논리)을 맞추면 덮는 넓이가 뒤집혀 배율이 또 바뀌는 무한 왕복 → 감지하면 멈춤(옮기면 풀림)
    const dprFlipsRef = viewRef([]);
    const lastDprRef = viewRef(window.devicePixelRatio || 1);
    const dprHoldRef = viewRef(null);
    // Mirrors showSettings into a ref so scheduleHide can check the latest
    // value without re-creating the callback on every render. While settings
    // is open the user is actively interacting with controls (sliders,
    // toggles) and auto-hide would yank the panel + capture-region preview
    // boxes out from under them.
    const settingsOpenRef = viewRef(false);
    // Tracks whether the cursor is currently inside the card rect, so we
    // can decide whether to schedule auto-hide when settings closes. If
    // the cursor is still on the card, the existing mouseleave handler
    // will take over the moment it leaves; scheduling here would only
    // wrongly hide while the user is still hovering.
    const mouseOverCardRef = viewRef(false);
    const [hoverDodge, setHoverDodge] = viewState(() => {
        try {
            return localStorage.getItem(HOVER_DODGE_KEY) === "1";
        }
        catch {
            return false;
        }
    });
    const hoverDodgeRef = viewRef(hoverDodge);
    hoverDodgeRef.current = hoverDodge;
    viewEffect(() => {
        try {
            localStorage.setItem(HOVER_DODGE_KEY, hoverDodge ? "1" : "0");
        }
        catch { }
    }, [hoverDodge]);
    const [hoverDodgeMod, setHoverDodgeMod] = viewState(() => {
        try {
            const v = localStorage.getItem(HOVER_DODGE_MOD_KEY) || "ctrl";
            return v in DODGE_MOD_BIT ? v : "ctrl";
        }
        catch {
            return "ctrl";
        }
    });
    const hoverDodgeModRef = viewRef(hoverDodgeMod);
    hoverDodgeModRef.current = hoverDodgeMod;
    viewEffect(() => {
        try {
            localStorage.setItem(HOVER_DODGE_MOD_KEY, hoverDodgeMod);
        }
        catch { }
    }, [hoverDodgeMod]);
    const modsRef = viewRef(0); // 마지막 커서 폴링 때 누르고 있던 수정 키(Ctrl 1 · Shift 2 · Alt 4)
    const [dodging, setDodging] = viewState(false);
    const dodgingRef = viewRef(false);
    const fgKindRef = viewRef(""); // 앞 창 종류(game·overlay·other·none) — 진단 기록용 0.7초 폴링이 채운다
    const holdRef = viewRef(HOLD_START); // 카드 위에서 누른 채 끄는 중인가(cursorHold.js)
    // 커서가 지금 카드(지도 나란히 패널 포함) 위인가 — 물리 px 로 비교. 클릭 투과 폴링과 숨김 직전 확인이 같이 쓴다.
    // CSS→물리 변환은 창의 scaleFactor(카드가 실제로 있는 모니터 배율)로 한다 — devicePixelRatio 는 모니터를 옮기면
    // 늦게 바뀌거나 주 모니터 값을 돌려줘 카드 위 커서를 '밖'으로 읽었다(id20). EDGE_PAD 는 125% 같은 분수 배율에서
    // 테두리에 걸친 커서가 안/밖을 오가지 않게 하는 여유. 카드가 없거나 크기가 0 이면 false.
    // 11-08: 클릭 투과 폴링(40ms)용 창 위치·배율 캐시 — 매 틱 IPC 2번을 줄인다. 창이 움직이거나 배율이 바뀌면 비워서 바로 새로 읽고,
    // 그 밖엔 1초마다 새로. 숨김 직전 확인(armHide)은 캐시를 안 쓴다.
    const winGeomRef = viewRef(null);
    const cursorOverCard = async (cached = false) => {
        const cardEl = cardRef.current;
        if (!cardEl)
            return false;
        const rect = cardEl.getBoundingClientRect();
        if (!(rect.width > 0 && rect.height > 0))
            return false;
        const paneRect = paneRef.current?.getBoundingClientRect() ?? null; // 지도 나란히 패널도 클릭을 받아야 한다
        const g = winGeomRef.current;
        let winPos;
        let winScale;
        if (cached && g && performance.now() - g.at < 1000) {
            winPos = g;
            winScale = g.sf;
        }
        else {
            const win = getCurrentWindow();
            const [p, sc, physical] = await Promise.all([win.outerPosition(), win.scaleFactor(), win.innerSize()]);
            winPos = p;
            winScale = cssPixelScale(physical.width, window.innerWidth, sc);
            winGeomRef.current = { x: p.x, y: p.y, sf: winScale, at: performance.now() };
        }
        const cursor = await invoke("get_cursor_position");
        modsRef.current = cursor.mods ?? 0;
        const dpr = winScale || window.devicePixelRatio || 1;
        const EDGE_PAD = 6;
        const hit = (r) => cursor.x >= winPos.x + Math.floor(r.left * dpr) - EDGE_PAD &&
            cursor.x < winPos.x + Math.ceil((r.left + r.width) * dpr) + EDGE_PAD &&
            cursor.y >= winPos.y + Math.floor(r.top * dpr) - EDGE_PAD &&
            cursor.y < winPos.y + Math.ceil((r.top + r.height) * dpr) + EDGE_PAD;
        const over = hit(rect) || (!!paneRect && paneRect.width > 0 && hit(paneRect));
        // 카드 위에서 누른 채 끄는 중이면 판정이 잠깐 '밖'으로 흔들려도 카드 위로 본다(11-05 모니터 넘겨 끌 때 창이 사라지던 것)
        holdRef.current = holdStep(holdRef.current, over, !!cursor.left);
        return holdRef.current.over;
    };
    viewEffect(() => {
        const wasOpen = settingsOpenRef.current;
        settingsOpenRef.current = showSettings;
        if (showSettings) {
            cancelHideTimer();
        }
        else if (wasOpen && !mouseOverCardRef.current) {
            // Settings just closed AND the cursor isn't hovering the card —
            // restart the auto-hide timer so the card eventually fades.
            // Otherwise it would stay visible forever after a settings close
            // until the user moves the mouse over and off the card.
            scheduleHide();
        }
    }, [showSettings]);
    const cancelHideTimer = () => {
        if (hideTimerRef.current !== null) {
            clearTimeout(hideTimerRef.current);
            hideTimerRef.current = null;
        }
    };
    // Master auto-hide switch, mirrored into a ref for the stable callbacks.
    // Turning it off mid-countdown also cancels the pending timer.
    const autoHideRef = viewRef(region.autoHide);
    viewEffect(() => {
        autoHideRef.current = region.autoHide;
        if (!region.autoHide)
            cancelHideTimer();
    }, [region.autoHide]);
    const scheduleHide = () => {
        cancelHideTimer();
        // Auto-hide disabled: the card stays until hidden explicitly. (작은 지도로 돌아가기는 자동 숨김이 꺼져 있어도 같은 시간 뒤에)
        if (!autoHideRef.current && !miniReturnRef.current)
            return;
        // 지도 나란히 모드 = 모니터 하나를 통째로 쓰는 상태라 숨기지 않는다
        if (wideModeRef.current)
            return;
        if (pipActiveRef.current)
            return; // 미니맵(작은 지도)은 계속 떠 있어야 한다
        // Don't auto-hide while settings is open — the user is mid-interaction.
        if (settingsOpenRef.current || referenceOpenRef.current)
            return;
        if (tourStepRef.current !== null)
            return; // 11-08 둘러보기를 읽는 중(처음 사용자) — 카드가 사라지면 안 된다
        // Cursor parked on the card keeps it alive. Without this, any
        // scheduleHide fired while the user is ALREADY hovering (lookup
        // finally, tray-show, hotkey-recording end) starts a countdown that
        // nothing cancels — the poll/DOM enter handlers only cancel on an
        // enter *transition*, which already happened — so the card vanished
        // under the cursor. mouseleave/the poll restart the countdown when
        // the cursor actually leaves.
        if (mouseOverCardRef.current)
            return;
        // Don't start the countdown while a lookup is still in flight — the
        // result would land on an already-hidden card (the lookup's own finally
        // schedules the hide once it completes).
        if (rustUi().lookup_in_flight())
            return;
        armHide(Math.max(1, hideDelayRef.current) * 1000);
    };
    scheduleHideRef.current = scheduleHide;
    // 숨김 타이머. 숨기기 **직전에 커서를 직접 다시 본다** — 커서가 카드(·나란히 패널) 위면 숨기지 않고 같은 간격으로
    // 다시 잰다. 2026-11-04 제보 'Shift+F2 로 숨겼다 띄운 뒤 마우스를 올리면 카드가 사라짐': 실제 앱에서 토글로 띄울 때
    // 걸린 타이머를 커서 폴링이 끝내 취소하지 못하고 커서 아래에서 카드가 사라지는 것을 재현했다(폴링의 진입 판정이
    // 놓친 정확한 경로는 못 박지 못함). 어느 경로로 타이머가 남든 '커서 아래에서 사라짐'은 여기서 막는다.
    const armHide = (ms) => {
        const handle = window.setTimeout(async () => {
            let on = false;
            try {
                on = await cursorOverCard();
            }
            catch { }
            if (hideTimerRef.current !== handle)
                return; // 그 사이 취소되거나 새 타이머로 바뀜
            if ((!autoHideRef.current && !miniReturnRef.current) || wideModeRef.current || settingsOpenRef.current || rustUi().lookup_in_flight() || tourStepRef.current !== null) {
                hideTimerRef.current = null; // 그 사이 숨기면 안 되는 상태가 됨 — 각자 끝날 때 다시 건다
                return;
            }
            if (on) {
                armHide(ms); // 커서가 카드 위 — 떠난 뒤에 숨긴다
                return;
            }
            hideTimerRef.current = null;
            if (miniReturnRef.current && radarMiniRef.current) {
                diag("mini:return");
                // 시세 카드를 다 봄 → 숨기는 대신 작은 지도로(원래 자리에서 따로 둔 지도 자리로 창이 옮겨 간다)
                miniReturnRef.current = false;
                setRadarActive(true);
                void loadRadar();
                return;
            }
            diag("hide:timer");
            setCardVisible(false);
        }, ms);
        hideTimerRef.current = handle;
    };
    const showCard = () => {
        cancelHideTimer();
        setCardVisible(true);
    };
    // ── 지도 ───────────────────────────────────────────────────────────
    const radarUrl = (full) => rustUi().radar_url(ENGINE_API, region.lang, region.gameMode, getGameLang(region), gameKeyOAtRef.current, full, radarMapRef.current, radarStoryRef.current);
    // 스크린샷 폴더 설정(사이드카에 저장) — 설정 패널을 열 때 읽고, 선택/초기화 때 보낸다
    const loadRadarFolder = async () => {
        try {
            const wasm = await loadWebUi();
            setRadarFolder(await wasm.request_map_folder(ENGINE_API, { kind: "load" }));
        }
        catch { }
    };
    const setRadarFolderPath = async (path) => {
        setRadarFolderMsg("");
        try {
            const wasm = await loadWebUi();
            setRadarFolder(await wasm.request_map_folder(ENGINE_API, { kind: "set_path", path }));
            rustUi().radar_reset_shot();
            log(`radar: folder set to "${path || "(auto)"}"`);
        }
        catch (e) {
            const detail = e && typeof e === "object" && "detail" in e && typeof e.detail === "string" ? e.detail : "";
            setRadarFolderMsg(t.radarFolderInvalid + (detail ? ` (${detail})` : ""));
            log(`radar: folder set failed ${detail || String(e)}`);
        }
    };
    const setRadarPrune = async (keep) => {
        try {
            const wasm = await loadWebUi();
            const { prune_keep } = await wasm.request_map_folder(ENGINE_API, { kind: "set_prune", keep });
            setRadarFolder((folder) => folder ? { ...folder, prune_keep } : folder);
            log(`radar: prune keep = ${prune_keep ?? "off"}`);
        }
        catch (e) {
            log(`radar: prune set failed ${e instanceof Error ? e.message : String(e)}`);
        }
    };
    const toggleAutoShot = async () => {
        try {
            const wasm = await loadWebUi();
            setAutoShot(await wasm.request_auto_shot(ENGINE_API, { kind: "toggle" }));
        }
        catch { }
    };
    const saveScreenshotKeys = async (key, manualKey) => {
        setScreenshotKeysSaving(true);
        setScreenshotKeysFailed(false);
        try {
            const wasm = await loadWebUi();
            setAutoShot(await wasm.request_auto_shot(ENGINE_API, { kind: "set_keys", key, manual_key: manualKey }));
        }
        catch (e) {
            setScreenshotKeysFailed(true);
            log(`radar: failed to save screenshot keys: ${String(e)}`);
        }
        finally {
            setScreenshotKeysSaving(false);
        }
    };
    const pickRadarFolder = async () => {
        try {
            const picked = await openFolderDialog({ directory: true, multiple: false, defaultPath: radarFolder?.folder ?? undefined, title: t.radarFolderPick });
            if (typeof picked === "string" && picked)
                await setRadarFolderPath(picked);
        }
        catch (e) {
            log(`radar: folder dialog failed ${e instanceof Error ? e.message : String(e)}`);
        }
    };
    const handleMapSettings = (action) => {
        switch (action.kind) {
            case "side":
                setWideMapSide(action.value);
                currentWebUi()?.save_wide_side(action.value);
                return;
            case "pick_folder": return pickRadarFolder();
            case "auto_folder": return setRadarFolderPath("");
            case "open_folder":
                return loadWebUi().then((wasm) => wasm.request_map_folder(ENGINE_API, { kind: "open" }))
                    .catch((e) => log(`radar: open folder failed ${String(e)}`));
            case "prune": return setRadarPrune(action.keep);
            case "check": {
                const { setting, enabled } = action;
                if (setting === "wide")
                    return toggleWide();
                currentWebUi()?.save_map_preference(setting, enabled);
                switch (setting) {
                    case "mini_snap":
                        setMiniSnap(enabled);
                        break;
                    case "mini_auto_hide":
                        setMiniAutoHide(enabled);
                        if (!enabled) {
                            miniAutoHiddenRef.current = false;
                            companionAutoShow("setting off");
                        }
                        break;
                    case "mini_with_wide":
                        setMiniWithWide(enabled);
                        break;
                    case "radar_enabled":
                        setRadarEnabled(enabled);
                        if (!enabled)
                            rustUi().radar_reset_shot();
                        break;
                }
                break;
            }
        }
    };
    viewEffect(() => {
        if (showSettings)
            void loadRadarFolder();
    }, [showSettings]);
    viewEffect(() => {
        if (!showSettings)
            return;
        const controller = new AbortController();
        setScreenshotKeysFailed(false);
        void (async () => {
            try {
                const wasm = await loadWebUi();
                if (!controller.signal.aborted) {
                    const status = await wasm.request_auto_shot(ENGINE_API, { kind: "load" }, controller.signal);
                    if (!controller.signal.aborted)
                        setAutoShot(status);
                }
            }
            catch {
                if (!controller.signal.aborted)
                    setScreenshotKeysFailed(true);
            }
        })();
        return () => controller.abort();
    }, [showSettings]);
    // 11-23 손으로 '진행 중' 표시가 바뀌면 엔진에 넘긴 뒤 지도를 다시 받아 바로 보이게.
    // 리스너는 한 번만 거는데 loadRadar 는 그때의 언어·게임 모드를 붙잡으므로 ref 로 최신 것을 부른다(점검: 설정을 바꾼 뒤 표시하면 옛 언어·모드로 덮었다)
    const loadRadarRef = viewRef(async () => { });
    const radarRequest = viewRef({ busy: false, again: false, retryAt: 0 });
    viewEffect(() => onManualStartedChange(() => {
        void syncManualStarted().then(() => void loadRadarRef.current());
    }), []);
    const loadRadar = async () => {
        const request = radarRequest.current;
        if (request.busy) {
            request.again = true;
            return;
        }
        request.busy = true;
        setRadarLoading(true);
        try {
            let data = await rustUi().load_radar(radarUrl(true));
            // 11-17 게임 폴더·로그를 못 읽는 PC(통계: 설치의 3.7%)는 맵을 로그로 알 수 없어 직접 골라야 하는데, 새 스크린샷마다
            // 수동 선택을 풀어 버려 찍을 때마다 다시 골라야 했다 → 풀고 받았는데 맵이 없으면 방금 풀었던 맵으로 한 번 다시 받는다.
            // 로그로 맵이 잡히는 PC 는 예전 그대로(새 스크린샷 = 로그 맵).
            if (data && !radarMapRef.current && radarManualFallbackRef.current) {
                if (data.map)
                    radarManualFallbackRef.current = null;
                else {
                    radarMapRef.current = radarManualFallbackRef.current;
                    data = await rustUi().load_radar(radarUrl(true)).catch(() => data);
                }
            }
            if (data && !request.again) {
                setSessionQuestMode(data.quest_mode_source === "log" ? data.quest_mode : null);
                setRadarData(data);
            }
        }
        catch (e) {
            request.retryAt = Date.now() + 5000;
            log(`radar: load failed ${e instanceof Error ? e.message : String(e)}`);
        }
        finally {
            request.busy = false;
            setRadarLoading(false);
            if (request.again) {
                request.again = false;
                void loadRadarRef.current();
            }
        }
    };
    loadRadarRef.current = loadRadar;
    // 카드 위에 지도를 띄운다 — F2 카드와 같은 방식(포커스 안 뺏기, 자동 숨김)
    // report=false: 같은 키 + 못 읽음으로 여는 경우 — 그 누름의 스크린샷이 감지될 때 rsh 가 한 번 따로 집계되므로 중복 보고하지 않는다
    // 11-19 스크린샷으로 지도가 뜬 횟수는 이벤트(radar_shot, 30일 이벤트 행의 약 24%) 대신 하루 요약 rsh 로 — Neon 저장 한도
    const openRadar = async (fromScreenshot, report = true) => {
        try {
            const win = getCurrentWindow();
            if (!(await win.isVisible()))
                await invoke("show_overlay_passive");
        }
        catch { }
        showCard();
        setShowSettings(false);
        setHistoryVisible(false);
        setRadarActive(true);
        if (report) {
            if (fromScreenshot)
                dailyAdd("rsh");
            else
                reportEvent("radar_open");
        }
        await loadRadar();
        if (fromScreenshot)
            scheduleHide();
    };
    // F2 리스너는 한 번만 등록되는 클로저라, 같은 키 + 못 읽음일 때 지도를 여는 건 최신 openRadar 를 ref 로 부른다
    const openRadarRef = viewRef(openRadar);
    openRadarRef.current = openRadar;
    // 둘러보기 단계 바뀜 → 그 단계에 필요한 화면(지도·나란히)을 열고, 짚을 요소를 찾아 반짝임(늦게 그려지면 3초까지 다시)
    viewEffect(() => {
        const clear = () => document.querySelectorAll(".tour-hl").forEach((el) => el.classList.remove("tour-hl"));
        clear();
        const st = tourStep !== null ? TOUR[tourStep] : null;
        const opened = tourOpenedRef.current;
        if (st?.open !== "wide" && opened.wide) {
            opened.wide = false;
            if (wideModeRef.current)
                setWideMode(false); // 11-09 검토: 둘러보기가 연 것은 저장(WIDE_KEY)하지 않는다 — 중간에 끄면 다음 실행이 나란히로 시작하던 것
        }
        if (st?.open !== "map" && opened.map) {
            opened.map = false;
            setRadarActive(false);
        }
        if (!st || showSettings)
            return clear;
        if (st.open === "wide" && !wideModeRef.current) {
            opened.wide = true;
            setWideMode(true); // 저장 없이(위 참고)
        }
        if (st.open === "map" && !radarActiveRef.current) {
            opened.map = true;
            void openRadar(false, false);
        }
        if (!st.sel)
            return clear;
        let tries = 0;
        let timer = 0;
        const find = () => {
            // 지도에 아직 데이터가 없으면(스크린샷 전) 칩·도구가 안 그려진다 → 3초 뒤엔 지도 머리라도 짚는다
            let el = null;
            for (const one of st.sel.split("||")) {
                el = document.querySelector(one);
                if (el)
                    break;
            }
            el = el ?? (tries >= 14 && st.open === "map" ? document.querySelector(".radar-head") : null);
            if (el) {
                el.classList.add("tour-hl");
                try {
                    el.scrollIntoView({ block: "nearest" });
                }
                catch { }
            }
            else if (++tries < 15)
                timer = window.setTimeout(find, 200);
        };
        find();
        return () => {
            window.clearTimeout(timer);
            clear();
        };
    }, [tourStep, showSettings]);
    // ── PiP 창: 켜면 지금 위치를 기억하고 창을 미니맵 크기로 줄여 화면 오른쪽(또는 끌어 둔 자리)에, 끄면 원래 위치·내용 크기로 ──
    viewEffect(() => {
        const win = getCurrentWindow();
        let dead = false;
        (async () => {
            try {
                if (pipActive) {
                    const entering = !pipPrevRef.current;
                    const [pos, size, sf] = await Promise.all([win.outerPosition(), win.outerSize(), win.scaleFactor()]);
                    if (dead)
                        return;
                    if (entering)
                        pipPrevRef.current = { x: pos.x, y: pos.y };
                    const wpx = Math.round(miniSize * sf);
                    pipMoveArmedAtRef.current = Date.now() + 800;
                    await win.setSize(new LogicalSize(miniSize, miniSize));
                    let target = null;
                    if (entering) {
                        // 끌어 둔 자리가 지금 연결된 모니터 안이면 거기, 아니면 지금 모니터 오른쪽 위쪽
                        try {
                            const r = JSON.parse(localStorage.getItem(RADAR_PIP_POS_KEY) || "null");
                            const mons = await availableMonitors();
                            if (r && Number.isFinite(r.x) && Number.isFinite(r.y) && mons.some((m) => r.x >= m.position.x && r.x < m.position.x + m.size.width && r.y >= m.position.y && r.y < m.position.y + m.size.height))
                                target = r;
                        }
                        catch { }
                        if (!target) {
                            const mon = await currentMonitor();
                            if (mon)
                                target = { x: mon.position.x + mon.size.width - wpx - Math.round(16 * sf), y: mon.position.y + Math.round(mon.size.height * 0.12) };
                        }
                    }
                    else {
                        target = { x: pos.x + size.width - wpx, y: pos.y }; // 크기만 바뀜 — 오른쪽 끝을 그대로
                    }
                    if (dead)
                        return;
                    if (target)
                        await win.setPosition(new PhysicalPosition(target.x, target.y));
                    log(`pip: ${entering ? "on" : "resize"} ${miniSize}px @ ${target?.x},${target?.y}`);
                }
                else if (pipPrevRef.current) {
                    const p = pipPrevRef.current;
                    pipPrevRef.current = null;
                    pipMoveArmedAtRef.current = Date.now() + 800;
                    dprHoldRef.current = null; // 배율 왕복 멈춤이 남아 있으면 내용 크기로 못 돌아간다
                    dprFlipsRef.current = [];
                    const monitors = await availableMonitors();
                    const inside = monitors.some((m) => p.x >= m.position.x && p.x < m.position.x + m.size.width && p.y >= m.position.y && p.y < m.position.y + m.size.height);
                    const back = inside ? p : (await primaryMonitor())?.position ?? p;
                    if (dead) return;
                    await win.setPosition(new PhysicalPosition(back.x, back.y));
                    await applyRef.current?.();
                    log("pip: off");
                }
            }
            catch (e) {
                log(`pip: failed ${e instanceof Error ? e.message : String(e)}`);
            }
        })();
        return () => {
            dead = true;
        };
    }, [pipActive, miniSize]);
    // 나란히 보기와 함께 띄우는 미니맵 창 — 켜지면 저장한 미니맵 자리(없으면 나란히 창이 없는 모니터 오른쪽 위)에 포커스 없이 띄우고
    // 지도 데이터를 이벤트로 넘긴다(미니맵 창은 사이드카를 따로 부르지 않음). 꺼지면 숨김
    const detachedRadar = IS_MAIN_WINDOW && detachedMap && !wideMode && radarActive && radarEnabled;
    const cardRadar = radarActive && !detachedRadar;
    const companionOn = IS_MAIN_WINDOW && radarEnabled && (detachedRadar || wideMode && miniWithWide);
    const peekActionRef = viewRef(() => {});
    peekActionRef.current = (event) => setPeek((previous) => peekStep(previous, event, peekMode, (pipActive && cardVisible) || companionOn, Date.now()));
    viewEffect(() => {
        if (!IS_MAIN_WINDOW) return;
        const un = listen("mini-peek", (e) => peekActionRef.current(e.payload));
        return () => { un.then((stop) => stop()); };
    }, []);
    viewEffect(() => {
        localStorage.setItem("tarkov.radar.peekKey", peekKey);
        localStorage.setItem("tarkov.radar.peekMode", peekMode);
        peekActionRef.current("reset");
        invoke("set_peek_key", { accelerator: recordingTarget == null ? peekKey : "" }).then(() => setPeekFailed(false)).catch(() => setPeekFailed(true));
    }, [peekKey, peekMode, recordingTarget]);
    viewEffect(() => {
        if (!peek.hidden || peekMode !== "hold") return;
        const timer = window.setInterval(() => peekActionRef.current("tick"), 500);
        return () => window.clearInterval(timer);
    }, [peek.hidden, peekMode]);
    viewEffect(() => {
        if (showSettings || !cardVisible) peekActionRef.current("reset");
    }, [showSettings, cardVisible]);
    viewEffect(() => {
        emitTo(MINI_LABEL, "mini-peek-state", peek.hidden).catch(() => {});
    }, [peek.hidden]);
    const registerMiniKey = async (key) => {
        const mouse = isMouseHotkey(key);
        try {
            await invoke(mouse ? "register_mini_hotkey" : "register_mini_mouse", mouse ? { accelerator: "" } : { button: "" });
            await invoke(mouse ? "register_mini_mouse" : "register_mini_hotkey", mouse ? { button: key } : { accelerator: key });
            setMiniHotkeyFailed(false);
        } catch { setMiniHotkeyFailed(true); }
    };
    viewEffect(() => {
        localStorage.setItem("tarkov.radar.miniHotkey", miniHotkey);
        if (recordingTarget == null) void registerMiniKey(miniHotkey);
    }, [miniHotkey, recordingTarget]);
    const miniKeyAction = viewRef(async () => {});
    const miniKeyAt = viewRef(0);
    miniKeyAction.current = async () => {
        if (Date.now() - miniKeyAt.current < 250) return;
        miniKeyAt.current = Date.now();
        peekActionRef.current("reset");
        if (wideMode) {
            const next = !miniWithWide || companionAutoHiddenRef.current;
            if (next && !radarEnabled) { setRadarEnabled(true); currentWebUi()?.save_map_preference("radar_enabled", true); }
            if (next && companionAutoHiddenRef.current) companionAutoShow("hotkey");
            setMiniWithWide(next);
            currentWebUi()?.save_map_preference("mini_with_wide", next);
        } else if (detachedRadar) {
            setRadarActive(false);
        } else if (pipActive && cardVisible) {
            miniReturnRef.current = false;
            setRadarActive(false);
            setCardVisible(false);
        } else {
            setRadarEnabled(true);
            currentWebUi()?.save_map_preference("radar_enabled", true);
            if (!radarMini) pickRadarMini(true);
            await openRadarRef.current(false, false);
        }
    };
    viewEffect(() => {
        if (!IS_MAIN_WINDOW) return;
        const un = listen("hotkey-mini", () => miniKeyAction.current().catch((error) => log(String(error))));
        return () => { un.then((stop) => stop()); };
    }, []);
    const companionOnRef = viewRef(companionOn);
    companionOnRef.current = companionOn;
    const companionMap = radarData?.map?.id ?? null;
    const mapMode = (radarData?.quest_mode ?? radarData?.setting_mode ?? region.gameMode);
    const mapModeRef = viewRef(mapMode);
    mapModeRef.current = mapMode;
    const companionQuests = viewMemo(() => companionOn && party.showQuests ? partyQuestsForMap(party.questShares, companionMap, mapMode) : undefined, [companionOn, party.showQuests, party.questShares, companionMap, mapMode]);
    const miniPayloadRef = viewRef(null);
    miniPayloadRef.current = { data: radarData, lang: region.lang, showScav: radarShowScav, snap: miniSnap && !detachedRadar, full: detachedRadar,
        fontSize: region.fontSize, opacity: region.opacity, bgOpacity: region.bgOpacity, partyQuests: companionQuests, friends: party.friends,
        keySpawnGroups, keyPins: displayedKeyPins, story: radarStory, textScale: mapTextScale, loading: radarLoading, peek: peek.hidden && !detachedRadar };
    const sendMini = () => {
        if (miniPayloadRef.current)
            emitTo(MINI_LABEL, "mini-data", miniPayloadRef.current).catch(() => { });
    };
    const companionAutoShow = (why) => {
        if (!companionAutoHiddenRef.current)
            return;
        companionAutoHiddenRef.current = false;
        if (!companionOnRef.current)
            return;
        log(`mini window: auto-show (${why})`);
        dailyAdd("mcs"); // 하루 요약: 다음 레이드에 그 미니맵 창을 다시 띄움
        invoke("show_overlay_passive", { label: MINI_LABEL }).then(sendMini).catch(() => { });
    };
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        companionAutoHiddenRef.current = false; // 켜고 끌 때(설정·나란히 전환)는 처음부터
        if (!companionOn) {
            invoke("hide_preview_rect", { label: MINI_LABEL }).catch(() => { });
            TauriWindow.getByLabel(MINI_LABEL).then((win) => {
                if (!companionOnRef.current) return win?.hide();
            }).catch(() => { });
            return;
        }
        let dead = false;
        (async () => {
            try {
                await invoke("prepare_minimap");
                const mw = await TauriWindow.getByLabel(MINI_LABEL);
                if (!mw || dead)
                    return;
                const mons = await availableMonitors();
                const saved = detachedRadar ? detachedMapBounds(mons) : null;
                let target = saved;
                try {
                    const r = JSON.parse(localStorage.getItem(RADAR_PIP_POS_KEY) || "null");
                    if (!detachedRadar && r && Number.isFinite(r.x) && Number.isFinite(r.y) && mons.some((m) => r.x >= m.position.x && r.x < m.position.x + m.size.width && r.y >= m.position.y && r.y < m.position.y + m.size.height))
                        target = r;
                }
                catch { }
                if (!target) {
                    const [me, pm] = await Promise.all([currentMonitor(), primaryMonitor()]);
                    const other = (m) => !!m && (!me || m.name !== me.name);
                    const mon = (other(pm) ? pm : mons.find(other)) ?? pm ?? me;
                    if (mon) {
                        const sf = mon.scaleFactor;
                        const area = mon.workArea ?? mon;
                        const width = Math.min(area.size.width, Math.round((detachedRadar ? 760 : loadMiniSize()) * sf));
                        const height = Math.min(area.size.height, Math.round((detachedRadar ? 720 : loadMiniSize()) * sf));
                        target = { x: Math.max(area.position.x, area.position.x + area.size.width - width - Math.round(16 * sf)),
                            y: area.position.y + Math.min(area.size.height - height, Math.round(area.size.height * 0.12)), w: width, h: height };
                    }
                }
                if (dead)
                    return;
                if (target)
                    await mw.setPosition(new PhysicalPosition(target.x, target.y));
                if (detachedRadar && target?.w && target?.h) {
                    await mw.setResizable(true);
                    await mw.setSize(new PhysicalSize(target.w, target.h));
                }
                await invoke("show_overlay_passive", { label: MINI_LABEL });
                sendMini();
                dailyAdd("mww"); // 11-12 통계: 나란히 보기와 함께 미니맵을 띄운 횟수
                log(`mini window: on @ ${target?.x},${target?.y}`);
            }
            catch (e) {
                log(`mini window: failed ${e instanceof Error ? e.message : String(e)}`);
            }
        })();
        // 트레이로 숨겼다(미니맵 창도 같이 숨음) 다시 띄우는 길이 여럿(트레이 메뉴·아이콘·F2) — 켜져 있는 동안 1.5초마다
        // '본 창은 보이는데 미니맵 창은 숨음'이면 그 자리에 다시 띄운다(11-12 QA: 트레이에서 돌아오면 미니맵이 안 돌아오던 것)
        const watch = window.setInterval(async () => {
            try {
                const mw = await TauriWindow.getByLabel(MINI_LABEL);
                if (!mw || dead || companionAutoHiddenRef.current)
                    return;
                const [mainVis, miniVis] = await Promise.all([getCurrentWindow().isVisible(), mw.isVisible()]);
                if (dead || !mainVis || miniVis || companionAutoHiddenRef.current)
                    return;
                await invoke("show_overlay_passive", { label: MINI_LABEL });
                sendMini();
                log("mini window: shown again (main visible)");
            }
            catch { }
        }, 1500);
        return () => {
            dead = true;
            window.clearInterval(watch);
        };
    }, [companionOn, detachedRadar]);
    viewEffect(() => {
        if (companionOn)
            sendMini();
    }, [companionOn, detachedRadar, radarData, region.lang, radarShowScav, miniSnap, region.fontSize, region.opacity, region.bgOpacity,
        companionQuests, party.friends, JSON.stringify(keySpawnGroups), JSON.stringify(displayedKeyPins), radarStory, mapTextScale, radarLoading, peek.hidden]);
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        const ready = listen("mini-ready", () => {
            if (companionOnRef.current)
                sendMini();
        });
        const close = listen("mini-close", () => {
            if (miniPayloadRef.current?.full) {
                setRadarActive(false);
                return;
            }
            dailyAdd("mwx"); // 11-12 통계: 미니맵 창의 ✕ 로 끔
            setMiniWithWide(false);
            currentWebUi()?.save_map_preference("mini_with_wide", false);
        });
        const pickMap = listen("mini-pick-map", (e) => {
            const map = e.payload;
            if (map != null && (typeof map !== "string" || !/^[a-z0-9-]+$/.test(map))) return;
            setReferenceMap(null);
            radarMapRef.current = map || null;
            void loadRadarRef.current();
        });
        const scav = listen("mini-scav", (event) => {
            if (typeof event.payload === "boolean") {
                setRadarShowScav(event.payload);
                localStorage.setItem(RADAR_SCAV_KEY, String(event.payload));
            }
        });
        const story = listen("mini-story", ({ payload }) => {
            if (typeof payload === "string" && (payload === "" || payload === "auto" || payload === "all" ||
                miniPayloadRef.current?.data?.story_chapters?.some((chapter) => chapter.id === payload))) pickRadarStory(payload);
        });
        const unpin = listen("mini-unpin-key", ({ payload }) => {
            if (typeof payload !== "string") return;
            setKeyPins((pins) => {
                const next = pins.filter((pin) => pin.id !== payload);
                if (next.length === pins.length) return pins;
                localStorage.setItem("tarkov.keySpawns.pinned", JSON.stringify(next));
                return next;
            });
        });
        const scale = listen("mini-text-scale", ({ payload }) => {
            if (Number.isFinite(payload) && payload >= 80 && payload <= 200) pickMapTextScale(payload);
        });
        const snapped = listen("mini-snapped", () => dailyAdd("msn")); // 미니맵 창이 모서리에 붙음(본 창 미니맵과 같은 키)
        // 11-20 미니맵 창(RadarMap 의 stat 등)이 센 하루 요약 — 본 창의 dailyAcc 에 더한다
        const dadd = listen("daily-add", (e) => {
            const k = e.payload?.k;
            const n = e.payload?.n ?? 1;
            if (typeof k === "string" && /^[a-z0-9:_]{1,24}$/.test(k) && Number.isFinite(n) && n > 0 && n < 1e7)
                dailyAdd(k, n);
        });
        return () => {
            ready.then((f) => f());
            close.then((f) => f());
            scav.then((f) => f());
            snapped.then((f) => f());
            pickMap.then((f) => f());
            story.then((f) => f());
            unpin.then((f) => f());
            scale.then((f) => f());
            dadd.then((f) => f());
        };
    }, []);
    // 지도 나란히 모드 — 켜면 지금 있는 모니터에 창을 꽉 채우고(위치는 저장), 끄면 저장한 위치·내용 크기로
    viewEffect(() => {
        const win = getCurrentWindow();
        let dead = false;
        const before = [window.innerWidth, window.innerHeight];
        // 창 크기가 실제로 바뀐 뒤(크기 변경 이벤트 — 안 오면 0.6초) 두 프레임 더 기다려 배치 계산이 끝나면 보인다
        const settle = async () => {
            await new Promise((resolve) => {
                let done = false;
                const fin = () => {
                    if (done)
                        return;
                    done = true;
                    window.clearTimeout(timer);
                    window.removeEventListener("resize", onResize);
                    resolve();
                };
                const onResize = () => {
                    if (window.innerWidth !== before[0] || window.innerHeight !== before[1])
                        fin();
                };
                const timer = window.setTimeout(fin, 600);
                window.addEventListener("resize", onResize);
                onResize();
            });
            await new Promise((r) => requestAnimationFrame(() => requestAnimationFrame(() => r())));
            if (!dead)
                setWideSettling(false);
        };
        (async () => {
            try {
                if (wideMode) {
                    showCard(); // 숨김 타이머가 걸려 있었어도 취소
                    setRadarActive(false); // 카드 안 지도가 열려 있었으면 닫는다 — 지도는 오른쪽 패널 몫, 왼쪽은 시세
                    // 고정(나란히) 상태에선 시세 카드가 비어 있지 않게 — 앱을 다시 켰거나 아직 조회 전이면 최근 검색 1건을 그대로 보여 준다
                    if (status === "idle" && history.length > 0) {
                        setResult(history[0].result);
                        setStatus("success");
                    }
                    const pos = await win.outerPosition();
                    if (dead)
                        return;
                    // 돌아갈 위치 = 이미 저장된 값 > 사용자가 쓰던 창 위치(POSITION_KEY, 앱 시작 직후엔 창이 아직 기본 자리라 outerPosition 은 틀림) > 지금 위치
                    let prevRaw = localStorage.getItem(WIDE_PREV_POS_KEY);
                    if (!prevRaw) {
                        prevRaw = localStorage.getItem(POSITION_KEY) || JSON.stringify({ x: pos.x, y: pos.y });
                        localStorage.setItem(WIDE_PREV_POS_KEY, prevRaw);
                    }
                    // 채울 모니터 = 그 위치가 들어 있는 모니터(두 번째 모니터에 두고 쓰던 사람은 그 모니터를 통째로)
                    let mon = null;
                    try {
                        const pt = JSON.parse(prevRaw);
                        const mons = await availableMonitors();
                        mon = mons.find((m) => pt.x >= m.position.x && pt.x < m.position.x + m.size.width && pt.y >= m.position.y && pt.y < m.position.y + m.size.height) ?? null;
                    }
                    catch { }
                    if (!mon)
                        mon = await currentMonitor() ?? await primaryMonitor();
                    if (dead)
                        return;
                    await invoke("set_overlay_wide_mode", { wide: true }).catch(() => { });
                    const saved = await savedWideRect();
                    if (dead)
                        return;
                    const fill = saved ?? (mon && { x: mon.position.x, y: mon.position.y, w: mon.size.width, h: mon.size.height });
                    if (fill)
                        await applyWideRect(fill);
                    void loadRadar();
                    await settle();
                }
                else {
                    const raw = localStorage.getItem(WIDE_PREV_POS_KEY);
                    localStorage.removeItem(WIDE_PREV_POS_KEY);
                    await invoke("set_overlay_wide_mode", { wide: false }).catch(() => { });
                    dprHoldRef.current = null; // 배율 왕복 멈춤이 남아 있으면 내용 크기로 못 돌아간다
                    dprFlipsRef.current = [];
                    applyRef.current?.(); // 내용 크기로 되돌린다
                    if (raw) {
                        const { x, y } = JSON.parse(raw);
                        if (Number.isFinite(x) && Number.isFinite(y))
                            await win.setPosition(new PhysicalPosition(x, y));
                    }
                    log("wide: off");
                    await settle();
                }
            }
            catch (e) {
                log(`wide: failed ${e instanceof Error ? e.message : String(e)}`);
                if (!dead)
                    setWideSettling(false);
            }
        })();
        return () => {
            dead = true;
        };
    }, [wideMode]);
    const wideGeometryUntilRef = viewRef(0);
    const applyWideRect = async (rect) => {
        const win = getCurrentWindow();
        wideGeometryUntilRef.current = Date.now() + 600;
        await win.setPosition(new PhysicalPosition(rect.x, rect.y));
        await win.setSize(new PhysicalSize(rect.w, rect.h));
        localStorage.setItem(WIDE_RECT_KEY, JSON.stringify(rect));
    };
    const savedWideRect = async () => {
        try {
            const r = JSON.parse(localStorage.getItem(WIDE_RECT_KEY) || "null");
            if (!r || ![r.x, r.y, r.w, r.h].every(Number.isFinite) || r.w < 200 || r.h < 150)
                return null;
            const mons = await availableMonitors();
            const areas = mons.map(({ position, size }) => ({ x: position.x, y: position.y, w: size.width, h: size.height }));
            return (await loadWebUi()).wide_monitor_rect(r, areas);
        }
        catch {
            return null;
        }
    };
    viewEffect(() => {
        if (!wideMode)
            return;
        const win = getCurrentWindow();
        let timer = 0;
        let dead = false;
        const fit = () => {
            if (dead || Date.now() < wideGeometryUntilRef.current)
                return;
            window.clearTimeout(timer);
            timer = window.setTimeout(async () => {
                if (dead || Date.now() < wideGeometryUntilRef.current)
                    return;
                try {
                    if (await win.isMinimized() || dead)
                        return;
                    const cursor = await invoke("get_cursor_position").catch(() => null);
                    if (cursor?.left) {
                        fit();
                        return;
                    }
                    const [mon, pos, size] = await Promise.all([
                        currentMonitor().then((monitor) => monitor ?? primaryMonitor()),
                        win.outerPosition(),
                        win.outerSize(),
                    ]);
                    if (!mon || dead)
                        return;
                    const { position: { x, y }, size: { width: w, height: h } } = mon;
                    if (pos.x !== x || pos.y !== y || size.width !== w || size.height !== h) {
                        if (await win.isMaximized().catch(() => false))
                            await invoke("unmaximize_keep_visible").catch(() => { });
                        if (!dead)
                            await applyWideRect({ x, y, w, h });
                    }
                }
                catch { }
            }, 400);
        };
        const unMoved = win.onMoved(fit);
        const unResized = win.onResized(fit);
        return () => {
            dead = true;
            window.clearTimeout(timer);
            unMoved.then((f) => f()).catch(() => { });
            unResized.then((f) => f()).catch(() => { });
        };
    }, [wideMode]);
    const resetWideRect = async () => {
        try {
            const mon = await currentMonitor() ?? await primaryMonitor();
            if (mon) {
                if (wideModeRef.current)
                    await applyWideRect({ x: mon.position.x, y: mon.position.y, w: mon.size.width, h: mon.size.height });
            }
        }
        catch { }
    };
    // 오른쪽 패널 높이 → 지도 높이(머리글·칩·맵 선택·안내 줄 몫을 뺀다)
    viewEffect(() => {
        const el = paneRef.current;
        if (!wideMode || !el)
            return;
        const read = () => {
            const p = window.innerHeight > window.innerWidth * 1.05;
            // 세로: 오른쪽 열(조작부+목록)이 지도 밑으로 — 11-05 조작부를 이 열로 옮겨 목록 몫이 줄어 0.28·360 → 0.33·520
            const side = p ? currentWebUi()?.portrait_side_height(window.innerHeight, sideWant ?? undefined, wideMapSide === "top" ? 300 : 0) ?? 0 : 0;
            setPortrait(p);
            setSideH(side);
            // 210 → 150(11-05): 맵 선택·고정·불투명도·파티 등 조작부를 오른쪽 열로 옮겨 지도 아래엔 칩·층 줄만 남았다.
            // 실측(2048×1152): 머리글+경고 1줄 65px + 칩·층 34px + 여백 ≈ 110px → 경고 줄 2개가 더 생겨도 넘치지 않게 150
            setPaneSize(Math.max(200, el.clientHeight - 150 - (p ? side + 12 : 0))); // 세로면 목록 몫(+간격)을 지도 높이에서 뺀다
        };
        const ro = new ResizeObserver(read);
        ro.observe(el);
        read();
        return () => ro.disconnect();
    }, [wideMode, sideWant, wideMapSide]);
    const toggleWide = () => {
        setWideSettling(true);
        setWideMode((v) => {
            try {
                localStorage.setItem(WIDE_KEY, v ? "0" : "1");
            }
            catch { }
            if (!v)
                dailyAdd("wide"); // 켠 횟수만
            return !v;
        });
    };
    // 새 스크린샷 감지: 0.4초마다 가벼운 확인(사이드카가 폴더 수정 시각이 같으면 다시 훑지 않음).
    // 11-07 피드백 #56 '스크린샷 → 지도 업데이트가 살짝 느림': 실측 가벼운 확인 0.015초·전체 지도 0.02~0.045초라 지연은 거의
    // 이 주기(1초 → 평균 0.5초 대기)였다 → 0.4초(평균 0.2초). 나머지는 게임이 PNG 를 쓰는 시간이라 앱이 줄일 수 없다.
    viewEffect(() => {
        if (!radarEnabled)
            return;
        const iv = window.setInterval(async () => {
            let polled = false;
            try {
                const poll = await rustUi().poll_radar(radarUrl(false) + "&light=true", () => radarDataRef.current);
                if (!poll) return;
                polled = true;
                const { data: d, events } = poll;
                setSessionQuestMode(d.quest_mode_source === "log" ? d.quest_mode : null);
                const modeChanged = radarDataRef.current && d.quest_mode && d.quest_mode !== radarDataRef.current.quest_mode;
                const needsInitialMap = wideModeRef.current && !radarDataRef.current;
                const request = radarRequest.current;
                if ((needsInitialMap || modeChanged) && !request.busy && Date.now() >= request.retryAt
                    && !events.newLoading && !events.newShot && !events.newExits)
                    void loadRadarRef.current();
                if (d.auto_shot !== undefined && !sameAutoShot(autoShotRef.current, d.auto_shot)) {
                    setAutoShot(d.auto_shot);
                }
                takeSiteCounts(d.site);
                // 지도 나란히 모드로 켜진 채 시작하면 사이드카가 뜨기 전에 첫 loadRadar 가 실패한다 → 응답이 오기 시작하면 한 번 받아 둔다
                // 11-08 사용자 '맵 로딩할 때 어떤 맵인지 알아서 미리': 게임은 로딩 화면 시작(레이드 1~2분 전)에 맵을 로그에 쓴다.
                // 마지막 스크린샷 뒤의 새 로딩이 보이면 그 맵 지도를 미리 받아 그려 두고 지도 데이터만 조용히 바꾼다(창은 안 띄움).
                // 첫 스크린샷 전엔 사이드카가 지난 레이드 스크린샷을 빼고 맵·탈출구·퀘스트 위치만 준다(pre_raid).
                if (events.newLoading) {
                    peekActionRef.current("reset");
                    radarMapRef.current = null; // 새 레이드 — 수동 선택은 풀고 로그 맵으로
                    setReferenceMap(null);
                    radarManualFallbackRef.current = null; // 로그로 맵이 잡히는 PC — 되돌릴 수동 맵 없음
                    log(`radar: map loading ${d.loading.map}`);
                    prefetchMap(d.loading.map, region.lang, d.quest_mode ?? region.gameMode);
                    dailyAdd("lp"); // 11-10 통계: 로딩 화면에서 맵을 미리 알아내 지도를 받아 둠(1.3.1 기능)
                    // 12-04 우리가 내린 창뿐 아니라, 레이드 밖에서 사용자가 내려 둔 창도 새 레이드에 다시(설정 '레이드가 끝나면 숨기기'를 켠 사람만)
                    if (wideModeRef.current && (wideAutoHiddenRef.current || (miniAutoHideRef.current && !loweredInRaidRef.current)))
                        void wideAutoShow("loading");
                    companionAutoShow("loading");
                    if (miniAutoHiddenRef.current && radarMiniRef.current && !wideModeRef.current) {
                        // 11-28 #67 지난 레이드 끝에 우리가 숨긴 미니맵 → 새 레이드 로딩에 같은 자리로 다시
                        miniAutoHiddenRef.current = false;
                        log("radar: mini auto-show (raid loading)");
                        dailyAdd("mas"); // 하루 요약: 다음 레이드에 미니맵을 다시 띄움
                        void openRadar(false, false);
                    }
                    else {
                        void loadRadar();
                    }
                }
                // 11-28 #67 레이드 중 → 끝(은신처·메뉴로 돌아옴)으로 바뀌는 순간에만 — 미니맵이 떠 있으면 숨긴다(앱을 켠 직후 첫 값은 기준만)
                if (events.raidChanged || JSON.stringify(d.raid_clock ?? null) !== JSON.stringify(radarDataRef.current?.raid_clock ?? null)) {
                    setRadarData((current) => current && {
                        ...current, raid: d.raid ?? current.raid, raid_side: d.raid_side ?? current.raid_side, raid_clock: d.raid_clock ?? null,
                    });
                }
                // 사용자가 토글 단축키로 이미 숨긴 미니맵(cardVisible 꺼짐)은 건드리지 않는다 — '우리가 숨김' 표시가 없으니 다음 레이드에도 안 띄움
                if (events.ended && miniAutoHideRef.current && pipActiveRef.current && cardVisibleRef.current) {
                    log("radar: mini auto-hide (raid ended)");
                    dailyAdd("mah"); // 하루 요약: 레이드 끝에 미니맵을 자동으로 숨김
                    miniAutoHiddenRef.current = true;
                    cancelHideTimer();
                    setRadarActive(false);
                    setCardVisible(false);
                }
                // 11-29 사용자 '나란히 모드에서 게임이 끝나면 자동으로 최소화': 같은 설정·같은 순간에 나란히 보기 창을 내린다(창 숨김 —
                // 최소화는 작업 표시줄에 안 보이게 한 사람이 되살릴 길이 없고, 최소화 창은 '보이는 창'이라 다음 스크린샷이 다시 못 띄움).
                // 다음 레이드 로딩·첫 스크린샷에 포커스를 뺏지 않고 다시 띄운다. 트레이·단축키로도 되살아난다. 이미 숨긴 창은 안 건드림
                if (events.ended && miniAutoHideRef.current && wideModeRef.current && cardVisibleRef.current) {
                    try {
                        const win = getCurrentWindow();
                        if (await win.isVisible()) {
                            log("radar: wide auto-hide (raid ended)");
                            dailyAdd("wah"); // 하루 요약: 레이드 끝에 나란히 보기 창을 자동으로 내림
                            wideAutoHiddenRef.current = true;
                            // 12-04 win.hide() 는 포커스 없이 다시 띄운(show_overlay_passive) 창을 '이미 숨김'으로 알아 아무 일도 안 한다(11-17 트레이와 같은 원인)
                            // — 두 번째 레이드부터 안 내려가던 것. Windows 에 직접 숨기는 명령을 쓴다
                            await invoke("hide_preview_rect", { label: "main" });
                        }
                    }
                    catch (e) {
                        log(`radar: wide auto-hide failed ${String(e)}`);
                    }
                }
                if (events.ended && miniAutoHideRef.current && companionOnRef.current && !companionAutoHiddenRef.current) {
                    try {
                        const mw = await TauriWindow.getByLabel(MINI_LABEL);
                        if (mw && (await mw.isVisible())) {
                            log("mini window: auto-hide (raid ended)");
                            dailyAdd("mch"); // 하루 요약: 레이드 끝에 나란히와 함께 띄운 미니맵 창을 숨김
                            companionAutoHiddenRef.current = true;
                            await invoke("hide_preview_rect", { label: MINI_LABEL });
                        }
                    }
                    catch (e) {
                        log(`mini window: auto-hide failed ${String(e)}`);
                    }
                }
                // 12-04 사용자 '탈출구 목록을 3번쯤 찍어야 바뀜': 목록 읽기는 스크린샷보다 몇 초 늦게 끝나는데 지도는 새 스크린샷 때만 다시 받아,
                // 다음 장을 찍어야 반영됐다 → 읽은 결과가 바뀌면 바로 한 번 다시 받는다
                if (events.newExits) {
                    log("radar: my exits read");
                    dailyAdd("mxa");
                    if (!events.newShot && !events.newLoading) void loadRadar();
                }
                const id = d.shot?.id ?? null;
                if (events.newShot) {
                    if (radarMapRef.current)
                        radarManualFallbackRef.current = radarMapRef.current;
                    radarMapRef.current = null; // 새 레이드일 수 있으니 수동 선택은 풀고 로그로 다시 감지(못 찾으면 loadRadar 가 되돌린다)
                    setReferenceMap(null);
                    log(`radar: new screenshot ${id}`);
                    if (d.auto_shot?.enabled && (wideModeRef.current || radarActiveRef.current || pipActiveRef.current)) {
                        if (wideModeRef.current)
                            showCard();
                        void loadRadar();
                    }
                    else {
                        const act = currentWebUi()?.lookup_screenshot(wideModeRef.current, hotkeyPassthroughRef.current, rustUi().lookup_in_flight(), performance.now() - sharedPressAtRef.current, performance.now() - toggleAtRef.current) ?? "popup";
                        if (act === "quiet") {
                            // 방금 Shift+F2 로 숨기거나 띄운 누름이 만든 스크린샷 — 화면은 그대로, 지도 데이터만
                            void loadRadar();
                        }
                        else if (act === "refresh") {
                            // 나란히 모드(지도가 오른쪽에 늘 있음) 또는 같은 키로 방금 누른 스크린샷(조회 결과가 화면을 정함) — 데이터만 갱신
                            if (wideAutoHiddenRef.current && wideModeRef.current)
                                void wideAutoShow("screenshot"); // 11-29 로딩을 놓쳤어도 첫 스크린샷에
                            companionAutoShow("screenshot");
                            if (wideModeRef.current)
                                showCard();
                            dailyAdd("rsh"); // 11-19 이벤트 radar_shot 대신 하루 요약
                            void loadRadar();
                        }
                        else {
                            void openRadar(true);
                        }
                    }
                }
            }
            catch {
                // 사이드카가 아직 안 떴거나 재시작 중 — 다음 틱에 다시
            }
            finally {
                if (polled) rustUi().radar_finish_poll();
            }
        }, RADAR_POLL_MS);
        return () => clearInterval(iv);
    }, [radarEnabled, region.lang, region.gameMode]);
    // 11-06 진단 기록(diagLog.js): 카드 보임/숨김 · 오버레이 포커스 · 앞 창 종류(game/overlay/other) 바뀜
    viewEffect(() => {
        if (cardVisible)
            userLoweredRef.current = loweredInRaidRef.current = false; // 어떤 길로든 다시 떴으면 '내린 상태'가 아니다
        diag(cardVisible ? "card:show" : "card:hide");
    }, [cardVisible]);
    viewEffect(() => {
        const win = getCurrentWindow();
        // 11-18 숨겨진 카드를 작업 표시줄 클릭으로 다시 띄운다. 창이 앞에 있었으면 클릭이 최소화로 들어오므로 그 경우도 본다.
        // 커서 위치까지 확인한다 — 다른 창이 닫힐 때 Windows 가 넘겨 준 포커스로 카드가 튀어나오면 안 된다.
        // 미리보기 창은 누르는 순간 닫혀 포커스가 올 때 커서 아래에 없다 — 숨겨진 동안 커서가 작업 표시줄 쪽에 있던 시각을 기억해 둔다.
        // 미리보기를 누를 때는 포커스 신호가 안 올 때도 있어 이 앱이 앞 창이 되는 순간도 함께 본다.
        let onTaskbarAt = 0;
        let wasForeground = null;
        const taskbarIv = IS_MAIN_WINDOW
            ? window.setInterval(() => {
                if (cardVisibleRef.current) {
                    wasForeground = null;
                    return;
                }
                Promise.all([invoke("cursor_on_taskbar"), invoke("overlay_foreground")])
                    .then(([on, fg]) => {
                    if (on)
                        onTaskbarAt = Date.now();
                    const cameToFront = fg && wasForeground === false;
                    wasForeground = fg;
                    if (cameToFront)
                        void revealFromTaskbar();
                })
                    .catch(() => { });
            }, 250)
            : 0;
        const revealFromTaskbar = async () => {
            if (!IS_MAIN_WINDOW || cardVisibleRef.current)
                return;
            const onTaskbar = await invoke("cursor_on_taskbar").catch(() => false);
            if (!onTaskbar && Date.now() - onTaskbarAt > 900)
                return;
            log("taskbar: show card");
            dailyAdd("tbc");
            await invoke("show_overlay_passive").catch(() => { }); // 최소화됐으면 활성화 없이 되돌린다
            showCard();
            scheduleHideRef.current?.();
        };
        const unFocus = win.onFocusChanged(({ payload }) => {
            diag(payload ? "focus:on" : "focus:off");
            if (payload)
                void revealFromTaskbar();
        });
        const unMinimized = win.onResized(() => {
            if (cardVisibleRef.current)
                return;
            win.isMinimized().then((min) => { if (min)
                void revealFromTaskbar(); }).catch(() => { });
        });
        let lastFg = "";
        const iv = window.setInterval(() => {
            invoke("get_foreground_kind")
                .then((k) => {
                fgKindRef.current = k;
                if (k !== lastFg) {
                    lastFg = k;
                    diag("fg:" + k);
                }
            })
                .catch(() => { });
        }, 700);
        return () => {
            window.clearInterval(iv);
            window.clearInterval(taskbarIv);
            unFocus.then((f) => f()).catch(() => { });
            unMinimized.then((f) => f()).catch(() => { });
        };
    }, []);
    // 11-09 사용 시간(하루 요약 up = 앱이 켜져 있던 분, gm = 그중 게임이 맨 앞이던 분) — 본 창만, 1분마다 1
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        let gmMin = 0;
        const iv = window.setInterval(() => {
            dailyAdd("up");
            if (fgKindRef.current === "game") {
                dailyAdd("gm");
                gmMin++;
                if (gmMin >= ADMIN_FIRST_AFTER_GM_MIN && !f2Reached)
                    setAdminFirst(true);
            }
        }, 60_000);
        return () => window.clearInterval(iv);
    }, []);
    // 11-10 통계: 가만히 있을 때(카드 숨김) 자원 사용량 — 1분 간격 두 번 읽어 CPU(코어 하나 = 1000)·메모리(MB) 표본.
    // cpa·mma = 화면(앱+웹뷰), cps·mms = 시세 엔진. 켠 지 10분 뒤 한 번, 이후 30분마다. 숫자만(프로세스 이름·경로 안 보냄)
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        let stop = false;
        let pending;
        const sample = async () => {
            if (stop || cardVisibleRef.current)
                return;
            try {
                const a = await invoke("proc_usage");
                pending = window.setTimeout(async () => {
                    if (stop || cardVisibleRef.current)
                        return; // 그사이 카드를 띄웠으면 '가만히'가 아님
                    try {
                        const b = await invoke("proc_usage");
                        if (a.app_cpu_ms != null && b.app_cpu_ms != null)
                            dailySample("cpa", ((b.app_cpu_ms - a.app_cpu_ms) / 60_000) * 1000);
                        if (a.sc_cpu_ms != null && b.sc_cpu_ms != null)
                            dailySample("cps", ((b.sc_cpu_ms - a.sc_cpu_ms) / 60_000) * 1000);
                        if (b.app_mem_mb != null)
                            dailySample("mma", b.app_mem_mb);
                        if (b.sc_mem_mb != null)
                            dailySample("mms", b.sc_mem_mb);
                    }
                    catch { }
                }, 60_000);
            }
            catch { }
        };
        const first = window.setTimeout(sample, 10 * 60_000);
        const iv = window.setInterval(sample, 30 * 60_000);
        return () => {
            stop = true;
            window.clearTimeout(first);
            window.clearInterval(iv);
            if (pending)
                window.clearTimeout(pending);
        };
    }, []);
    // 11-09 기능 사용: 설정·캡처 영역 설정을 연 횟수(set·cap)
    viewEffect(() => {
        if (showSettings)
            dailyAdd("set");
    }, [showSettings]);
    viewEffect(() => {
        if (captureModalOpen)
            dailyAdd("cap");
    }, [captureModalOpen]);
    // Region-based click-through: while the card is visible, poll cursor
    // position and only capture clicks when the cursor is over the card's
    // screen rect. Outside the card (rest of the 800x600 invisible window)
    // clicks pass through to whatever's underneath (the game).
    viewEffect(() => {
        // 11-06: 클릭 투과는 tao 의 setIgnoreCursorEvents 대신 Rust set_click_through(활성화 없이 스타일 비트만) — 마우스를
        // 카드에 올리면 오버레이가 활성 창이 돼 게임이 포커스를 잃던 것(#55). tao 가 다른 일로 스타일을 다시 계산하면 비트가
        // 되돌려질 수 있어 매번 다시 맞춘다(Rust 쪽은 이미 같으면 아무것도 안 함).
        const clickThrough = (v) => invoke("set_click_through", { ignore: v }).catch(() => { });
        if (!cardVisible) {
            // Hidden: full pass-through. 숨긴 동안에도 0.5초마다 다시 맞춘다 — 보이지 않는 창이 게임 클릭을 가로채면 안 된다
            clickThrough(true);
            const keep = window.setInterval(() => clickThrough(true), 500);
            // The poll is stopped, so the ref can't refresh — clear it. A stale
            // `true` here would make scheduleHide() skip the countdown on the
            // next show even when the cursor is nowhere near the card, leaving
            // the card up forever.
            mouseOverCardRef.current = false;
            holdRef.current = HOLD_START;
            if (dodgingRef.current) {
                dodgingRef.current = false;
                setDodging(false);
            }
            return () => window.clearInterval(keep);
        }
        let cancelled = false;
        // 11-08: 예전엔 폴링(40ms)마다 불렀다(같은 값이면 Rust 가 아무것도 안 함). 값이 바뀔 때 + 0.2초(5틱)마다만 — tao 가 비트를
        // 되돌린 경우도 0.2초 안에 다시 맞춘다. 창 위치·배율은 cursorOverCard(true) 의 캐시를 쓰고, 움직이면 비운다.
        let lastIgnore = null;
        let sinceAssert = 0;
        const setIgnore = (v) => {
            sinceAssert++;
            if (v !== lastIgnore || sinceAssert >= 5) {
                lastIgnore = v;
                sinceAssert = 0;
                clickThrough(v);
            }
        };
        const geomWin = getCurrentWindow();
        const unMoved = geomWin.onMoved(() => {
            winGeomRef.current = null;
        });
        const unScale = geomWin.onScaleChanged(() => {
            winGeomRef.current = null;
        });
        // Start in pass-through; the first poll will flip it if cursor is on card.
        setIgnore(true);
        // Assume cursor-off-card until the first poll proves otherwise, so a
        // cursor that's already resting on the card when it appears is seen as a
        // clean enter-transition that cancels the auto-hide.
        mouseOverCardRef.current = false;
        // 안/밖 판정(테두리 여유 EDGE_PAD·창 배율 변환 포함)은 cursorOverCard 한 곳에서 한다
        const poll = async () => {
            if (cancelled)
                return;
            // While dragging the resize handle, keep capturing cursor events even
            // if the pointer slips outside the (shrinking) card rect.
            if (resizingRef.current) {
                setIgnore(false);
                if (!cancelled)
                    setTimeout(poll, 40);
                return;
            }
            try {
                const inside = await cursorOverCard(true);
                // 이 폴링이 속한 효과가 끝났으면(카드를 숨김 등) 여기서 멈춘다. 늦게 돌아온 이전 폴링이 숨김 효과 뒤에
                // 클릭 투과를 끄거나(숨긴 창이 게임 마우스를 가로챔) 커서 상태를 덮어쓰던 경쟁을 막는다(11-04).
                if (cancelled)
                    return;
                // #58 비켜 주기: 게임이 앞일 때만(오버레이·다른 창이 앞이면 평소대로 만질 수 있게). 설정 중·크기 조절 중·나란히 모드(보통 다른 모니터)는 제외
                const dodge = inside &&
                    hoverDodgeRef.current &&
                    // 개발 시험용: localStorage tarkov.dodgeAnyWindow=1 이면 게임이 앞에 없어도(게임 없이 확인)
                    (fgKindRef.current === "game" || localStorage.getItem("tarkov.dodgeAnyWindow") === "1") &&
                    !settingsOpenRef.current &&
                    !wideModeRef.current && // 장비창 아이템을 누른 채 끌면 holdStep 이 '위'를 유지해 끄는 동안 계속 투명
                    !(modsRef.current & (DODGE_MOD_BIT[hoverDodgeModRef.current] ?? 0)); // 예외 키를 누른 채면 비키지 않는다(오버레이를 누르려고)
                if (dodge !== dodgingRef.current) {
                    dodgingRef.current = dodge;
                    setDodging(dodge);
                    diag(dodge ? "dodge:on" : "dodge:off");
                }
                setIgnore(!inside || dodge);
                // Drive auto-hide from the poll — the single source of truth for
                // "cursor on card". The card's DOM mouseenter/mouseleave fire
                // unreliably because the window is click-through most of the time,
                // so a cursor that lands on the card and stops never cancelled the
                // hide (the original bug: hovering didn't keep the card alive).
                // Edge-triggered so the timer isn't restarted every 40ms.
                if (inside !== mouseOverCardRef.current) {
                    mouseOverCardRef.current = inside;
                    diag(inside ? "cursor:in" : "cursor:out");
                    if (inside) {
                        cancelHideTimer();
                    }
                    else if (!recordingHotkeyRef.current) {
                        scheduleHide();
                    }
                }
                else if (inside && hideTimerRef.current !== null) {
                    // 커서가 카드 위인데 타이머가 살아 있으면(진입 순간을 놓친 경우) 매 틱 취소 — 커서 아래에서 사라지지 않게
                    cancelHideTimer();
                }
            }
            catch { }
            if (!cancelled)
                setTimeout(poll, 40);
        };
        poll();
        return () => {
            cancelled = true;
            unMoved.then((f) => f()).catch(() => { });
            unScale.then((f) => f()).catch(() => { });
        };
    }, [cardVisible]);
    const t = T[region.lang];
    const announcementText = remoteAnnounce
        ? getRemoteAnnouncementText(region.lang, remoteAnnounce)
        : "";
    viewEffect(() => {
        localStorage.setItem(STORAGE_KEY, JSON.stringify(region));
    }, [region]);
    // 11-09 통계 hotkey_fail(14일 4명): 다른 프로그램이 같은 키를 쥐고 있으면 등록이 조용히 실패해 F2 를 눌러도 아무 일이 없었다
    // (기록·통계에만 남음). 카드에 알려 설정에서 다른 키로 바꾸게 한다.
    const notifyHotkeyFail = (key) => {
        void (async () => {
            try {
                if (!(await getCurrentWindow().isVisible()))
                    await invoke("show_overlay_passive");
            }
            catch { }
            showCard();
            setShowSettings(false);
            setError(T[loadRegion().lang].hotkeyRegisterFailed.replace("{key}", key));
            setStatus("error");
        })();
    };
    viewEffect(() => {
        localStorage.setItem(HOTKEY_KEY, hotkey);
        // Either the keyboard or the mouse slot is active per binding — clear
        // the other one so a stale registration from a previous binding doesn't
        // keep firing alongside the new one.
        if (isMouseHotkey(hotkey)) {
            invoke("register_lookup_hotkey", { accelerator: "" }).catch(() => { });
            invoke("register_lookup_mouse", { button: hotkey })
                .then(() => log(`Frontend: lookup hotkey = ${hotkey} (mouse)`))
                .catch((e) => {
                log(`Frontend: lookup mouse FAILED (${hotkey}): ${e}`);
                // A binding that won't register silently does nothing — the user
                // presses their key and nothing happens, which is indistinguishable
                // from "never tried" in the funnel. Surface it.
                reportEvent("hotkey_fail", hotkey);
                notifyHotkeyFail(hotkey);
            });
        }
        else {
            invoke("register_lookup_mouse", { button: "" }).catch(() => { });
            invoke("register_lookup_hotkey", { accelerator: hotkey })
                .then(() => log(`Frontend: lookup hotkey = ${hotkey}`))
                .catch((e) => {
                log(`Frontend: lookup hotkey FAILED (${hotkey}): ${e}`);
                reportEvent("hotkey_fail", hotkey);
                notifyHotkeyFail(hotkey);
            });
        }
    }, [hotkey]);
    // 엿듣기 모드 토글: Rust 플래그를 먼저 바꾼 뒤 키보드 바인딩을 다시 등록해 방식을 전환한다
    viewEffect(() => {
        localStorage.setItem(HOTKEY_PASSTHROUGH_KEY, String(hotkeyPassthrough));
        (async () => {
            try {
                await invoke("set_hotkey_passthrough", { enabled: hotkeyPassthrough });
                if (!isMouseHotkey(hotkey))
                    await invoke("register_lookup_hotkey", { accelerator: hotkey });
                if (!isMouseHotkey(toggleHotkey))
                    await invoke("register_toggle_hotkey", { accelerator: toggleHotkey });
                if (autoHotkey && !isMouseHotkey(autoHotkey))
                    registerAutoHotkey(autoHotkey);
                log(`Frontend: hotkey passthrough = ${hotkeyPassthrough}`);
            }
            catch (e) {
                log(`Frontend: hotkey passthrough apply failed: ${e}`);
            }
        })();
    }, [hotkeyPassthrough]);
    viewEffect(() => {
        localStorage.setItem(TOGGLE_HOTKEY_KEY, toggleHotkey);
        if (isMouseHotkey(toggleHotkey)) {
            invoke("register_toggle_hotkey", { accelerator: "" }).catch(() => { });
            invoke("register_toggle_mouse", { button: toggleHotkey })
                .then(() => log(`Frontend: toggle hotkey = ${toggleHotkey} (mouse)`))
                .catch((e) => log(`Frontend: toggle mouse FAILED (${toggleHotkey}): ${e}`));
        }
        else {
            invoke("register_toggle_mouse", { button: "" }).catch(() => { });
            invoke("register_toggle_hotkey", { accelerator: toggleHotkey })
                .then(() => log(`Frontend: toggle hotkey = ${toggleHotkey}`))
                .catch((e) => log(`Frontend: toggle hotkey FAILED (${toggleHotkey}): ${e}`));
        }
    }, [toggleHotkey]);
    viewEffect(() => {
        localStorage.setItem(SOUND_KEY, String(soundOn));
    }, [soundOn]);
    // Probe sidecar diagnostics on mount, retrying until it answers (the sidecar
    // can take >3s on a cold start while it loads OCR models). Drives the admin-
    // rights banner and the elevation telemetry.
    const adminReportedRef = viewRef(false);
    const sidecarReadyReportedRef = viewRef(false);
    viewEffect(() => {
        let mounted = true;
        let tries = 0;
        let timer;
        const probeStartedAt = Date.now();
        const probe = async () => {
            const info = await fetchDiagnostics();
            if (!mounted)
                return;
            if (info) {
                // 11-26 하루 요약 rdl: 24초(예전 '실패' 기준)를 넘겨 늦게라도 뜬 실행 — 시작이 느린 PC 수
                if (tries >= 12)
                    dailyAdd("rdl");
                // 11-10 통계: 앱 실행부터 시세 엔진 첫 응답까지(ms) — 1.3.0 에서 늘어난 사이드카 시작 실패(14.6%)가 '늦게 뜸'인지 가르기
                if (!sidecarReadyReportedRef.current) {
                    sidecarReadyReportedRef.current = true;
                    dailySample("rdy", Date.now() - APP_STARTED_AT);
                }
                setAdminInfo(info);
                // Elevation telemetry (once/session): tag a launch event with the
                // admin status so the dashboard can measure how many users — and
                // especially the "never looked up" cohort — run non-elevated. That's
                // the prime suspect for F2 silently failing against admin-elevated
                // Tarkov (Windows UIPI). Harmless launch double-count: every funnel /
                // DAU metric counts DISTINCT install_id, so it's unaffected.
                if (!adminReportedRef.current && info.is_admin != null) {
                    adminReportedRef.current = true;
                    reportEvent("launch", info.is_admin ? "admin" : "user");
                }
                return; // got a result — stop retrying
            }
            // Sidecar not ready yet: a cold start loads the OCR models first and can
            // take well over 3s. Retry (every 2s, ~24s cap) so the admin-rights
            // banner and the elevation telemetry don't silently miss on cold boots.
            // 11-26 통계(원본 11-19~26): '24초 안에 못 뜸' 63건 중 76% 는 엔진이 조금 늦게 떠서 조회가 정상이었다 — 평소 시작이
            // 18~22초인 PC 가 가끔 24초를 넘긴 것. 예전엔 여기서 묻기를 멈춰 '실패'로 기록되고, 그 실행의 관리자 권한 안내·권한 통계·
            // rdy 가 빠졌다. 이제 24초 뒤에도 5초마다 계속 묻고, 2분까지 안 뜰 때만 실패로 기록한다.
            tries++;
            if (Date.now() - probeStartedAt < 120_000)
                timer = window.setTimeout(probe, tries < 12 ? 2000 : 5000);
            else
                reportEvent("sidecar_fail", `probe_${lastDiagErr || "unknown"}`); // 2분 안에 못 뜸
        };
        probe();
        return () => {
            mounted = false;
            if (timer)
                clearTimeout(timer);
        };
    }, []);
    // Load the ammo dataset once per language. The sidecar caches it server-
    // side; we cache it in component state so the matrix opens without a
    // network round-trip when the user looks up a weapon/round.
    viewEffect(() => {
        let mounted = true;
        fetchAmmo(getGameLang(region)).then((d) => {
            if (mounted && d)
                setAmmoData(d);
        });
        return () => {
            mounted = false;
        };
    }, [region.lang, region.gameLang]);
    // Re-fetch the ammo dataset when a lookup returns a caliber we don't have
    // cached. Game patches add new calibers (e.g. .338 LM in 0.16) and without
    // this, users would have to restart the app to see the matrix for those
    // weapons/rounds. Guarded by the cache check so we don't refetch on every
    // lookup.
    viewEffect(() => {
        if (!result?.caliber)
            return;
        if (ammoData?.calibers[result.caliber])
            return;
        let mounted = true;
        fetchAmmo(getGameLang(region)).then((d) => {
            if (mounted && d)
                setAmmoData(d);
        });
        return () => {
            mounted = false;
        };
    }, [result?.caliber]);
    viewEffect(() => {
        const unlisten = listen("tray-exit", () => void invoke("exit_app").catch(() => { }));
        return () => {
            unlisten.then((unsubscribe) => unsubscribe()).catch(() => { });
        };
    }, []);
    const openGuideWithProgress = async () => {
        // 11-04: 진행도를 못 읽으면 #sync-fail=<이유> 로 열어 사이트가 GA4(sync_fail_hash)로 센다 — 전엔 그냥 열려 실패가 안 보였다
        const hash = await rustUi().guide_progress_hash(ENGINE_API, questDisplayMode, APP_VERSION);
        // UI 언어별 가이드(en/ru 앱이 한국어 가이드를 열던 것, 11-04) + src=app 표식
        stat("gd");
        openUrl(`${guideBase(region.lang)}items/?src=app&${appUtm("sync")}${hash}`).catch((e) => {
            log(`guide: openUrl failed — ${String(e)}`);
        });
    };
    // 가이드 사이트 연동: 은신처 단계를 사이드카에 올려 두면 같은 PC의 tarkov.aquapado.com/guide 가
    // /progress 로 읽어 "이미 지은 단계의 재료"를 필요 아이템에서 뺀다. 사이드카가 아직 안 떴으면 몇 번 다시 시도.
    viewEffect(() => {
        const sync = rustUi().sync_hideout(() => ENGINE_API, hideoutLevels, questDisplayMode, region.faction);
        return () => sync.free();
    }, [hideoutLevels, questDisplayMode, region.faction]);
    // Hideout levels helpers
    const updateHideoutLevel = (stationId, level) => {
        setHideoutLevels((prev) => {
            const next = { ...prev, [stationId]: level };
            localStorage.setItem(HIDEOUT_LEVELS_KEY, JSON.stringify(next));
            return next;
        });
    };
    const resetHideoutLevels = () => {
        localStorage.removeItem(HIDEOUT_LEVELS_KEY);
        setHideoutLevels({});
    };
    // 피드백 #49-②: 카드의 은신처 줄을 눌러 그 레벨 달성/해제. 설정의 은신처
    // 레벨과 같은 값을 고치므로 두 화면이 항상 일치한다.
    const toggleHideoutNeedDone = (stationId, level, done) => {
        if (!stationId)
            return;
        updateHideoutLevel(stationId, done ? Math.max(0, level - 1) : level);
    };
    // 피드백 #49-②: 퀘스트를 카드에서 직접 '달성' 표시(로그 동기화와 별개, 서버별).
    // 깰 생각이 없는 퀘스트를 목록에서 정리하는 용도.
    const toggleManualQuestDone = (mode, questId) => {
        setManualQuestDone((prev) => rustUi().toggle_manual_done(prev, mode, questId).all);
    };
    const clearManualQuestDone = (mode) => {
        clearManualStarted(mode);
        setManualQuestDone((prev) => rustUi().clear_manual_done(prev, mode));
    };
    const fetchHideoutStations = async (lang) => {
        try {
            setHideoutStations(await rustUi().system_json(ENGINE_API, "hideout_stations", { lang: dataLang(lang) }));
        }
        catch {
            // non-fatal; stations list shows as empty
        }
    };
    // 사이드카가 새 프레스티지를 감지하면: 그 모드의 수동 달성 표시를 비우고,
    // 최근(3일 이내) 프레스티지면 은신처 레벨 초기화도 묻는다(은신처는 모드 공용이라
    // 자동으로 지우지 않는다). 오래전 프레스티지는 조용히 '본 것'으로만 기록.
    const handlePrestige = async (pres) => {
        const change = rustUi().apply_quest_change("prestige", pres ?? null);
        change.clear.forEach(clearManualQuestDone);
        if (change.ask) {
            const yes = await ask(t.prestigeHideoutAsk, {
                title: t.prestigeDetected,
                kind: "info",
            });
            if (yes)
                resetHideoutLevels();
        }
    };
    // 11-27 시즌 2 대비: 엔진이 '완료였던 퀘스트가 다시 시작됨' 몰림으로 초기화(와이프·새 시즌)를 감지해 그 모드 기록을 새로 셌다.
    // 최근(3일 안) 것만 손 달성 표시를 정리하고, PVP·PVE 면 은신처 초기화를 묻는다(은신처 레벨은 PVP·PVE 공용 — 시즌은 묻지 않음).
    // 1.3.8 을 처음 켠 날 몇 달 전 초기화가 잡혀도 아무것도 지우지 않게 '최근'만. 하루 요약 rsd = 새로 감지한 모드 수.
    const handleQuestReset = async (rs) => {
        const change = rustUi().apply_quest_change("reset", rs ?? null);
        change.clear.forEach(clearManualQuestDone);
        if (change.ask) {
            const yes = await ask(t.resetHideoutAsk, { title: t.resetDetected, kind: "info" });
            if (yes)
                resetHideoutLevels();
        }
    };
    // Quest tracker helpers — talk to the localhost FastAPI server.
    const fetchQuestStatus = async () => {
        try {
            const data = await rustUi().system_json(ENGINE_API, "quests_status", null);
            setQuestStatus(data);
            // 11-25 하루 요약 gvb: 게임 빌드 번호 — 처음 보일 때·바뀔 때만 한 번(하루 중앙값). 게임 패치 전후를 통계에서 나눠 보려고
            const gb = data.game_build;
            if (typeof gb === "number") rustUi().telemetry_game_build(gb);
            // 11-03 퀘스트 연동 켬 여부·경로 유효·퀘스트 수(세션당 1회) — 실제로 켜는 사람 수를 처음 재는 것
            if (!questCfgReportedRef.current) {
                questCfgReportedRef.current = true;
                // 11-12 ws=지도 나란히 보기 0(꺼짐)·L/R(지도 왼쪽/오른쪽, 외부 PR #2) — 켠 사람 수와 왼쪽을 고르는 비율
                // 11-15 T/B(지도 위/아래, 피드백 #62) 추가 — 고른 값 그대로(왼쪽·오른쪽인데 세로 창이라 쌓인 경우는 L/R)
                const layout = currentWebUi();
                const ws = localStorage.getItem(WIDE_KEY) === "1" ? layout?.wide_side_code(layout.load_wide_side()) ?? "R" : "0";
                const snap = Number(layout?.load_map_preference("mini_snap") ?? true);
                const mini = Number(layout?.load_map_preference("mini_with_wide") ?? false);
                reportEvent("config", `qs=${data.enabled ? 1 : 0};qp=${data.effective_path_valid ? 1 : 0};qn=${Number(data.quest_count) || 0};ws=${ws};msn=${snap};mww=${mini};mts=${loadMapTextScale()}`);
                // 11-27 시즌 2 대비: 모드를 모르는 로그 폴더 수(하루 요약 umf, 있을 때만) — 새 시즌·새 모드 이름표를 당일 알려고.
                // config 상세는 서버가 64자에서 자르므로(넘으면 통째로 버림) 거기 붙이지 않는다. 이름표 원문은 엔진 /quests/status unknown_mode_words.
                const umf = Number(data.unknown_mode_folders) || 0;
                if (umf > 0)
                    dailySample("umf", umf);
            }
            // Keep the user-set path field in sync with the server's view.
            setQuestPathInput(data.install_path ?? "");
            void handlePrestige(data.prestige_by_mode);
            void handleQuestReset(data.reset_by_mode);
            return true;
        }
        catch (e) {
            log(`quest: status fetch failed — ${String(e)}`);
            return false;
        }
    };
    const setQuestEnabled = async (enabled) => {
        try {
            setQuestStatus(await rustUi().system_json(ENGINE_API, "quests_enabled", { enabled }));
        }
        catch (e) {
            log(`quest: enabled toggle failed — ${String(e)}`);
        }
    };
    const submitQuestPath = async (path) => {
        try {
            setQuestStatus(await rustUi().system_json(ENGINE_API, "quests_path", { path }));
        }
        catch (e) {
            log(`quest: path set failed — ${String(e)}`);
        }
    };
    const resetQuestState = async (gameMode, fromNow = false) => {
        // Optional gameMode wipes just one server's state (used to clear the
        // fake data the legacy migration copied into both modes for single-mode
        // players). Omit to wipe everything and re-scan.
        // fromNow=true is the WIPE RESET: sets a watermark so pre-existing log
        // events are ignored — for EFT wipes/season resets where old logs would
        // otherwise resurrect last season's progress. A plain reset undoes it.
        try {
            setQuestStatus(await rustUi().system_json(ENGINE_API, "quests_reset", { game_mode: gameMode ?? null, from_now: fromNow }));
            if (radarDataRef.current) void loadRadarRef.current();
            dailyAdd(fromNow ? "qwr" : "qrs");
        }
        catch (e) {
            log(`quest: reset failed — ${String(e)}`);
        }
    };
    const wipeResetQuests = async (gameMode) => {
        // Destructive-ish (recoverable via plain reset) → native yes/no first.
        const scope = gameMode === "season" ? t.gameModeSeason : gameMode ? gameMode.toUpperCase() : t.questSyncResetBtn;
        const yes = await ask(`${t.questWipeResetConfirm}\n\n(${scope})`, {
            title: t.questWipeReset,
            kind: "warning",
        });
        if (yes) {
            await resetQuestState(gameMode, true);
            // 와이프·프레스티지로 새로 시작하면 카드에서 직접 찍은 달성 표시도 함께 비운다.
            clearManualQuestDone(gameMode);
        }
    };
    // Pull the quest tracker status on mount and retry while the sidecar is starting.
    // Settings open also re-fetches so counts stay current after gameplay.
    viewEffect(() => {
        let cancelled = false;
        const delays = [800, 2000, 4000, 8000, 15000, 30000];
        const tryOnce = async (i) => {
            if (cancelled)
                return;
            const ok = await fetchQuestStatus();
            // Hideout stations ride the same retry cadence — they need the sidecar
            // to be up too, and both are cheap single GET calls.
            fetchHideoutStations(region.lang);
            if (ok || cancelled)
                return;
            if (i < delays.length) {
                window.setTimeout(() => tryOnce(i + 1), delays[i]);
            }
        };
        tryOnce(0);
        return () => {
            cancelled = true;
        };
    }, []);
    const currentUiLang = region.lang;
    viewEffect(() => {
        if (showSettings) {
            fetchQuestStatus();
            fetchHideoutStations(currentUiLang);
        }
    }, [showSettings, currentUiLang]);
    viewEffect(() => {
        // Initial state: card shown briefly so user can position it, then auto-hide.
        showCard();
        scheduleHide();
        return cancelHideTimer;
    }, []);
    // Keep card visible while user is actively recording a hotkey.
    viewEffect(() => {
        if (recordingHotkey) {
            showCard();
        }
        else if (cardVisible) {
            scheduleHide();
        }
    }, [recordingHotkey]);
    viewEffect(() => {
        let active = true;
        invoke("set_flea_hotkey", { accelerator: fleaHotkey }).then(() => {
            if (!active)
                return;
            setFleaHotkeyFailed(false);
            localStorage.setItem(FLEA_HOTKEY_KEY, fleaHotkey);
        }).catch((e) => {
            if (!active)
                return;
            setFleaHotkeyFailed(true);
            log(`Frontend: flea hotkey FAILED (${fleaHotkey}): ${e}`);
        });
        return () => { active = false; };
    }, [fleaHotkey]);
    viewEffect(() => {
        localStorage.setItem(FLEA_PRICE_GAP_KEY, String(fleaPriceGap));
        invoke("set_flea_price_gap", { percent: fleaPriceGap }).catch((e) => log(`Frontend: flea price gap FAILED: ${e}`));
    }, [fleaPriceGap]);
    viewEffect(() => {
        if (recordingTarget === null) {
            // Recording ended (success or Esc) — clear any stale conflict marker.
            setHotkeyConflict(false);
            return;
        }
        setHotkeyConflict(false);
        // Release the OS-level grab so the chosen key actually reaches the page.
        // unregister_all_hotkeys clears both keyboard and mouse bindings, so
        // mouse X1/X2 also stop firing while the user is recording a new one.
        invoke("unregister_all_hotkeys").catch(() => { });
        // 다른 자리에서 이미 쓰는 키·버튼 — 같은 키를 두 자리에 넣으면 하나가 조용히 먹통이 된다
        const otherSlots = [["lookup", hotkey], ["toggle", toggleHotkey], ["auto", autoHotkey], ["flea", fleaHotkey], ["mini", miniHotkey], ["peek", peekKey]]
            .filter(([slot, k]) => slot !== recordingTarget && !!k)
            .map(([, k]) => k);
        const floor = FLOOR_HOTKEYS[floorHotkey];
        if (floor)
            otherSlots.push(floor.up, floor.down);
        if (recordingTarget === "auto") {
            for (const key of [autoShot?.key, autoShot?.manual_key ?? autoShot?.game_key]) {
                if (key)
                    otherSlots.push(key);
            }
        }
        const taken = new Set(otherSlots.map(normalizeHotkey));
        const choose = (accel) => {
            if (taken.has(normalizeHotkey(accel))) {
                setHotkeyConflict(true);
                return;
            }
            if (recordingTarget === "lookup")
                setHotkey(accel);
            else if (recordingTarget === "toggle")
                setToggleHotkey(accel);
            else if (recordingTarget === "auto")
                setAutoHotkey(accel);
            else if (recordingTarget === "mini")
                setMiniHotkey(accel);
            else if (recordingTarget === "peek")
                setPeekKey(accel);
            else
                setFleaHotkey(accel);
            setRecordingTarget(null);
        };
        let modifierChord = null;
        let barePeek = null;
        const onKey = (e) => {
            e.preventDefault();
            e.stopPropagation();
            if (e.code === "Escape") {
                setRecordingTarget(null);
                return;
            }
            if (e.repeat)
                return;
            if (recordingTarget === "flea" && /^(Control|Shift|Alt|Meta)(Left|Right)$/.test(e.code)) {
                const mods = hotkeyModifiers(e);
                modifierChord = mods.length >= 2 ? mods.sort().join("+") : null;
                return;
            }
            modifierChord = null;
            if (recordingTarget === "peek") {
                const [next] = peekModRecord(barePeek, "down", e.code);
                barePeek = next;
                if (/^(Control|Alt)(Left|Right)$/.test(e.code)) return;
                if (e.code === "CapsLock") { choose("CapsLock"); return; }
            }
            const accel = eventToAccelerator(e);
            if (accel)
                choose(accel);
        };
        const onKeyUp = (e) => {
            if (recordingTarget === "peek") {
                const [next, key] = peekModRecord(barePeek, "up", e.code);
                barePeek = next;
                if (key) { e.preventDefault(); e.stopPropagation(); choose(key); }
                return;
            }
            if (!modifierChord || !/^(Control|Shift|Alt|Meta)(Left|Right)$/.test(e.code))
                return;
            e.preventDefault();
            e.stopPropagation();
            choose(modifierChord);
            modifierChord = null;
        };
        const onMouse = (e) => {
            if (recordingTarget === "flea")
                return;
            const accel = mouseEventToAccelerator(e);
            if (!accel)
                return; // ignore left/right click — those are UI input
            // X1/X2 trigger browser back/forward by default; we always swallow.
            e.preventDefault();
            e.stopPropagation();
            choose(accel);
        };
        const onBlur = () => setRecordingTarget(null);
        window.addEventListener("blur", onBlur);
        window.addEventListener("keydown", onKey, true);
        window.addEventListener("keyup", onKeyUp, true);
        window.addEventListener("mousedown", onMouse, true);
        return () => {
            window.removeEventListener("blur", onBlur);
            window.removeEventListener("keydown", onKey, true);
            window.removeEventListener("keyup", onKeyUp, true);
            window.removeEventListener("mousedown", onMouse, true);
            // Restore both grabs. If a hotkey changed, its viewEffect will also fire
            // and re-register — duplicate registration is idempotent (each command
            // unregisters its previous accelerator first). Branch by binding type
            // so we don't try to register a "MouseX1" string as a keyboard accel.
            if (isMouseHotkey(hotkey)) {
                invoke("register_lookup_mouse", { button: hotkey }).catch(() => { });
            }
            else {
                invoke("register_lookup_hotkey", { accelerator: hotkey }).catch(() => { });
            }
            if (isMouseHotkey(toggleHotkey)) {
                invoke("register_toggle_mouse", { button: toggleHotkey }).catch(() => { });
            }
            else {
                invoke("register_toggle_hotkey", { accelerator: toggleHotkey }).catch(() => { });
            }
            registerAutoHotkey(autoHotkey);
            // 12-04 unregister_all 은 층 단축키도 푸는데 다시 걸지 않아, 키를 한 번 바꾸면 앱을 다시 켤 때까지 층 단축키가 먹통이었다
            registerFloorHotkeys(floorHotkey);
            invoke("set_flea_hotkey", { accelerator: fleaHotkey }).catch(() => {});
        };
    }, [recordingTarget]);
    viewEffect(() => {
        const win = getCurrentWindow();
        // Restore saved position, but only if it still lands on a connected
        // monitor. Users running a dual-monitor setup can save the overlay on
        // their secondary display and later boot with only the primary —
        // without this check, the window stays at the off-screen coordinates
        // forever (invisible, no way to reach it via the OS since the window
        // is skipTaskbar). Snap to the primary monitor's top-left in that
        // case so the user always gets a visible overlay on next launch.
        (async () => {
            try {
                if (wideModeRef.current)
                    return; // 지도 나란히 모드로 시작하면 창은 모니터 원점으로 간다(wide 효과가 처리)
                const raw = localStorage.getItem(POSITION_KEY);
                if (!raw)
                    return;
                const { x, y } = JSON.parse(raw);
                if (!Number.isFinite(x) || !Number.isFinite(y))
                    return;
                let onScreen = false;
                try {
                    const mons = await availableMonitors();
                    // Use a small margin so a window with just its top-edge visible
                    // (and the rest below the screen) doesn't count as on-screen.
                    const M = 32;
                    for (const m of mons) {
                        if (x >= m.position.x - M &&
                            x < m.position.x + m.size.width - M &&
                            y >= m.position.y - M &&
                            y < m.position.y + m.size.height - M) {
                            onScreen = true;
                            break;
                        }
                    }
                }
                catch {
                    // If we can't enumerate monitors, fall back to trusting the
                    // saved coords — better than wiping the user's preference.
                    onScreen = true;
                }
                if (onScreen) {
                    await win.setPosition(new PhysicalPosition(x, y));
                    return;
                }
                // Off-screen recovery: snap to primary monitor top-left and rewrite
                // the persisted position so the next launch starts clean too.
                log(`position recover: saved (${x},${y}) is off-screen — snapping to primary`);
                const primary = await primaryMonitor();
                if (primary) {
                    const nx = primary.position.x + 40;
                    const ny = primary.position.y + 40;
                    await win.setPosition(new PhysicalPosition(nx, ny));
                    localStorage.setItem(POSITION_KEY, JSON.stringify({ x: nx, y: ny }));
                }
            }
            catch { }
        })();
        let moveSettleTimer = 0;
        let pipSnapTimer = 0;
        // 미니맵 끌기가 멈추면(0.25초, 마우스 버튼을 놓은 뒤) 자리 저장 — 자석이 켜져 있으면 작업 영역 가장자리 48px 안이면 붙인다
        const settlePip = async () => {
            try {
                if (await win.isMinimized())
                    return;
                const cur = await invoke("get_cursor_position").catch(() => ({ left: false }));
                if (cur.left) {
                    pipSnapTimer = window.setTimeout(() => void settlePip(), 250); // 아직 끄는 중(버튼 누른 채 멈춤)
                    return;
                }
                const [pos, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
                const p = miniSnapRef.current
                    ? (await loadWebUi()).snap_minimap({ position: pos, size }, await availableMonitors())
                    : { x: pos.x, y: pos.y };
                if (p.x !== pos.x || p.y !== pos.y) {
                    pipMoveArmedAtRef.current = Date.now() + 400; // 붙이는 이동은 다시 받지 않는다
                    await win.setPosition(new PhysicalPosition(p.x, p.y));
                    dailyAdd("msn"); // 11-12 통계: 미니맵이 모서리·가장자리에 붙은 횟수
                }
                localStorage.setItem(RADAR_PIP_POS_KEY, JSON.stringify(p));
            }
            catch { }
        };
        const unlistenPromise = win.listen("tauri://move", () => {
            if (wideModeRef.current)
                return; // 모니터 원점으로 옮긴 건 사용자 위치가 아니다
            if (pipActiveRef.current) {
                // PiP 창을 끌어 옮긴 위치는 따로 기억(카드 자리 POSITION_KEY 는 그대로 둬야 끌 때 돌아간다)
                if (Date.now() < pipMoveArmedAtRef.current)
                    return;
                window.clearTimeout(pipSnapTimer);
                pipSnapTimer = window.setTimeout(() => void settlePip(), 250);
                return;
            }
            if (Date.now() < pipMoveArmedAtRef.current)
                return; // PiP 를 끄며 원래 자리로 되돌린 이동
            // 11-07 '설정을 연 채 창을 끌면 글자가 엄청 떨린다': 이동 이벤트마다 높이 한계를 다시 재고 창 크기·설정 패널 높이를
            // 맞췄더니 실측 3초 끌기에 창 크기 설정 153회·창 높이 89번 변경(931→936→930…, 엇갈린 setSize 가 커졌다 작아졌다)이 났다.
            // → 끄는 동안엔 손대지 않고 이동이 멈춘 뒤 0.2초에 한 번만 위치 저장 + 높이 한계 다시 계산.
            settleAfterMove(true);
        });
        // 11-09 '창을 옮기니 앱이 왔다갔다·글자가 떨어졌다 붙으며 흔들렸다'(125%↔100% 모니터): 경계를 넘는 순간 Windows 가 창을 새 배율
        // 크기로 바꾸는데 devicePixelRatio 는 아직 옛 값이라, 카드 감시 → apply 가 옛 배율로 setSize(100% 모니터에 1000px 폭)를 끼워 넣어
        // Windows 와 반대로 당겼다(실측: 640x438@1.25 → setSize 1000x682 → 800x546 두 번). 이동 중 억제가 위치 저장에만 걸려 있었던 것.
        // → 옮기는 중·배율 바뀌는 중엔 apply 를 통째로 쉬고, 마지막 이벤트 0.2초 뒤 한계 재계산 + 크기 맞춤을 한 번만
        const settleAfterMove = (savePos) => {
            windowSettlingRef.current = true;
            window.clearTimeout(moveSettleTimer);
            moveSettleTimer = window.setTimeout(() => {
                windowSettlingRef.current = false;
                if (!savePos) {
                    // Window moved → its top edge changed → recompute the height ceiling so
                    // settings stay reachable wherever the user parks the overlay (id20).
                    applyRef.current?.();
                    return;
                }
                win.isMinimized().then((minimized) => minimized ? null : win.outerPosition()).then((pos) => {
                    if (!pos)
                        return;
                    localStorage.setItem(POSITION_KEY, JSON.stringify({ x: pos.x, y: pos.y }));
                    // 배율 왕복으로 멈춰 있었으면: 사용자가 실제로 옮겼을 때만(8px 넘게) 푼다. 왕복 중 Windows 가 보내는 제자리 이동으론 안 풂
                    const hold = dprHoldRef.current;
                    if (hold && Number.isFinite(hold.x) && !(Math.abs(pos.x - hold.x) <= 8 && Math.abs(pos.y - hold.y) <= 8)) {
                        dprHoldRef.current = null;
                        dprFlipsRef.current = [];
                    }
                    applyRef.current?.();
                }).catch(() => applyRef.current?.());
            }, 200);
        };
        const unScalePromise = win.onScaleChanged(() => {
            if (wideModeRef.current || pipActiveRef.current)
                return; // 이 두 모드는 창 크기를 apply 가 정하지 않는다
            settleAfterMove(false);
        });
        return () => {
            window.clearTimeout(moveSettleTimer);
            window.clearTimeout(pipSnapTimer);
            windowSettlingRef.current = false;
            unlistenPromise.then((fn) => fn());
            unScalePromise.then((fn) => fn()).catch(() => { });
        };
    }, []);
    // Resize the window to match the card's actual rendered height.
    // ResizeObserver fires whenever the card's content changes — settings open/close,
    // donate panel toggle, font size change, history panel, update banner, etc.
    // Uses scrollHeight (the *natural* content height, ignoring the card's
    // max-height: calc(100vh - 24px) cap). Using getBoundingClientRect would
    // create a feedback loop: small initial card → small window → small vh →
    // even smaller card max-height → window stuck at ~100px forever.
    // Clamped to the space BELOW the window's top edge so the card scrolls
    // inside itself when content exceeds what fits on-screen from there.
    viewEffect(() => {
        const el = cardRef.current;
        if (!el)
            return;
        let raf = 0;
        const apply = () => {
            // 창을 옮기는 중·배율이 바뀌는 중엔 쉰다 — 멈춘 뒤 0.2초에 move/배율 감시가 recompute → apply 를 한 번 부른다
            if (windowSettlingRef.current || window.innerWidth === 0 || window.innerHeight === 0)
                return;
            // 배율 왕복 차단: 2초 안에 배율이 3번 바뀌면(크기를 맞출 때마다 Windows 가 창을 다른 모니터 것으로 본다) 그 자리에선 더 맞추지 않는다.
            // 실측(경계에 걸친 x=2110): 3초에 setSize 390회, 1000x562@1 ↔ 800x450@1.25 왕복. 사용자가 창을 옮기면 move 감시가 푼다
            const dpr = window.devicePixelRatio || 1;
            if (dpr !== lastDprRef.current) {
                lastDprRef.current = dpr;
                const now = Date.now();
                dprFlipsRef.current = [...dprFlipsRef.current.filter((t) => now - t < 2000), now];
                if (dprFlipsRef.current.length >= 3 && !dprHoldRef.current) {
                    dprHoldRef.current = { x: NaN, y: NaN };
                    getCurrentWindow().outerPosition().then((p) => {
                        if (dprHoldRef.current)
                            dprHoldRef.current = { x: p.x, y: p.y };
                    }).catch(() => { });
                    log("window: 배율 왕복 감지(두 모니터 경계에 걸침) — 창을 옮길 때까지 크기 맞춤 멈춤");
                }
            }
            if (dprHoldRef.current)
                return;
            // 설정 패널이 열려 있으면 먼저 화면에 들어가는 높이로 잘라 둔다 — 창을 아래로 옮기거나(한계가 줄어듦)
            // 배너가 생겨 나머지 내용이 커졌을 때도 카드 스크롤(두 번째 막대)이 생기지 않게
            const se = settingsRef.current;
            if (se && showSettingsRef.current && !resizingRef.current && !se.closest(".overlay.wide:not(.stack)")) {
                // 목표 = min(저장된 선호 높이, 지금 들어가는 높이). 줄이기만 하면 작은 창에서 잘린 높이가 나란히 모드로
                // 커진 뒤에도 그대로 남는다(11-02 확인) — 공간이 생기면 선호 높이까지 다시 편다. 끄는 중엔 손잡이가 우선
                const m = settingsMaxH();
                const pref = parseInt(localStorage.getItem(SETTINGS_HEIGHT_KEY) ?? "", 10) || se.offsetHeight;
                const target = Math.max(200, Math.min(pref, m));
                if (Math.abs(se.offsetHeight - target) > 1)
                    se.style.height = `${target}px`;
            }
            if (wideModeRef.current)
                return; // 지도 나란히: 창은 모니터 크기 그대로
            if (pipActiveRef.current)
                return; // PiP: 창 = 지도 크기(PiP 효과가 정한다)
            const override = cardHeightOverrideForResize();
            // scrollHeight 엔 카드 테두리(위아래 1px씩)가 빠져 있다 — 그대로 쓰면 창이 늘 2px 모자라 내용이 꽉 찰 때마다
            // 카드에 스크롤 막대가 생겼다(11-02 '스크롤이 두 개' 제보의 나머지 절반). offsetHeight−clientHeight = 테두리
            const contentH = override != null ? override : Math.ceil(el.scrollHeight + (el.offsetHeight - el.clientHeight));
            const h = contentH + WIN_VPAD;
            const clamped = Math.min(Math.max(h, 100), maxWinHRef.current);
            // 11-07 '설정창 글자가 계속 떨린다'(멈춘 상태): 125% 배율에서 요청한 높이(929)가 물리 픽셀 반올림으로 928/930 이 되고,
            // 카드 scrollHeight(내용이 칸보다 작으면 칸 높이)가 따라 바뀌어 setSize 가 초당 60번 928↔930 을 왕복했다(실측 3초 193회).
            // 창이 필요한 것보다 3px 이내로만 크면 그대로 둔다(조금 큰 건 스크롤 막대도 안 생겨 무해). 모자라거나 크게 줄 때만 맞춘다.
            const cur = window.innerHeight;
            if (clamped <= cur && cur - clamped <= 3)
                return;
            // 11-07 2차: 논리 높이로 요청하면 125% 에서 733 → 916.25px 처럼 만들 수 없는 높이가 되어 반올림으로 732 가 되고,
            // '1px 모자람' → 다시 요청을 끝없이 반복했다(실측 멈춘 상태 3초 123회, 732↔734). 실제 픽셀로 올림해 요청하면
            // 요청한 높이 이상이 항상 만들어져 다음 계산에서 멈춘다.
            const sf = window.devicePixelRatio || 1;
            getCurrentWindow()
                .setSize(new PhysicalSize(Math.round(WIN_BASE_W * sf), Math.ceil(clamped * sf)))
                .catch(() => { });
        };
        // Recompute the window-height ceiling for the window's CURRENT position.
        // The old code capped at the full screen height regardless of where the
        // window sat, so a window placed low on screen grew past the bottom edge
        // and its lower settings became unreachable (1.1.4 user report). We cap at
        // the space from the window's top to the bottom of the monitor it's on —
        // computed per-monitor so it's correct on multi-monitor / DPI-scaled
        // setups (top relative to the window's own monitor, logical px).
        const recompute = async () => {
            try {
                const win = getCurrentWindow();
                if (await win.isMinimized())
                    return;
                const [pos, mon] = await Promise.all([
                    win.outerPosition(),
                    currentMonitor(),
                ]);
                if (mon) {
                    const scale = mon.scaleFactor || 1;
                    const relTopLogical = (pos.y - mon.position.y) / scale;
                    const monHLogical = mon.size.height / scale;
                    const availBelow = monHLogical - relTopLogical - WIN_SCREEN_MARGIN;
                    maxWinHRef.current = Math.max(300, Math.min(screenMaxH(), availBelow));
                }
                else {
                    maxWinHRef.current = screenMaxH();
                }
            }
            catch {
                maxWinHRef.current = screenMaxH();
            }
            apply();
        };
        // Let the move listener trigger a recompute when the user drags the window.
        applyRef.current = recompute;
        applySizeRef.current = apply;
        const ro = new ResizeObserver(() => {
            // Coalesce bursts of resize events to one frame.
            if (raf)
                cancelAnimationFrame(raf);
            raf = requestAnimationFrame(apply);
        });
        ro.observe(el);
        // Also observe children — scrollHeight changes when descendants resize
        // (e.g. an image loading) but ResizeObserver on the card itself only
        // fires when the card's *own* box changes. A MutationObserver on the
        // subtree catches content additions that don't immediately reflect in
        // the card's box.
        const mo = new MutationObserver(() => {
            if (raf)
                cancelAnimationFrame(raf);
            raf = requestAnimationFrame(apply);
        });
        mo.observe(el, { childList: true, subtree: true, characterData: true });
        recompute();
        return () => {
            if (raf)
                cancelAnimationFrame(raf);
            ro.disconnect();
            mo.disconnect();
            applyRef.current = null;
        };
    }, []);
    // Tray icon events: left-click or "Show" menu item brings the card up.
    // "Settings" menu item brings the card up AND opens the settings panel.
    viewEffect(() => {
        const unlistenShow = listen("tray-show", () => {
            log("Frontend: tray-show event");
            showCard();
            setShowDonate(false);
            // Window size is driven by the ResizeObserver on the card; just trigger
            // re-show and let it converge once the card content settles.
            scheduleHide();
        });
        const unlistenSettings = listen("tray-settings", () => {
            log("Frontend: tray-settings event");
            showCard();
            setShowSettings(true);
            scheduleHide();
        });
        return () => {
            unlistenShow.then((fn) => fn());
            unlistenSettings.then((fn) => fn());
        };
    }, []);
    viewEffect(() => {
        log("Frontend: subscribing to hotkey-lookup");
        const unlistenPromise = listen("hotkey-lookup", async (event) => {
            const pressedAt = performance.now();
            const r = loadRegion();
            // 1.3.1 자동 조회 — 읽었을 때만 카드, 못 읽거나 오류면 아무것도 안 바꾼다(카드·지도·실패음·도움 상자·숨김 타이머 전부)
            const auto = !!event.payload.auto;
            const fromReference = referenceOpenRef.current;
            if (auto && fromReference)
                return;
            const shared = hotkeyPassthroughRef.current;
            if (!auto && shared)
                sharedPressAtRef.current = performance.now();
            let quiet = false;
            log(`Frontend: got hotkey-lookup payload=${JSON.stringify(event.payload)} region=${JSON.stringify(r)}`);
            // Ensure the OS window is visible — the user may have hidden it via
            // the X button (which calls hide_to_tray → window.hide()), in which
            // case flipping view state alone leaves the card invisible.
            const win = getCurrentWindow();
            const reveal = async () => {
                try {
                    if (!(await win.isVisible())) {
                        // Passive reveal: show WITHOUT taking focus, so ESC/Tab keep going
                        // to the game. A plain show()+setFocus() stole focus — after the
                        // card auto-hid, the next F2 made the overlay swallow the keypress
                        // until you clicked back in-game (reported on 1.1.1/1.1.2).
                        await invoke("show_overlay_passive");
                    }
                }
                catch { }
                showCard(); // bring card up + cancel any in-flight hide
                setShowSettings(false);
            };
            if (fromReference) {
                referenceOpenRef.current = false;
                setReference(null);
                setRadarActive(false);
                if (!wideModeRef.current)
                    setReferenceMap(null);
            }
            // F2는 시세 카드로. 단, 게임 스크린샷 키와 공유 중이면 지도를 띄워 둔 채 조회한다 —
            // 인벤토리 밖에서 누른 F2는 '스크린샷+지도 갱신'이 목적이라 빈 조회로 지도를 덮지 않게.
            // 공유 중이면 읽었을 때만 카드에 시세를 띄운다.
            const wasm = currentWebUi();
            const atPress = auto ? { reveal: false, loading: false }
                : fromReference ? { reveal: true, loading: true }
                    : wasm?.lookup_press(shared, radarActiveRef.current, wideModeRef.current) ?? { reveal: true, loading: true };
            if (atPress.reveal)
                await reveal();
            diag(auto ? "auto lookup" : "f2");
            // 12-02 하루 요약: als 자동 조회 시작 · alf 자동 카드가 뜨고 5초 안에 F2(자동 카드가 부족했다는 신호)
            if (auto)
                dailyAdd("als");
            else if (Date.now() - autoShownAtRef.current < 5000)
                dailyAdd("alf");
            if (!auto) {
                // 자동 조회는 키를 누른 게 아니라 관리자 권한 판단의 근거가 못 된다(F2 가 막힌 PC 에서도 자동 조회는 돈다)
                f2Reached = true;
                setAdminFirst(false); // 키가 앱에 닿았다 = 관리자 권한 문제가 아니다 → 안내는 원래 순서로
            }
            if (pipActiveRef.current && !auto)
                miniReturnRef.current = true; // 작은 지도에서 누른 조회 — 카드를 다 보면 작은 지도로
            if (!auto && !shared)
                setRadarActive(false);
            if (atPress.loading) {
                setStatus("loading");
                setError("");
            }
            // New lookup generation: invalidates any still-running older lookup
            // so its late (retried) response can't overwrite this one.
            const seq = rustUi().begin_lookup(120000);
            const body = rustUi().lookup_capture_body(r, event.payload.x, event.payload.y, getGameLang(r), shared, auto, seq);
            body.auto_game_mode = localStorage.getItem("tarkov.autoGameMode") !== "false";
            const t0 = performance.now(); // 응답 시간(하루 요약의 lat 중앙값)
            try {
                const res = await rustUi().perform_lookup(() => ENGINE_API, seq, body);
                const data = await res.json();
                takeSiteCounts(data.site);
                countLookupMeta(data);
                connFailRef.current = 0;
                sidecarPortBusyRef.current = false;
                sidecarBlockedRef.current = false;
                sidecarMissingRef.current = false; // 11-09 검토: 첫 시도만 '파일 없음'(백신 검사 중)이고 재시도로 뜬 경우 안내가 영구히 남던 것
                if (!rustUi().lookup_is_current(seq)) {
                    log("Frontend: stale lookup result discarded (newer press in flight)");
                    return;
                }
                log(`Frontend: result item_name=${data.item_name} raw="${data.raw_text}" response_ms=${Math.round(performance.now() - pressedAt)} request_ms=${Math.round(performance.now() - t0)} tooltip=${data.tooltip_wait} attempt=${data.attempt} timing=${JSON.stringify(data.timing)}`);
                if (auto && data.item_name == null) {
                    quiet = true;
                    // 12-02 자동 조회는 조회 이벤트를 보내지 않고 하루 요약으로만(alm 못 읽음) — 조회 이벤트가 저장 줄 수의 대부분이라
                    dailyAdd("alm");
                    autoMissAtRef.current = Date.now(); // 그 자리에서 0.4초 뒤 한 번 더(자동 조회 루프가 본다)
                    return;
                }
                if (auto && pipActiveRef.current)
                    miniReturnRef.current = true;
                // 같은 키로 눌러 읽지 못했으면 일반 모드에서만 지도를 열고 시세 카드는 대기 상태로 돌린다.
                if (data.item_name != null) {
                    if (!atPress.reveal) {
                        await reveal(); // 공유 키로 읽은 아이템 — 이제 카드를 띄운다
                        if (!rustUi().lookup_is_current(seq))
                            return;
                    }
                    setRadarActive(false);
                }
                const view = wasm?.lookup_target(shared && !fromReference, data.item_name != null, wideModeRef.current) ?? "result";
                if (view === "result") {
                    setResult(data);
                    setStatus("success");
                    if (data.item_name != null) {
                        markStartDoneRef.current("done");
                        pauseTourRef.current();
                    }
                }
                else {
                    setStatus("idle");
                    if (view === "map")
                        void openRadarRef.current(true, false);
                }
                // Wide-rescue matches stay OUT of history: the enlarged box can
                // read static UI captions ("BODY ARMOR", trader names…) that the
                // match chain resolves to real-looking items — letting those into
                // the recent list would push out genuine entries and a re-click
                // would "confirm" the wrong item forever.
                if (data.attempt !== "wide") {
                    setHistory(addToHistory(data));
                }
                // 공유 키로 못 읽은 누름(인벤토리 밖 스크린샷)은 실패음도 안 낸다 — 스크린샷마다 '실패' 소리가 났다
                if (loadSoundOn() && (data.item_name != null || !hotkeyPassthroughRef.current))
                    playDing(data.item_name != null);
                if (auto) {
                    // 12-02 자동 조회는 하루 요약으로만(alk 카드가 뜸) — 조회 이벤트·F2 성공률·상자 계측에는 섞지 않는다
                    dailyAdd("alk");
                    autoShownAtRef.current = Date.now();
                    return;
                }
                // Outcome telemetry (breakage detection): classify the lookup.
                // "wide_" prefix = the zoom-out rescue produced this read; without
                // it, rescue-read text silently migrates capture-miss events from
                // "empty" into "no_match" and the misread-vs-misaligned split on
                // the dashboard stops meaning anything.
                // 11-10 상자 어긋남(하루 요약): 저장된 캡처 상자가 지금 게임 모니터에 맞는지 · 어긋난 조회의 실패 수 — 4K@150 실패 가설
                // 판정용(상자는 첫 실행 때 주 모니터 바탕화면 기준). 공유 키 누름은 인벤토리 밖이 대부분이라 뺀다.
                if (!hotkeyPassthroughRef.current && Array.isArray(data.mon) && data.mon.length === 2) {
                    const fail = data.item_name == null;
                    dailyAdd("bxn");
                    if (fail)
                        dailyAdd("bxe");
                    if (boxMismatch(r.height, data.mon[0], data.mon[1])) {
                        dailyAdd("bxm");
                        if (fail)
                            dailyAdd("bxf");
                    }
                    dailySample("mh", data.mon[1]);
                    dailySample("bxh", r.height);
                }
                // 11-19 공유 키(스크린샷 키와 같은 키) 사용자도 상자를 다시 맞춘다 — 예전엔 위 통계와 같은 조건에 묶여 빠져 있었다.
                // 다시 맞출지는 상자와 게임 모니터 크기만 보므로 인벤토리 밖 누름이어도 판단이 같다.
                if (Array.isArray(data.mon) && data.mon.length === 2) {
                    saveLastMon(data.mon[0], data.mon[1]);
                    // 11-17 손대지 않은 기본 상자인데 이 게임 모니터의 기본값과 다르면 다시 맞춘다(captureHelp.refitBox — 울트라와이드 옛 상자·
                    // 주 모니터가 아닌 모니터·전체 화면 낮은 해상도). 같은 모니터에서 두 번 연속일 때만. 다음 조회부터 새 상자를 쓴다.
                    const fit = refitBox(r, DEFAULT_REGION, data.mon[0], data.mon[1]);
                    const [apply, next] = refitStreak(refitPrevRef.current, data.mon[0], data.mon[1], fit != null);
                    refitPrevRef.current = next;
                    if (apply && fit) {
                        log(`Frontend: capture box refit ${r.width}x${r.height} -> ${fit.width}x${fit.height} (monitor ${data.mon[0]}x${data.mon[1]})`);
                        dailyAdd("bxa"); // 하루 요약: 상자를 자동으로 다시 맞춘 횟수
                        setRegion((prev) => ({ ...prev, ...fit }));
                    }
                }
                // 11-19 넓은 범위 찾기(하루 요약): scn 실행 · scp 툴팁을 찾음 · sch 찾아서 읽음 · sca 상자 자동 조정.
                // scn 과 scp 의 차이 = 커서 근처에 툴팁이 없던 실패(툴팁 없는 곳에서 누름·검은 화면 캡처), scp 와 sch 의 차이 = 툴팁은 있는데 못 읽음.
                if (data.scan) {
                    dailyAdd("scn");
                    if (data.scan.found > 0)
                        dailyAdd("scp");
                    if (data.attempt === "scan")
                        dailyAdd("sch");
                    if (data.scan.over)
                        dailyAdd("sco"); // 캡처 칸이 칸 글자를 읽었는데 커서 옆 툴팁으로 바꾼 조회
                }
                if (data.item_name != null && Array.isArray(data.mon) && data.mon.length === 2) {
                    const s = data.attempt === "scan" ? data.scan : null;
                    const hit = s && s.dx != null && s.dy != null && s.w != null && s.h != null ? { dx: s.dx, dy: s.dy, w: s.w, h: s.h } : null;
                    const streak = nextScanStreak(scanStreakRef.current, `${data.mon[0]}x${data.mon[1]}`, hit);
                    scanStreakRef.current = streak;
                    const untouched = defaultScaleOf(r, DEFAULT_REGION) != null || loadScanFit() === scanFitText(r);
                    // 11-19 사용자 결정: 직접 바꾼 상자도 툴팁을 칸 밖에서 5번 연속 찾으면 옮긴다(기본 상자는 3번). '되돌리기'로 돌아간 상자는 그대로 둔다
                    const kept = loadScanFitOff() === scanFitText(r);
                    const box = streak && !kept ? scanFitBox(r, streak.hits, untouched ? SCAN_STREAK_N : SCAN_STREAK_USER) : null;
                    if (box) {
                        if (!untouched)
                            dailyAdd("scm"); // 직접 바꾼 상자를 옮긴 횟수
                        setScanMoved({ offsetX: r.offsetX, offsetY: r.offsetY, width: r.width, height: r.height });
                        log(`Frontend: capture box moved to scanned tooltip ${r.offsetX},${r.offsetY} ${r.width}x${r.height} -> ${box.offsetX},${box.offsetY} ${box.width}x${box.height}`);
                        dailyAdd("sca");
                        saveScanFit(box);
                        scanStreakRef.current = null;
                        setRegion((prev) => ({ ...prev, ...box }));
                    }
                }
                if (data.item_name == null) {
                    // "share_" = 게임 스크린샷 키와 공유 중인 누름 — 인벤토리 밖에서 누른 게 대부분이라
                    // 대시보드의 '캡처 영역 빗나감(empty)' 비율에 섞이지 않게 따로 표시
                    const pfx = (hotkeyPassthroughRef.current ? "share_" : "") + (data.attempt === "wide" ? "wide_" : "");
                    const category = wasm?.lookup_miss(data.raw_text ?? "") ?? "no_match";
                    reportEvent("lookup_nomatch", pfx + category);
                    // 스크린샷 키 공유 중엔 인벤토리 밖 누름이 대부분이라 도움 판단에서 뺀다
                    if (!hotkeyPassthroughRef.current)
                        trackF2Outcome(false, category);
                    // 11-19 실패 원인(하루 요약): 툴팁 판정 fwp 있음 · fwn 끝내 없음 · fwo 판정 꺼짐 / fbk 넓은 캡처가 새까맣다 /
                    // fwm 게임이 창 모드 · ffm 모니터를 꽉 채운 창. 빈 화면 반복 실패가 '툴팁 없는 곳에서 누름'인지 '화면을 못 찍음'인지 가른다.
                    if (!hotkeyPassthroughRef.current) {
                        const tw = data.tooltip_wait;
                        if (tw === "present" || tw === "waited_ok")
                            dailyAdd("fwp");
                        else if (tw === "waited_none")
                            dailyAdd("fwn");
                        else if (tw === "off")
                            dailyAdd("fwo");
                        if (data.scan?.blk)
                            dailyAdd("fbk");
                        if (data.scan?.wm === "win")
                            dailyAdd("fwm");
                        else if (data.scan?.wm === "full")
                            dailyAdd("ffm");
                    }
                }
                else if (overlayFleaPrices(data).primary == null && data.trader_price == null) {
                    // Matched but untradeable / no market price — send the public
                    // catalog id so the dashboard shows WHICH items (e.g. new patch
                    // items) are surfacing as priceless.
                    reportEvent("lookup_noprice", data.item_id ?? undefined);
                    trackF2Outcome(true); // 아이템은 읽었다(시세만 없음)
                }
                else {
                    trackF2Outcome(true);
                    // Tag wide-rescue successes too: without it the rescue's hit
                    // rate (and its false positives) hide inside plain "lookup" and
                    // the rescue's precision can never be measured post-release.
                    // 11-03: 성공 조회에 공개 카탈로그 아이템 id 를 붙인다 → 콘솔 '가장 많이 찾는 아이템'.
                    // OCR 원문은 여전히 안 보낸다. 확대 재시도 성공은 "wide:<id>" 로 구분 유지.
                    const okId = typeof data.item_id === "string" ? data.item_id.slice(0, 32) : "";
                    reportEvent("lookup", data.attempt === "wide" ? (okId ? `wide:${okId}` : "wide") : okId || undefined);
                    dailyLat(performance.now() - t0);
                    dailyStages(data.timing);
                    if (data.tooltip_wait === "waited_none")
                        dailyAdd("twn"); // 툴팁이 떠 있었는데 판정이 놓쳐 끝까지 기다린 성공 조회
                    if (data.tooltip_wait === "off")
                        dailyAdd("two"); // 11-09 이 PC 에선 판정이 계속 빗나가 대기를 끈 상태의 성공 조회(자가 보정)
                }
            }
            catch (e) {
                const msg = e instanceof Error ? `${e.name}: ${e.message}` : String(e);
                log(`Frontend: fetch ERROR ${msg}`);
                if (!rustUi().lookup_is_current(seq))
                    return; // stale failure — ignore
                if (auto) {
                    quiet = true;
                    return;
                }
                if (!atPress.reveal)
                    await reveal(); // 사이드카 오류는 공유 키여도 알린다
                // Human messages for the two known cases; raw error only for the
                // unexpected rest. "TypeError: Failed to fetch" terrified users —
                // it's just the sidecar (re)starting.
                if (e instanceof TypeError)
                    connFailRef.current++;
                setError(e instanceof Error && e.name === "AbortError"
                    ? T[r.lang].timeout
                    : e instanceof TypeError
                        ? sidecarErrorText(T[r.lang], sidecarDeadRef.current, sidecarMissingRef.current, connFailRef.current, sidecarBlockedRef.current, sidecarPortBusyRef.current, sidecarExitReasonRef.current)
                        : msg);
                setStatus("error");
                if (loadSoundOn())
                    playDing(false);
                // Tag transport failures so they don't inflate the SUCCESS count:
                // before this, cp949-500s and connection errors were reported as
                // plain "lookup" and the dashboard's ok/fail split was wrong.
                // 11-26 통계(원본 11-19~26): 전송 실패 174건 중 152건은 엔진이 처음 대답하기 전(앱 켠 뒤 중앙 7초)에 누른 F2 —
                // 화면엔 '켜지는 중'이 나가고 곧 성공한다. 진짜 끊김이 묻히지 않게 그건 하루 요약 fbt 로만 센다.
                if (!sidecarReadyReportedRef.current)
                    dailyAdd("fbt");
                else {
                    reportEvent("lookup", "fetch_error");
                    dailyAdd(lookupFailKey(e)); // 11-20 하루 요약: fto 시간 초과 · fcr 엔진 연결 안 됨 · fhe 엔진 HTTP 오류
                }
            }
            finally {
                // Only the CURRENT generation may end the in-flight state and
                // start the auto-hide countdown — a stale lookup's finally must
                // not hide the card under the newer lookup still running.
                if (rustUi().finish_lookup(seq)) {
                    if (!quiet)
                        scheduleHide();
                }
            }
        });
        return () => {
            unlistenPromise.then((fn) => fn());
        };
    }, []);
    // Toggle hotkey: show last result if hidden, hide if shown.
    viewEffect(() => {
        const unlisten = listen("hotkey-toggle", async () => {
            log("Frontend: hotkey-toggle");
            dailyAdd("tgl"); // 11-20 하루 요약: 카드 토글 단축키(마지막 결과 보이기·숨기기)
            toggleAtRef.current = performance.now();
            const win = getCurrentWindow();
            try {
                const visible = await win.isVisible();
                if (!visible) {
                    // Passive reveal (no focus steal) — same reason as the F2 path.
                    await invoke("show_overlay_passive");
                }
            }
            catch { }
            // Internal card visibility flip. 업데이터 함수 안에서 타이머를 걸지 않는다(브라우저 뷰가 업데이터를 다시 부를 수
            // 있어 부작용이 두 번 날 수 있다) — 거울 ref 로 다음 값을 정하고 ref 도 바로 바꿔 연타도 한 번씩 뒤집힌다.
            const show = !cardVisibleRef.current;
            diag(show ? "toggle:show" : "toggle:hide");
            if (!show && Date.now() - autoShownAtRef.current < 3000)
                dailyAdd("alq"); // 12-02 자동 카드가 뜨고 3초 안에 숨김(거슬림 신호)
            cardVisibleRef.current = show;
            userLoweredRef.current = !show;
            loweredInRaidRef.current = !show && rustUi().radar_in_raid();
            cancelHideTimer();
            setCardVisible(show);
            if (show)
                scheduleHide(); // 커서가 카드 위면 폴링이 곧 취소하고, 못 해도 숨기기 직전 확인이 막는다
        });
        return () => {
            unlisten.then((fn) => fn());
        };
    }, []);
    const fmt = (n) => n == null ? "—" : n.toLocaleString() + " ₽";
    const fmtDuration = (sec) => {
        if (!sec || sec <= 0)
            return "";
        const h = Math.floor(sec / 3600);
        const m = Math.floor((sec % 3600) / 60);
        if (h > 0 && m > 0)
            return `${h}h ${m}m`;
        if (h > 0)
            return `${h}h`;
        return `${Math.max(1, m)}m`;
    };
    const updateRegion = (key, value) => setRegion((r) => ({ ...r, [key]: value }));
    // Direct-name lookup (skips capture+OCR). Used by recent-history re-lookup.
    const lookupByName = async (name, itemId) => {
        const r = loadRegion();
        showCard();
        setStatus("loading");
        setError("");
        // Same generation/in-flight discipline as the F2 path, plus a 30s abort:
        // no OCR happens here, so a hung half-open socket (not refused — just
        // silent) would otherwise pin the card on "loading" forever.
        const seq = rustUi().begin_lookup(30000);
        const body = rustUi().lookup_manual_body(name, itemId ?? null, getGameLang(r), r.gameMode, seq);
        body.auto_game_mode = localStorage.getItem("tarkov.autoGameMode") !== "false";
        dailyAdd("man"); // 직접 입력·기록 재조회 횟수(하루 요약)
        try {
            const res = await rustUi().perform_lookup(() => ENGINE_API, seq, body);
            connFailRef.current = 0;
            sidecarPortBusyRef.current = false;
            sidecarBlockedRef.current = false;
            sidecarMissingRef.current = false; // 11-09 검토: 첫 시도만 '파일 없음'(백신 검사 중)이고 재시도로 뜬 경우 안내가 영구히 남던 것
            const data = await res.json();
            takeSiteCounts(data.site);
            countLookupMeta(data);
            if (!rustUi().lookup_is_current(seq))
                return; // stale — a newer lookup won
            setResult(data);
            setStatus("success");
            setHistory(addToHistory(data));
            if (loadSoundOn())
                playDing(data.item_name != null);
            // Same outcome telemetry as the F2 path — manual ("직접 입력") and
            // history re-lookups were previously invisible to the dashboard, which
            // under-counted real lookup volume. (Doesn't affect the activation
            // funnel: reaching this path requires a prior F2 result anyway.)
            // "manual_" prefix: a manual-input typo is NOT an OCR misread signal —
            // mixing them into the same buckets polluted the failure diagnostics.
            if (data.item_name == null) {
                reportEvent("lookup_nomatch", "manual_" + (currentWebUi()?.lookup_miss(data.raw_text ?? "") ?? "no_match"));
            }
            else if (overlayFleaPrices(data).primary == null && data.trader_price == null) {
                reportEvent("lookup_noprice", data.item_id ?? undefined);
            }
            else {
                // "manual:<id>" — 콘솔이 F2 와 수동을 나눠 세고, 아이템 순위에도 같이 들어간다
                reportEvent("lookup", typeof data.item_id === "string" ? `manual:${data.item_id.slice(0, 32)}` : "manual");
            }
        }
        catch (e) {
            const msg = e instanceof Error ? `${e.name}: ${e.message}` : String(e);
            if (!rustUi().lookup_is_current(seq))
                return; // stale failure — ignore
            // Same human-readable mapping as the F2 path (raw "Failed to fetch"
            // reads like a crash; it's just the sidecar restarting). AbortError here
            // is the 30s timer (a supersession-abort would have hit the stale-seq
            // return above), so use the 30s copy — not the 120s F2 message.
            if (e instanceof TypeError)
                connFailRef.current++;
            setError(e instanceof Error && e.name === "AbortError"
                ? t.timeoutShort
                : e instanceof TypeError
                    ? sidecarErrorText(t, sidecarDeadRef.current, sidecarMissingRef.current, connFailRef.current, sidecarBlockedRef.current, sidecarPortBusyRef.current, sidecarExitReasonRef.current)
                    : msg);
            setStatus("error");
            if (loadSoundOn())
                playDing(false);
            if (!sidecarReadyReportedRef.current)
                dailyAdd("fbt"); // 11-26 엔진이 처음 대답하기 전 — 위 F2 조회와 같은 규칙
            else {
                reportEvent("lookup", "fetch_error");
                dailyAdd(lookupFailKey(e));
            }
        }
        finally {
            if (rustUi().finish_lookup(seq)) {
                scheduleHide();
            }
        }
    };
    const onResizeHandleDown = (e) => {
        if (e.button !== 0)
            return;
        e.preventDefault();
        e.stopPropagation();
        const inReference = reference !== null;
        const inSettings = showSettings && !captureModalOpen;
        const startX = e.clientX;
        const startY = e.clientY;
        const rect = cardRef.current?.getBoundingClientRect();
        const startW = rect?.width ?? Math.round((280 * region.fontSize) / FONT_DEFAULT);
        const startH = rect?.height ?? 200;
        const settingsEl = settingsRef.current;
        const startSettingsH = settingsEl?.offsetHeight ?? 400;
        const maxH = screenMaxH() - WIN_VPAD;
        const readingLimit = wideMode ? window.innerHeight : maxWinHRef.current - WIN_VPAD;
        const clampReferenceH = (y) => Math.min(readingLimit, Math.max(REFERENCE_H_MIN, Math.round(startH + y - startY)));
        const clampW = (raw) => Math.max(CARD_W_MIN, Math.min(CARD_W_MAX, Math.round(raw)));
        const clampH = (raw) => Math.max(CARD_H_MIN, Math.min(maxH, Math.round(raw)));
        // Settings panel bounds: 200px ~ 화면에 들어가는 높이(settingsMaxH, 최대 2000). 끌기 시작할 때 한 번 잰다.
        const settingsMax = settingsMaxH();
        const clampSettingsH = (raw) => Math.max(200, Math.min(settingsMax, Math.round(raw)));
        resizingRef.current = true;
        cancelHideTimer();
        document.body.style.cursor = inReference ? "ns-resize" : "nwse-resize";
        const pointerId = e.pointerId;
        if (inReference)
            e.currentTarget.setPointerCapture(pointerId);
        // rAF-throttle the updates: pointermove can fire far faster than the
        // display refresh (gaming mice poll at 500–1000 Hz). Coalescing to one
        // update per frame keeps the drag smooth instead of flooding the browser view /
        // layout with redundant work.
        let pendingX = startX;
        let pendingY = startY;
        let moveRaf = 0;
        const flushMove = () => {
            moveRaf = 0;
            if (inReference) {
                setReferenceHeight(clampReferenceH(pendingY));
                return;
            }
            setCardWidth(clampW(startW + (pendingX - startX)));
            if (inSettings) {
                // Resize the settings scroll box directly; its ResizeObserver
                // persists the height and grows/shrinks the window to match.
                if (settingsEl)
                    settingsEl.style.height = `${clampSettingsH(startSettingsH + (pendingY - startY))}px`;
            }
            else {
                setCardHeight(clampH(startH + (pendingY - startY)));
            }
        };
        const onMove = (ev) => {
            if (ev.pointerId !== pointerId)
                return;
            pendingX = ev.clientX;
            pendingY = ev.clientY;
            if (!moveRaf)
                moveRaf = requestAnimationFrame(flushMove);
        };
        const onUp = (ev) => {
            if (ev.pointerId !== pointerId)
                return;
            window.removeEventListener("pointermove", onMove);
            window.removeEventListener("pointerup", onUp);
            window.removeEventListener("pointercancel", onUp);
            if (moveRaf)
                cancelAnimationFrame(moveRaf);
            resizingRef.current = false;
            document.body.style.cursor = "";
            const finalX = ev.type === "pointercancel" ? pendingX : ev.clientX;
            const finalY = ev.type === "pointercancel" ? pendingY : ev.clientY;
            if (inReference) {
                const height = clampReferenceH(finalY);
                setReferenceHeight(height);
                try {
                    localStorage.setItem(REFERENCE_HEIGHT_KEY, String(height));
                }
                catch { }
                return;
            }
            // Apply final exact values synchronously (the last rAF may not have
            // flushed the very last move before pointerup).
            const finalW = clampW(startW + (finalX - startX));
            setCardWidth(finalW);
            try {
                localStorage.setItem(CARD_WIDTH_KEY, String(finalW));
            }
            catch { }
            if (inSettings) {
                if (settingsEl?.closest(".overlay.wide:not(.stack)"))
                    return;
                const finalSH = clampSettingsH(startSettingsH + (finalY - startY));
                if (settingsEl)
                    settingsEl.style.height = `${finalSH}px`;
                try {
                    localStorage.setItem(SETTINGS_HEIGHT_KEY, String(finalSH));
                }
                catch { }
            }
            else {
                const finalH = clampH(startH + (finalY - startY));
                setCardHeight(finalH);
                try {
                    localStorage.setItem(CARD_HEIGHT_KEY, String(finalH));
                }
                catch { }
            }
            scheduleHide();
        };
        window.addEventListener("pointermove", onMove);
        window.addEventListener("pointerup", onUp);
        window.addEventListener("pointercancel", onUp);
    };
    // 11-07 머리글 끌기를 직접 처리. Tauri 의 data-tauri-drag-region(drag.js)은 mousedown detail===2(더블클릭)에
    // internal_toggle_maximize 를 걸고, 그 명령은 resizable 이면 maximizable 과 무관하게 창을 최대화한다 → 나란히 모드에서
    // 머리글을 두 번 누르면 창이 모니터 크기로 커졌다가(최대화) 크기 기억 로직·복원에 되돌아와 '커졌다 바로 줄어드는' 현상.
    // 첫 클릭(detail 1)만 끌기, 더블클릭은 아무것도 안 함. 머리글 안 버튼·입력칸은 제외.
    const openReference = (entry) => {
        showCard();
        setShowSettings(false);
        setCaptureModalOpen(false);
        setHistoryVisible(false);
        setReference(entry ?? "search");
    };
    const openMapReference = (entry) => {
        openReference(entry && entry !== "raid" && entry.kind === "quest" ? { ...entry, mode: mapMode } : entry);
    };
    viewEffect(() => {
        if (!IS_MAIN_WINDOW)
            return;
        const unlisten = listen("mini-reference-quest", ({ payload }) => {
            if (!companionOnRef.current || typeof payload !== "string" || !payload)
                return;
            openReference({ kind: "quest", id: payload, mode: mapModeRef.current });
            invoke("show_overlay_passive").catch(() => { });
        });
        return () => { unlisten.then((stop) => stop()); };
    }, []);
    const handleReference = (action) => {
        switch (action.kind) {
            case "close":
                setReference(null);
                break;
            case "wiki": {
                try {
                    const url = new URL(action.url);
                    if (url.origin === "https://escapefromtarkov.fandom.com" && url.pathname.startsWith("/wiki/")) {
                        void openUrl(url.href).catch((err) => log("reference wiki: " + String(err)));
                    }
                }
                catch { }
                break;
            }
            case "map":
            case "map_overview": {
                const map = action.kind === "map" ? action.location.map : action.map;
                setReference(null);
                setReferenceMap({ map, point: action.kind === "map" ? action.location : undefined });
                if (action.kind === "map_overview" || radarData?.map?.id !== map)
                    radarMapRef.current = map;
                if (wideMode) {
                    showCard();
                    void loadRadar();
                }
                else {
                    void openRadar(false);
                }
                break;
            }
            case "prices":
                setReference(null);
                setRadarActive(false);
                void lookupByName(action.name, action.id);
                break;
        }
    };
    const handleOverlayHeader = (action) => {
        switch (action) {
            case "drag":
                void getCurrentWindow().startDragging().catch((err) => log(`header drag failed: ${String(err)}`));
                break;
            case "reset":
                if (wideModeRef.current)
                    void resetWideRect();
                else
                    resetCardSize();
                break;
            case "history":
                setReference(null);
                setHistoryVisible((visible) => {
                    if (!visible) {
                        setShowSettings(false);
                        setShowDonate(false);
                        dailyAdd("hist");
                    }
                    return !visible;
                });
                break;
            case "radar":
                setReference(null);
                if (radarActive) {
                    setReferenceMap(null);
                    setRadarActive(false);
                }
                else
                    void openRadar(false);
                break;
            case "reference":
                if (reference)
                    setReference(null);
                else
                    openReference();
                break;
            case "wide":
                toggleWide();
                break;
            case "settings":
                setReference(null);
                setShowSettings((shown) => {
                    if (shown)
                        setShowDonate(false);
                    else
                        setHistoryVisible(false);
                    return !shown;
                });
                break;
            case "hide":
                setReference(null);
                // Close settings and calibration before hiding so their preview loop also stops.
                setCardVisible(false);
                userLoweredRef.current = true;
                loweredInRaidRef.current = rustUi().radar_in_raid();
                setShowSettings(false);
                setCaptureModalOpen(false);
                if (showInTaskbar) {
                    dailyAdd("tbm");
                    window.setTimeout(() => invoke("hide_to_taskbar").catch(() => { }), 180);
                }
                else {
                    hideToTray();
                }
                break;
        }
    };
    const handleOverlayNotice = (action) => {
        switch (action.kind) {
            case "downloads":
                openDownloads();
                break;
            case "announcement_shown":
                if (!announceShownRef.current) {
                    announceShownRef.current = true;
                    dailyAdd("ans");
                }
                break;
            case "admin_shown":
                if (!adminShownRef.current) {
                    adminShownRef.current = true;
                    reportEvent("help", action.first ? "admin:first" : "admin:shown");
                }
                break;
            case "accept_consent":
                localStorage.setItem(STATS_NOTICE_KEY, "true");
                setStatsNoticeShown(true);
                break;
            case "relaunch":
                reportEvent("help", "admin:relaunch");
                void invoke("relaunch_as_admin").catch((error) => log(`relaunch_as_admin failed: ${String(error)}`));
                break;
            case "dismiss_admin":
                localStorage.setItem(ADMIN_BANNER_DISMISS_KEY, "true");
                setAdminDismissed(true);
                break;
            case "reply":
                ackDevReply(action.id);
                break;
            case "announcement_link":
                if (action.url.startsWith("https://tarkov.aquapado.com/")) {
                    void openUrl(action.url).catch((error) => log(`announce: openUrl failed — ${String(error)}`));
                }
                break;
            case "dismiss_announcement":
                setRemoteAnnounce(null);
                break;
        }
    };
    const resetCardSize = () => {
        if (reference) {
            setReferenceHeight(null);
            try {
                localStorage.removeItem(REFERENCE_HEIGHT_KEY);
            }
            catch { }
            return;
        }
        // Width resets in every mode (the handle drives width everywhere).
        setCardWidth(null);
        try {
            localStorage.removeItem(CARD_WIDTH_KEY);
        }
        catch { }
        if (showSettings && !captureModalOpen) {
            // Settings mode: the vertical axis controls the settings panel, so
            // reset that back to its CSS default (clear inline height + key).
            if (settingsRef.current)
                settingsRef.current.style.height = "";
            try {
                localStorage.removeItem(SETTINGS_HEIGHT_KEY);
            }
            catch { }
        }
        else {
            setCardHeight(null);
            try {
                localStorage.removeItem(CARD_HEIGHT_KEY);
            }
            catch { }
        }
    };
    // Full-name hover tooltip. The native `title` attribute renders the label at
    // the OS cursor hotspot, so the cursor itself covered the name (1.1.4 user
    // report). This replaces it with a fixed-position label offset UP-right of
    // the cursor. It must live OUTSIDE .card: .card's `backdrop-filter` makes it
    // a containing block AND clips via overflow, which would trap/clip a fixed
    // child. Driven by event delegation — any descendant carrying data-fullname
    // shows its value.
    const [hoverTip, setHoverTip] = viewState(null);
    const hoverElRef = viewRef(null);
    const onCardMouseMove = (e) => {
        const el = e.target?.closest?.("[data-fullname]");
        // Anchor to the hovered element (not the cursor): only re-render when the
        // target changes, and the label sits ABOVE the name so the cursor never
        // covers it. getBoundingClientRect is viewport-relative = fixed coords.
        if (el === hoverElRef.current)
            return;
        hoverElRef.current = el;
        const text = el?.dataset.fullname;
        if (el && text) {
            const r = el.getBoundingClientRect();
            setHoverTip({ text, x: r.left, y: r.top });
        }
        else {
            setHoverTip(null);
        }
    };
    const miniOn = pipActive && !detachedRadar;
    const viewedRadar = referenceMap && radarData?.map_source === "manual" && radarData.map?.id === referenceMap.map
        ? { ...radarData, shot: null, targets: radarData.targets.map((target) => ({ ...target, dist: null, rel: null, dy: null })) }
        : radarData;
    // 지도가 열려 있으면 카드 폭을 지도 크기 + 카드 안쪽 여백(14×2 + 테두리 2)에 맞춰 넓힌다(사용자가 더 넓혔으면 그대로)
    // 설정이 열려 있으면 최소 360px — 긴 라벨·셀렉트·버튼 묶음이 좁은 카드에서 서로 밀어내지 않게(11-02 점검)
    // 미니맵 모드는 지도 크기 그대로(카드 기본 폭·사용자가 넓힌 폭 무시 — '어느 선 이하로 안 줄어든다' 피드백)
    const cardW = miniOn ? `${miniSize}px` : `${Math.min(CARD_W_MAX, Math.max(cardWidth ?? Math.round((280 * region.fontSize) / FONT_DEFAULT), cardRadar && !showSettings ? (radarWidth > 0 ? radarWidth : radarSize) + 30 : 0, showSettings ? 360 : 0, reference && !wideMode ? 410 : 0))}px`;
    const overlayClasses = currentWebUi()?.overlay_classes(wideMode, wideMapSide, portrait, pipActive, dodging, wideSettling) ?? "overlay";
    const fleaPrices = overlayFleaPrices(result);
    const priceTier = result?.item_name
        ? itemPriceColorTier(fleaPrices.primary, result.trader_price, result.width, result.height)
        : null;
    return (element("div", { className: overlayClasses + (pipActive && peek.hidden ? " peeked" : ""),
        // 세로 창 + 지도 위(피드백 #62): 카드를 대상 목록 띠 왼쪽에 놓는 데 쓰는 값(App.css .map-top.portrait)
        style: wideMode ? { ["--wide-card-w"]: cardW, ["--side-h"]: sideH ? `${sideH}px` : undefined } : undefined },
        (fleaSaleToast || rstToast) && element("div", { className: "rst-toast", role: "status" }, fleaSaleToast || rstToast),
        hoverTip && (element("div", { className: "hover-fullname", style: {
                left: Math.max(4, Math.min(hoverTip.x, window.innerWidth - 228)),
                top: Math.max(4, hoverTip.y - 26),
            } }, hoverTip.text)),
        element("div", { ref: cardRef, className: `card${cardVisible ? "" : " card-hidden"}${pinned ? " card-pinned" : ""}${miniOn ? " card-mini" : ""}${reference ? " reference-open" : ""}`, style: {
                "--card-fs": `${region.fontSize}px`,
                width: cardW,
                "--reference-height": reference && referenceHeight != null ? `${referenceHeight}px` : undefined,
                // Explicit height only when the user dragged one AND we're in the
                // plain price-card view; otherwise auto (content height, capped by
                // max-height in CSS). Settings/capture-modal must not inherit the
                // card-height override — they size themselves and the window-resize
                // observer ignores the override in those modes too (kept in sync).
                ...(cardHeight != null && !wideMode && !showSettings && !captureModalOpen && !radarActive && !reference
                    ? { height: `${cardHeight}px`, maxHeight: `${cardHeight}px` }
                    : {}),
                // Auto-hide already handles the full 0→opacity transition via
                // .card-hidden. We only dim while visible so the fade-out can
                // still drop to 0 without fighting the user's preference.
                // 지도가 열려 있으면 최소 90% — 점·이름표가 게임 화면에 묻히지 않게(사용자 설정은 그대로 둔다)
                // 미니맵 모드는 하한 없이 사용자 설정 그대로(게임 화면 위에 얹는 용도) — 지도 그림만 따로 '지도 불투명도'로 조절
                // 11-05: 카드 전체 opacity 대신 줄마다(--card-op, App.css) — 부모가 투명하면 자식을 더 진하게 못 해서,
                // 설정 버튼·설정의 두 불투명도 줄은 최소 50% 로 남겨 다시 찾을 수 있게(사용자 요청). 숨김(.card-hidden)은 카드 전체 opacity 0 그대로
                ["--card-op"]: String((radarActive && !miniOn ? Math.max(region.opacity, RADAR_MIN_OPACITY) : region.opacity) / 100),
                // Background-only opacity: fades the dark panel behind the text
                // (consumed by .card's background rgba), text/icons stay opaque.
                ["--card-bg-alpha"]: String(region.bgOpacity / 100),
            }, onMouseEnter: () => {
                mouseOverCardRef.current = true;
                cancelHideTimer();
            }, onMouseMove: onCardMouseMove, onMouseLeave: () => {
                mouseOverCardRef.current = false;
                hoverElRef.current = null;
                setHoverTip(null);
                if (!recordingHotkey)
                    scheduleHide();
            } },
            element(WasmPanel, { name: "overlay-header", data: {
                    t: panelStrings(t, ["hdr"], [
                        "title", "history", "radarOpen", "wideModeBtn", "settings", "pinnedBadgeTitle",
                        "hideToTaskbarTitle", "hideToTrayTitle", "refTitle",
                    ]),
                    labels: startCard, hotkey: formatHotkeyLabel(hotkey, t), mouseHotkey: isMouseHotkey(hotkey),
                    wide: wideMode, radar: radarActive, reference: Boolean(reference), pinned, taskbar: showInTaskbar,
                }, onAction: handleOverlayHeader }),
            reference && element(WasmPanel, { name: "reference", key: typeof reference === "string" ? reference : `${reference.kind}:${reference.id}:${reference.mode ?? ""}`, data: {
                    t: panelStrings(t, ["ref", "radarPrep", "radarSide"], ["radarSwitch", "radarKey", "radarFlare", "radarItem", "radarPaid", "radarCoop", "radarNoBag", "radarClimb", "radarTime"]),
                    engine: ENGINE_API, lang: dataLang(region.lang),
                    mode: (typeof reference === "object" ? reference.mode : undefined) ?? sharedQuestMode,
                    initial: typeof reference === "string" ? null : reference,
                    initial_raid: reference === "raid",
                    initial_map: radarData?.map?.id ?? null,
                }, onAction: handleReference }),
            maintenance && element("div", { className: "maintenance-popup", role: "status" }, element("span", null, getRemoteAnnouncementText(region.lang, maintenance)), element("button", { type: "button", onClick: () => setMaintenance(null), title: t.dismiss }, "×")),
            element(WasmPanel, { name: "overlay-notices", data: {
                    t: panelStrings(t, ["forcedUpdate", "statsConsent", "admin", "devReply"], [
                        "announceOpenLink", "dismiss", "updateOpenPage", "relaunchAsAdmin",
                    ]),
                    version: APP_VERSION, minimumVersion: forcedMinVersion || null,
                    adminNeeded: !!adminInfo && adminInfo.is_admin === false && !adminDismissed, adminFirst,
                    consentNeeded: !statsNoticeShown, announcement: announcementText || null,
                    reply: devReplies.length > 0 ? { id: devReplies[0].n, text: devReplies[0].text, message: devReplies[0].msg } : null,
                }, onAction: handleOverlayNotice }),
            historyVisible && (element(WasmPanel, { name: "history", data: {
                    t: panelStrings(t, ["history"], ["clear", "clearHistory"]),
                    entries: history.map(({ ts, result, raw_text }) => ({
                        ts, itemId: result.item_id, name: result.item_name, shortName: result.short_name,
                        raw: raw_text, price: overlayFleaPrices(result).primary ?? result.trader_price,
                    })),
                }, onAction: (event) => {
                    if (event.kind === "clear") {
                        clearHistory();
                        setHistory([]);
                    }
                    else {
                        if (event.name)
                            lookupByName(event.name, event.id);
                        setHistoryVisible(false);
                    }
                } })),
            showSettings && !captureModalOpen && (element("div", { className: "settings", ref: settingsRef },
                element("details", { className: "radar-help" },
                    element("summary", null, t.setupTitle),
                    element(SetupCheck, { t: t }),
                    element(SafetyNote, { t: t })),
                element("button", { className: "reset-btn manual-btn", title: t.manualHint, onClick: () => {
                        reportEvent("help", "manual:settings");
                        openGuide(region.lang, "manual/");
                    } },
                    element(Icon, { name: "book" }),
                    " ",
                    t.manualBtn),
                element("button", { className: "reset-btn manual-btn", onClick: () => {
                        reportEvent("help", "tour:replay");
                        setShowSettings(false);
                        setRadarActive(false);
                        setTourStep(0);
                    } }, t.tourReplay),
                element("div", { className: "support-note" }, t.supportNote),
                element("div", { className: "settings-row settings-feedback-row" },
                    element("button", { className: "reset-btn feedback-btn", onClick: () => {
                            if (!showFeedback)
                                dailyAdd("fb");
                            setShowFeedback((s) => !s);
                            setFeedbackStatus("idle");
                            setShowDonate(false);
                        } },
                        element(Icon, { name: "mail" }),
                        " ",
                        t.feedback),
                    element("button", { className: "reset-btn status-btn", onClick: () => {
                            dailyAdd("stb"); // 하루 요약: 아래 줄 '서비스 상태' 누름
                            openStatusPage(region.lang, "status_bar");
                        }, title: t.statusPageHint },
                        element(Icon, { name: "globe" }),
                        " ",
                        t.statusPage),
                    element("button", { className: "reset-btn donate-btn", onClick: () => {
                            if (!showDonate) {
                                dailyAdd("don");
                                // 11-06 후원 창 사용 횟수: 열 때 기본 탭까지(금액·결제 정보는 없음)
                                reportEvent("donate", `open:${donateTab}`);
                            }
                            setShowDonate((s) => !s);
                            setDonateCopied(false);
                            setShowFeedback(false);
                        }, title: t.donateTitle },
                        element(Icon, { name: "heart" }),
                        " ",
                        t.donate)),
                showFeedback && (element("div", { className: "feedback-panel" },
                    element("textarea", { className: "feedback-textarea", value: feedbackText, onChange: (e) => setFeedbackText(e.target.value), onPaste: (e) => {
                            // Pasting a screenshot (Win+Shift+S → Ctrl+V) attaches it.
                            const item = Array.from(e.clipboardData.items).find((it) => it.type.startsWith("image/"));
                            const blob = item?.getAsFile();
                            if (blob) {
                                e.preventDefault();
                                compressImage(blob)
                                    .then(setFeedbackImage)
                                    .catch((err) => {
                                    log(`feedback: image paste failed — ${String(err)}`);
                                    dailyAdd("fbf"); // 11-20 하루 요약: 사진 첨부 실패
                                });
                            }
                        }, placeholder: t.feedbackPlaceholder, rows: 4, maxLength: 4000, disabled: feedbackStatus === "sending" }),
                    element("div", { className: "feedback-attach-row" },
                        feedbackImage ? (element("div", { className: "feedback-thumb" },
                            element("img", { src: feedbackImage, alt: "" }),
                            element("button", { className: "feedback-thumb-x", title: t.feedbackImageRemove, onClick: () => setFeedbackImage(null) }, "\u2715"))) : (element("label", { className: "feedback-attach-label" },
                            element(Icon, { name: "paperclip" }),
                            " ",
                            t.feedbackAttachImage,
                            element("input", { type: "file", accept: "image/*", style: { display: "none" }, onChange: (e) => {
                                    const f = e.target.files?.[0];
                                    if (f)
                                        compressImage(f)
                                            .then(setFeedbackImage)
                                            .catch((err) => {
                                            log(`feedback: image pick failed — ${String(err)}`);
                                            dailyAdd("fbf");
                                        });
                                    e.target.value = "";
                                } }))),
                        element("label", { className: "feedback-attach-label", title: t.feedbackDiagHint },
                            element("input", { type: "checkbox", checked: feedbackDiag, onChange: (e) => {
                                    setFeedbackDiag(e.target.checked);
                                    try {
                                        localStorage.setItem(FEEDBACK_DIAG_KEY, e.target.checked ? "1" : "0");
                                    }
                                    catch { }
                                } }),
                            " ",
                            t.feedbackDiag)),
                    element("div", { className: "feedback-diag-note" }, t.feedbackDiagNote),
                    element("div", { className: "feedback-actions" },
                        element("span", { className: `feedback-status${feedbackStatus === "error" || feedbackStatus === "empty" ? " error" : ""}${feedbackStatus === "sent" ? " sent" : ""}` },
                            feedbackStatus === "sending" && t.feedbackSending,
                            feedbackStatus === "sent" && element(fragment, null,
                                element(Icon, { name: "check" }),
                                " ",
                                t.feedbackSuccess),
                            feedbackStatus === "error" && t.feedbackError,
                            feedbackStatus === "empty" && t.feedbackEmpty),
                        element("button", { className: "reset-btn feedback-send-btn", disabled: feedbackStatus === "sending", onClick: async () => {
                                const msg = feedbackText.trim();
                                if (!msg) {
                                    setFeedbackStatus("empty");
                                    dailyAdd("fbz"); // 11-20 하루 요약: 빈 글로 보내기를 누름
                                    return;
                                }
                                setFeedbackStatus("sending");
                                try {
                                    await submitFeedback(feedbackDiag ? msg + "\n\n" + (await buildDiag(3990 - msg.length)) : msg, feedbackImage);
                                    // 11-10 통계: 보낸 피드백 중 진단 정보·스크린샷을 붙인 비율(fbs 보냄 · fbd 진단 · fbi 사진)
                                    dailyAdd("fbs");
                                    if (feedbackDiag)
                                        dailyAdd("fbd");
                                    if (feedbackImage)
                                        dailyAdd("fbi");
                                    setFeedbackStatus("sent");
                                    setFeedbackText("");
                                    setFeedbackImage(null);
                                    // Auto-close shortly after a successful send.
                                    window.setTimeout(() => {
                                        setShowFeedback(false);
                                        setFeedbackStatus("idle");
                                    }, 1500);
                                }
                                catch (err) {
                                    log(`feedback: submit failed — ${String(err)}`);
                                    setFeedbackStatus("error");
                                    dailyAdd("fbe"); // 11-20 하루 요약: 피드백 보내기 실패
                                }
                            } }, t.feedbackSend)),
                    element("button", { className: "feedback-mail-link", onClick: () => sendFeedback(region.lang), title: `mailto:${FEEDBACK_EMAIL}` },
                        t.feedbackOr,
                        " ",
                        t.feedbackAltMail))),
                showDonate && (() => {
                    const activeUrl = donateTab === "kakao" ? KAKAOPAY_URL : PAYPAL_URL;
                    const activeHint = donateTab === "kakao" ? t.donateScanHint : t.donatePaypalHint;
                    return (element("div", { className: "donate-panel" },
                        element("div", { className: "donate-tabs", role: "tablist" },
                            element("button", { role: "tab", "aria-selected": donateTab === "kakao", className: `donate-tab${donateTab === "kakao" ? " active" : ""}`, onClick: () => {
                                    if (donateTab !== "kakao")
                                        reportEvent("donate", "tab:kakao");
                                    setDonateTab("kakao");
                                    setDonateCopied(false);
                                } }, t.donateTabKakao),
                            element("button", { role: "tab", "aria-selected": donateTab === "paypal", className: `donate-tab${donateTab === "paypal" ? " active" : ""}`, onClick: () => {
                                    if (donateTab !== "paypal")
                                        reportEvent("donate", "tab:paypal");
                                    setDonateTab("paypal");
                                    setDonateCopied(false);
                                } }, t.donateTabPaypal)),
                        element("div", { className: "donate-hint" }, activeHint),
                        element("div", { className: "donate-qr" },
                            element("img", { src: donateTab === "kakao" ? "donate-kakao.svg" : "donate-paypal.svg", width: 140, height: 140, alt: activeUrl })),
                        element("div", { className: "donate-url" }, activeUrl),
                        element("div", { className: "donate-actions" },
                            donateTab === "paypal" && (element("button", { className: "reset-btn", onClick: () => {
                                    reportEvent("donate", "paypal_open");
                                    openUrl(activeUrl).catch((e) => log(`donate: openUrl failed — ${String(e)}`));
                                } }, t.donateOpen)),
                            element("button", { className: "reset-btn", onClick: () => {
                                    reportEvent("donate", `copy:${donateTab}`);
                                    navigator.clipboard
                                        .writeText(activeUrl)
                                        .then(() => {
                                        setDonateCopied(true);
                                        window.setTimeout(() => setDonateCopied(false), 1500);
                                    })
                                        .catch((e) => log(`donate: clipboard failed — ${String(e)}`));
                                } }, donateCopied ? t.donateCopied : t.donateCopyUrl),
                            element("button", { className: "reset-btn", onClick: () => setShowDonate(false) }, t.donateClose))));
                })(),
                element("div", { className: "settings-section-header" }, t.generalSection),
                element("div", { className: "settings-row" },
                    element("label", null, t.language),
                    element("select", { value: region.lang, onChange: (e) => updateRegion("lang", e.target.value) },
                        element("option", { value: "ko" }, "\uD55C\uAD6D\uC5B4"),
                        element("option", { value: "en" }, "English"),
                        element("option", { value: "ru" }, "\u0420\u0443\u0441\u0441\u043A\u0438\u0439"),
                        element("option", { value: "zh" }, "\u7B80\u4F53\u4E2D\u6587"))),
                element("div", { className: "settings-row", title: t.gameLanguageHint },
                    element("label", null, t.gameLanguage),
                    element("select", { value: getGameLang(region), onChange: (e) => updateRegion("gameLang", e.target.value) },
                        element("option", { value: "ko" }, "\uD55C\uAD6D\uC5B4"),
                        element("option", { value: "en" }, "English"),
                        element("option", { value: "ru" }, "\u0420\u0443\u0441\u0441\u043A\u0438\u0439"))),
                element("div", { className: "settings-sub" }, t.subGameLanguage),
                element("div", { className: "settings-row" },
                    element("label", null, t.gameMode),
                    element("select", { value: region.gameMode, onChange: (e) => {
                            const mode = e.target.value;
                            if (result?.live_game_mode && mode !== result.live_game_mode) setModeFollowing(false);
                            setAutoSwitch(null);
                            updateRegion("gameMode", mode);
                        } },
                        element("option", { value: "regular" }, t.gameModePvp),
                        element("option", { value: "pve" }, t.gameModePve),
                        element("option", { value: "pvp-season" }, t.gameModeSeason))),
                element("div", { className: "settings-row", title: t.autoModeSub },
                    element("label", null, t.autoModeLabel),
                    element("input", { type: "checkbox", checked: autoMode, onChange: (e) => setModeFollowing(e.target.checked) })),
                element("div", { className: "settings-row", title: t.playerLevelHint },
                    element("label", { htmlFor: "player-level-input" }, t.playerLevel),
                    element("input", { id: "player-level-input", className: "player-level-input", type: "number", min: PLAYER_LEVEL_MIN, max: PLAYER_LEVEL_MAX, placeholder: "1\u201379", value: playerLevelDraft, onChange: (e) => updatePlayerLevelInput(e.target.value), onBlur: commitPlayerLevelBlur })),
                element("div", { className: "settings-row" },
                    element("label", null, t.sound),
                    element("input", { type: "checkbox", checked: soundOn, onChange: (e) => setSoundOn(e.target.checked) })),
                PRICE_ALARM_ON && (element(fragment, null,
                    element("div", { className: "settings-row", title: t.subAlarm },
                        element("label", null, t.alarmOn),
                        element("input", { type: "checkbox", checked: alarmOn, onChange: (e) => setAlarmOn(e.target.checked) })),
                    element("div", { className: "settings-sub" }, t.subAlarm))),
                PRICE_ALARM_ON && alarmOn && (element(AlarmList, { alarms: alarms.filter((a) => a.mode === region.gameMode), t: t, onDelete: (a) => putAlarms(removeAlarm(alarms, a.id, a.mode)), onSet: (a, dir, price) => putAlarms(upsertAlarm(alarms, { id: a.id, name: a.name, mode: a.mode, dir, price }, a.last ?? null)) })),
                element("div", { className: "settings-row", title: t.subTraderRst },
                    element("label", null, t.traderRstOn),
                    element("input", { type: "checkbox", checked: rstOn, onChange: (e) => setRstOn(e.target.checked) })),
                element("div", { className: "settings-sub" }, t.subTraderRst),
                rstOn && (element(fragment, null,
                    element("div", { className: "settings-row" },
                        element("label", { htmlFor: "rst-lead" }, t.traderRstLead),
                        element("select", { id: "rst-lead", value: rstLead, onChange: (e) => setRstLead(Number(e.target.value)) }, RST_LEADS.map((m) => (element("option", { key: m, value: m }, t.traderRstLeadMin.replace("{m}", String(m))))))),
                    element("div", { className: "settings-sub" }, t.traderRstPickHint),
                    element("div", { className: "rst-traders" }, (rstList.length ? rstList : rstTraders.map((k) => ({ key: k, name: k, reset: 0 })))
                        .slice()
                        .sort((a, b) => a.name.localeCompare(b.name))
                        .map((r) => {
                        const on = rstTraders.includes(r.key);
                        return (element("button", { key: r.key, type: "button", className: `rst-chip${on ? " on" : ""}`, "aria-pressed": on, title: on ? t.traderRstChipOn : t.traderRstChipOff, onClick: () => setRstTraders((cur) => (cur.includes(r.key) ? cur.filter((k) => k !== r.key) : [...cur, r.key])) },
                            on ? "🔔" : "🔕",
                            " ",
                            r.name));
                    })))),
                element("div", { className: "settings-row", title: t.autoHideHint },
                    element("label", null, t.autoHideToggle),
                    element("input", { type: "checkbox", checked: region.autoHide, onChange: (e) => updateRegion("autoHide", e.target.checked) })),
                element("div", { className: "settings-sub" }, t.subAutoHide),
                element("div", { className: "settings-row", title: t.hoverDodgeHint },
                    element("label", null, t.hoverDodge),
                    element("input", { type: "checkbox", checked: hoverDodge, onChange: (e) => setHoverDodge(e.target.checked) })),
                element("div", { className: "settings-sub" }, t.subHoverDodge),
                hoverDodge && (element("div", { className: "settings-row", title: t.hoverDodgeModHint },
                    element("label", null, t.hoverDodgeMod),
                    element("select", { value: hoverDodgeMod, onChange: (e) => setHoverDodgeMod(e.target.value) },
                        element("option", { value: "ctrl" }, "Ctrl"),
                        element("option", { value: "shift" }, "Shift"),
                        element("option", { value: "alt" }, "Alt"),
                        element("option", { value: "none" }, t.hoverDodgeModNone)))),
                element("div", { className: "settings-row" },
                    element("label", null, t.hideDelay),
                    element("input", { type: "number", min: "1", max: "60", disabled: !region.autoHide, value: region.hideDelaySec, onChange: (e) => updateRegion("hideDelaySec", Math.max(1, Math.min(60, parseInt(e.target.value) || 1))) })),
                element("div", { className: "settings-row", title: t.pinHint },
                    element("label", null,
                        element(Icon, { name: "pin" }),
                        " ",
                        t.pinWindow),
                    element("input", { type: "checkbox", checked: pinned, onChange: (e) => {
                            setPinned(e.target.checked);
                            if (e.target.checked)
                                dailyAdd("pin");
                        } })),
                element("div", { className: "settings-row", title: t.showInTaskbarHint },
                    element("label", null, t.showInTaskbar),
                    element("input", { type: "checkbox", checked: showInTaskbar, onChange: (e) => setShowInTaskbar(e.target.checked) })),
                element("div", { className: "settings-section-header" }, t.inputSection),
                element("div", { className: "settings-row" },
                    element("label", null, t.hotkey),
                    element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((r) => (r === "lookup" ? null : "lookup")), title: t.hotkeyHint }, recordingTarget === "lookup"
                        ? hotkeyConflict
                            ? t.hotkeyConflict
                            : t.recordingHotkey
                        : element(fragment, null,
                            isMouseHotkey(hotkey) && element(Icon, { name: "mouse" }),
                            " ",
                            formatHotkeyLabel(hotkey, t)))),
                element("div", { className: "settings-row", title: t.autoLookupHint },
                    element("label", null, t.autoLookup),
                    element("input", { type: "checkbox", checked: autoLookup, onChange: (e) => setAutoLookup(e.target.checked) })),
                element("div", { className: "settings-sub" }, t.subAutoLookup),
                element("div", { className: "settings-row", title: t.autoHotkeyHint },
                    element("label", null, t.autoHotkey),
                    element("span", { className: "auto-hk" },
                        element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((r) => (r === "auto" ? null : "auto")), title: t.autoHotkeyHint }, recordingTarget === "auto"
                            ? hotkeyConflict
                                ? t.hotkeyConflict
                                : t.recordingHotkey
                            : autoHotkey
                                ? element(fragment, null,
                                    isMouseHotkey(autoHotkey) && element(Icon, { name: "mouse" }),
                                    " ",
                                    formatHotkeyLabel(autoHotkey, t))
                                : t.autoHotkeyNone),
                        autoHotkey && recordingTarget !== "auto" && (element("button", { className: "reset-btn", onClick: () => setAutoHotkey("") }, t.autoHotkeyClear)))),
                element("div", { className: "settings-sub" }, autoHotkeyFailed ? t.floorHotkeyFail : t.autoHotkeyHint),
                element("ul", { className: "settings-sub auto-how" },
                    element("li", null, t.autoHow1),
                    element("li", null, t.autoHow2),
                    element("li", null, t.autoHow3.replace("{key}", formatHotkeyLabel(hotkey, t)))),
                autoLookup && autoTipOff && element("div", { className: "settings-sub auto-off" }, t.autoTipOff.replace("{key}", formatHotkeyLabel(hotkey, t))),
                element("div", { className: "settings-row" },
                    element("label", null, t.toggleHotkey),
                    element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((r) => (r === "toggle" ? null : "toggle")), title: t.toggleHotkeyHint }, recordingTarget === "toggle"
                        ? hotkeyConflict
                            ? t.hotkeyConflict
                            : t.recordingHotkey
                        : element(fragment, null,
                            isMouseHotkey(toggleHotkey) && element(Icon, { name: "mouse" }),
                            " ",
                            formatHotkeyLabel(toggleHotkey, t)))),
                element("div", { className: "settings-row" },
                    element("label", { htmlFor: "flea-hotkey" }, t.fleaHotkey),
                    element("button", { id: "flea-hotkey", type: "button", className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((target) => target === "flea" ? null : "flea"), title: t.fleaHotkeyHint }, recordingTarget === "flea" ? (hotkeyConflict ? t.hotkeyConflict : t.recordingHotkey) : fleaHotkey)),
                element("div", { className: "settings-sub" }, fleaHotkeyFailed ? t.fleaHotkeyFailed : t.fleaHotkeyHint),
                element("div", { className: "settings-row" },
                    element("label", { htmlFor: "flea-price-gap" }, t.fleaPriceGap),
                    element("input", { id: "flea-price-gap", type: "number", min: 0, max: 100, step: 1, value: fleaPriceGap, onChange: (e) => {
                            const value = e.target.valueAsNumber;
                            if (Number.isInteger(value)) setFleaPriceGap(Math.max(0, Math.min(100, value)));
                        } })),
                element("div", { className: "settings-sub" }, t.fleaPriceGapHint),
                fleaSaleStatus && element("div", { className: "settings-sub" }, fleaSaleStatus),
                element("div", { className: "settings-row", title: t.floorHotkeyHint },
                    element("label", { htmlFor: "floor-hotkey" }, t.floorHotkey),
                    element("select", { id: "floor-hotkey", value: floorHotkey, onChange: (e) => {
                            const v = e.target.value;
                            setFloorHotkey(v);
                            try {
                                localStorage.setItem(FLOOR_HOTKEY_KEY, v);
                            }
                            catch { }
                        } },
                        element("option", { value: "" }, t.floorHotkeyOff),
                        Object.entries(FLOOR_HOTKEYS).map(([id, k]) => (element("option", { key: id, value: id, disabled: [k.up, k.down].some((key) => normalizeHotkey(key) === normalizeHotkey(fleaHotkey)) }, k.label))))),
                element("div", { className: "settings-sub" }, floorHotkeyFailed ? t.floorHotkeyFail : t.floorHotkeyHint),
                element("div", { className: "settings-row", title: t.hotkeyPassthroughHint },
                    element("label", null, t.hotkeyPassthrough),
                    element("input", { type: "checkbox", checked: hotkeyPassthrough, onChange: (e) => setHotkeyPassthrough(e.target.checked) })),
                element("div", { className: "settings-hint" }, hotkeyPassthrough ? t.hotkeyPassthroughOn.replace("{key}", formatHotkeyLabel(hotkey, t)) : t.hotkeyPassthroughHint),
                element(WasmPanel, { name: "map-settings", data: {
                        t: panelStrings(t, ["wideMode", "wideMapSide", "radarMini", "radarSetting", "radarFolder", "radarPrune"], ["mapSection", "subWideMode", "subRadarSetting", "radarNoFolder"]),
                        wide: wideMode, wideSide: wideMapSide, miniSnap, miniAutoHide, miniWithWide, radarEnabled,
                        folder: radarFolder, folderMessage: radarFolderMsg,
                    }, onAction: handleMapSettings }),
                element("div", { className: "settings-row", title: wideMode ? t.mapWindowWideNote : t.mapWindowHint },
                    element("label", null, t.mapWindow),
                    element("input", { type: "checkbox", checked: detachedMap, onChange: (event) => {
                            const enabled = event.target.checked;
                            localStorage.setItem("tarkov.radar.detached", String(enabled));
                            setDetachedMap(enabled);
                        } })),
                element(WasmPanel, { name: "screenshot-settings", data: {
                        t: panelStrings(t, ["radarAutoShot", "radarManualShot"], ["radarShotKeysFailed"]),
                        status: autoShot, saving: screenshotKeysSaving, failed: screenshotKeysFailed,
                    }, onAction: (action) => {
                        if (action.kind === "toggle")
                            return toggleAutoShot();
                        if (action.kind === "set_keys")
                            return saveScreenshotKeys(action.key, action.manual_key);
                    } }),
                element("div", { className: "settings-row", title: t.peekKeyHint },
                    element("label", null, t.peekKey),
                    element("span", { className: "auto-hk" },
                        element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((value) => value === "peek" ? null : "peek") }, recordingTarget === "peek" ? (hotkeyConflict ? t.hotkeyConflict : t.recordingHotkey) : peekKey ? formatHotkeyLabel(peekKey, t) : t.autoHotkeyNone),
                        peekKey && element("button", { className: "reset-btn", onClick: () => setPeekKey("") }, t.autoHotkeyClear))),
                peekKey && element("div", { className: "settings-row" }, element("label", null, t.peekMode), element("select", { value: peekMode, onChange: (e) => setPeekMode(e.target.value) }, element("option", { value: "hold" }, t.peekHold), element("option", { value: "toggle" }, t.peekToggle))),
                peekFailed && element("div", { className: "settings-sub keep" }, t.peekFail),
                element("div", { className: "settings-row", title: t.miniHotkeyHint },
                    element("label", null, t.miniHotkey),
                    element("span", { className: "auto-hk" },
                        element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setRecordingTarget((value) => value === "mini" ? null : "mini") }, recordingTarget === "mini" ? (hotkeyConflict ? t.hotkeyConflict : t.recordingHotkey) : miniHotkey ? formatHotkeyLabel(miniHotkey, t) : t.autoHotkeyNone),
                        miniHotkey && element("button", { className: "reset-btn", onClick: () => setMiniHotkey("") }, t.autoHotkeyClear))),
                miniHotkeyFailed && element("div", { className: "settings-sub keep" }, t.peekFail),
                element(MapShareSettings, { t: t, on: mapShareOn, closed: mapShareClosed === true, onToggle: (v) => {
                        reportEvent("help", v ? "mapshare:on" : "mapshare:off"); // 11-10 통계: 설정에서 바꾼 것
                        setMapShareOn(v);
                        // 11-17 설정에서 직접 정했으면 묻는 창을 더 띄우지 않는다 — 안 그러면 창이 남아 '싫어요'가 방금 고른 값을 뒤집었다
                        if (!mapShareAsked) {
                            setMapShareAsked(true);
                            try {
                                localStorage.setItem(MAP_SHARE_ASKED_KEY, "1");
                            }
                            catch { }
                        }
                    } }),
                (() => {
                    const labels = {
                        buyFor: t.displayBuyFor, bartersFor: t.displayBartersFor, bartersUsing: t.displayBartersUsing,
                        craftsFor: t.displayCraftsFor, craftsUsing: t.displayCraftsUsing, gunsmith: t.gunsmithTitle,
                        hideoutNeeds: t.displayHideoutNeeds, ammoMatrix: t.displayAmmoMatrix, quests: t.displayQuests,
                    };
                    const switches = {
                        buyFor: "showBuyFor", bartersFor: "showBartersFor", bartersUsing: "showBartersUsing",
                        craftsFor: "showCraftsFor", craftsUsing: "showCraftsUsing",
                        hideoutNeeds: "showHideoutNeeds", ammoMatrix: "showAmmoMatrix", quests: "showQuests",
                    };
                    const rows = [
                        { label: t.detailsOpenDefault, hint: t.detailsOpenHint, control: { key: "detailsOpenDefault", checked: !!region.detailsOpenDefault } },
                        ...[
                            ["showLootTier", t.displayLootTier], ["showSellAdvice", t.displaySellAdvice],
                        ].map(([key, label]) => ({ label, hint: null, control: { key, checked: !!region[key] } })),
                    ];
                    const order = region.sectionOrder.map((id) => {
                        const key = switches[id];
                        return { id, label: labels[id], note: id === "gunsmith" ? t.blockWithQuests : null, control: key ? { key, checked: !!region[key] } : null };
                    });
                    return element(WasmPanel, { name: "display-settings", data: {
                            t: panelStrings(t, ["display", "opacity", "bgOpacity"], ["fontSize", "moveUp", "moveDown"]),
                            font: region.fontSize, fontOptions: cardFontOptions(), opacity: region.opacity, backgroundOpacity: region.bgOpacity, rows, order,
                        }, onAction: (event) => {
                            if (event.kind === "number")
                                updateRegion(event.key, event.value);
                            else if (event.kind === "move")
                                moveSection(event.id, event.direction);
                            else
                                updateRegion(event.key, event.checked);
                        } });
                })(),
                element("div", { className: "settings-section-header" }, t.questSyncSection),
                element("div", { className: "settings-row" },
                    element("label", { title: t.questDisplayModeHint }, t.questDisplayMode),
                    element("select", { value: questDisplayModeSetting, onChange: (e) => {
                            const raw = e.target.value;
                            const v = raw === "pvp" ? "pvp" : raw === "season" ? "season" : raw === "pve" ? "pve" : "follow";
                            setQuestDisplayModeSetting(v);
                            localStorage.setItem(QUEST_DISPLAY_MODE_KEY, v);
                        } },
                        element("option", { value: "follow" },
                            t.questDisplayModeFollow,
                            " (",
                            followedQuestMode === "season" ? t.gameModeSeason : followedQuestMode.toUpperCase(),
                            ")"),
                        element("option", { value: "pve" }, "PVE"),
                        element("option", { value: "pvp" }, "PVP"),
                        element("option", { value: "season" }, t.gameModeSeason))),
                element("div", { className: "settings-row" },
                    element("label", { title: t.questSyncEnableHint }, t.questSyncEnable),
                    element("input", { type: "checkbox", checked: questStatus?.enabled ?? true, disabled: questStatus == null, onChange: (e) => setQuestEnabled(e.target.checked) })),
                element("div", { className: "settings-sub" }, t.subQuestSync),
                element(QuestScreenshotImport, { mode: questDisplayMode, t: t, onImported: () => {
                        void fetchQuestStatus();
                        if (radarActive)
                            void loadRadar();
                    } }),
                element("div", { className: "settings-row" },
                    element("label", { title: t.factionHint }, t.factionLabel),
                    element("select", { value: region.faction, onChange: (e) => updateRegion("faction", e.target.value) },
                        element("option", { value: "auto" }, (() => {
                            const d = questStatus?.faction_by_mode?.[questDisplayMode];
                            return d ? t.factionAutoDetected.replace("{f}", d) : t.factionAutoUnknown;
                        })()),
                        element("option", { value: "BEAR" }, "BEAR"),
                        element("option", { value: "USEC" }, "USEC"))),
                element("div", { className: "settings-sub" }, t.subFaction),
                questStatus == null && (element("div", { className: "settings-row" },
                    element("label", null, t.questSyncStatus),
                    element("span", { className: "quest-sync-warn" }, t.questSyncLoading))),
                questStatus && (element(fragment, null,
                    element("div", { className: "settings-row" },
                        element("label", null, t.questSyncStatus),
                        element("span", { className: questStatus.effective_path_valid
                                ? "quest-sync-ok"
                                : "quest-sync-warn" },
                            element(Icon, { name: questStatus.effective_path_valid ? "check" : "warn" }),
                            " ",
                            questStatus.effective_path_valid
                                ? questStatus.counts_by_mode
                                    ? `PVP ${questStatus.counts_by_mode.pvp.completed}${t.questSyncCountCompletedShort}·${questStatus.counts_by_mode.pvp.started}${t.questSyncCountStartedShort} / PVE ${questStatus.counts_by_mode.pve.completed}${t.questSyncCountCompletedShort}·${questStatus.counts_by_mode.pve.started}${t.questSyncCountStartedShort}${questStatus.counts_by_mode.season && questStatus.counts_by_mode.season.completed + questStatus.counts_by_mode.season.started > 0 ? ` / ${t.gameModeSeason} ${questStatus.counts_by_mode.season.completed}${t.questSyncCountCompletedShort}·${questStatus.counts_by_mode.season.started}${t.questSyncCountStartedShort}` : ""}`
                                    : `${questStatus.completed_count} ${t.questSyncCompleted} / ${questStatus.started_count} ${t.questSyncStarted}`
                                : t.questSyncPathMissing)),
                    element("div", { className: "settings-row" },
                        element("label", { title: t.guideOpenHint }, t.guideOpen),
                        element("button", { type: "button", className: "reset-btn", onClick: () => void openGuideWithProgress(), title: t.guideOpenHint }, t.guideOpenBtn)),
                    element("div", { className: "settings-sub" }, t.subGuideOpen),
                    element("div", { className: "settings-row settings-row-stack" },
                        element("label", { title: t.questSyncPathHint }, t.questSyncPath),
                        element("div", { className: "quest-path-row" },
                            element("input", { type: "text", className: "quest-path-input", placeholder: questStatus.auto_detected_path ?? t.questSyncPathAuto, value: questPathInput, onChange: (e) => setQuestPathInput(e.target.value), onBlur: () => {
                                    // Commit on blur so the user can type freely without
                                    // every keystroke triggering a backend call.
                                    if (questPathInput !== (questStatus.install_path ?? "")) {
                                        submitQuestPath(questPathInput);
                                    }
                                } }),
                            element("button", { className: "reset-btn", onClick: () => {
                                    setQuestPathInput("");
                                    submitQuestPath("");
                                }, title: t.questSyncPathAutoHint }, t.questSyncPathAutoBtn),
                            element("button", { className: "reset-btn", onClick: async () => {
                                    const picked = await openFolderDialog({
                                        directory: true,
                                        multiple: false,
                                        title: t.questSyncPath,
                                        defaultPath: questPathInput ||
                                            questStatus.install_path ||
                                            questStatus.auto_detected_path ||
                                            undefined,
                                    });
                                    // openFolderDialog returns null on cancel — leave the
                                    // input untouched in that case so the user doesn't
                                    // accidentally wipe a working path by escaping.
                                    if (typeof picked === "string" && picked) {
                                        setQuestPathInput(picked);
                                        submitQuestPath(picked);
                                    }
                                }, title: t.questSyncPathBrowseHint }, t.questSyncPathBrowseBtn))),
                    element("div", { className: "settings-row" },
                        element("label", { title: t.questCompletedDisplayHint }, t.questCompletedDisplay),
                        element("select", { value: region.completedQuestDisplay, onChange: (e) => updateRegion("completedQuestDisplay", e.target.value) },
                            element("option", { value: "dim" }, t.questCompletedDim),
                            element("option", { value: "hide" }, t.questCompletedHide))),
                    element(RepeatableTasks, { key: questDisplayMode, lang: region.lang, gameMode: questDisplayMode,
                        maps: viewedRadar?.maps, item: result, onChanged: () => void loadRadarRef.current() }),
                    element("div", { className: "settings-row" },
                        element("label", { title: t.questSyncResetHint }, t.questSyncReset),
                        element("div", { className: "quest-path-row" },
                            element("button", { className: "reset-btn", onClick: () => resetQuestState("pvp"), title: t.questSyncResetPvpHint }, t.questSyncResetPvpBtn),
                            element("button", { className: "reset-btn", onClick: () => resetQuestState("pve"), title: t.questSyncResetPveHint }, t.questSyncResetPveBtn),
                            element("button", { className: "reset-btn", onClick: () => resetQuestState("season"), title: t.questSyncResetSeasonHint }, t.questSyncResetSeasonBtn),
                            element("button", { className: "reset-btn", onClick: () => resetQuestState(), title: t.questSyncResetAllHint }, t.questSyncResetBtn))),
                    element("div", { className: "settings-row" },
                        element("label", { title: t.questWipeResetHint }, t.questWipeReset),
                        element("div", { className: "quest-path-row" },
                            element("select", { value: wipeScope, onChange: (e) => setWipeScope(e.target.value), "aria-label": t.questWipeReset },
                                element("option", { value: "pvp" }, t.questSyncResetPvpBtn),
                                element("option", { value: "pve" }, t.questSyncResetPveBtn),
                                element("option", { value: "season" }, t.questSyncResetSeasonBtn),
                                element("option", { value: "all" }, t.questSyncResetBtn)),
                            element("button", { className: "reset-btn exit-btn", onClick: () => wipeResetQuests(wipeScope === "all" ? undefined : wipeScope), title: t.questWipeResetHint },
                                element(Icon, { name: "warn" }),
                                " ",
                                t.questWipeResetBtn))))),
                element(WasmPanel, { name: "hideout-levels", data: { t: panelStrings(t, ["hideout"]), stations: hideoutStations, levels: hideoutLevels, management: hideoutMgmtLevel }, onAction: (event) => {
                        if (event.kind === "station")
                            updateHideoutLevel(event.id, event.level);
                        else if (event.kind === "management")
                            updateHideoutMgmtLevel(event.level);
                        else
                            resetHideoutLevels();
                    } }),
                element("div", { className: "settings-section-header" }, t.captureSection),
                element("div", { className: "settings-row" },
                    element("label", null, t.captureRegion),
                    element("button", { className: "reset-btn hotkey-rec-btn", onClick: () => setCaptureModalOpen(true), title: t.captureRegionConfigureHint }, t.captureRegionConfigure)),
                element("div", { className: "settings-row" },
                    element("label", { title: t.windowRecoverHint }, t.windowRecover),
                    element("button", { className: "reset-btn", onClick: async () => {
                            // Snap the overlay to the primary monitor's top-left
                            // area. Works as a panic-button when a previously-saved
                            // position lands on a disconnected secondary display.
                            try {
                                const mon = await primaryMonitor();
                                if (!mon)
                                    return;
                                const win = getCurrentWindow();
                                const x = mon.position.x + 40;
                                const y = mon.position.y + 40;
                                await win.setPosition(new PhysicalPosition(x, y));
                                localStorage.setItem(POSITION_KEY, JSON.stringify({ x, y }));
                                await win.show();
                                await win.setFocus();
                            }
                            catch (e) {
                                log(`recover position failed: ${String(e)}`);
                            }
                        } }, t.windowRecoverBtn)),
                element("div", { className: "settings-section-header" }, t.infoSection),
                element("div", { className: "settings-row", title: t.statsToggleHint },
                    element("label", null, t.statsToggle),
                    element("input", { type: "checkbox", checked: statsEnabled, onChange: (e) => {
                            const enabled = e.target.checked;
                            rustUi().telemetry_set_enabled(enabled);
                            setStatsEnabled(enabled);
                        } })),
                element("div", { className: "settings-row" },
                    element("label", null,
                        t.update,
                        element("span", { className: "settings-hint-inline" },
                            " v",
                            APP_VERSION)),
                    element("button", { className: "reset-btn", onClick: openDownloads }, t.updateOpenPage)),
                element(ForkUpdates, { lang: region.lang, offer: forkUpdate }),
                element("div", { className: "copyright" },
                    element("div", { className: "copyright-line" }, t.copyright),
                    element("div", { className: "copyright-line copyright-sub" }, t.copyrightLine2),
                    element("div", { className: "copyright-line copyright-sub" }, t.copyrightLine3),
                    element("div", { className: "copyright-line copyright-sub" }, t.copyrightLine4),
                    element("div", { className: "copyright-line copyright-sub" }, t.copyrightLine5)))),
            captureModalOpen && (() => {
                const slider = (key, min, max) => ({ key, label: t[key], min, max, value: region[key] });
                return element(WasmPanel, { name: "capture", data: {
                        t: panelStrings(t, ["capture", "previewAnchor", "legend", "groundCapture", "autoScale"], ["opacityClickHint", "reset"]),
                        anchor: previewAnchorMode,
                        primary: [
                            slider("offsetX", -sliderBounds.offsetMaxX, sliderBounds.offsetMaxX),
                            slider("offsetY", -sliderBounds.offsetMaxY, sliderBounds.offsetMaxY),
                            slider("width", 50, sliderBounds.widthMax),
                            slider("height", 20, sliderBounds.heightMax),
                        ],
                        ground: [
                            slider("groundOffsetX", -sliderBounds.offsetMaxX, sliderBounds.offsetMaxX),
                            slider("groundOffsetY", -sliderBounds.offsetMaxY, sliderBounds.offsetMaxY),
                            slider("groundWidth", 50, sliderBounds.widthMax),
                            slider("groundHeight", 20, sliderBounds.heightMax),
                        ],
                    }, onAction: async (action) => {
                        switch (action.kind) {
                            case "close":
                                setCaptureModalOpen(false);
                                break;
                            case "anchor":
                                setPreviewAnchorMode(action.value);
                                localStorage.setItem(PREVIEW_ANCHOR_KEY, action.value);
                                break;
                            case "region":
                                updateRegion(action.key, action.value);
                                break;
                            case "reset_primary":
                                await resetCaptureBox("primary");
                                break;
                            case "reset_ground":
                                await resetCaptureBox("ground");
                                break;
                            case "auto_scale": {
                                const scaled = await applyMonitorScaling(true);
                                if (scaled)
                                    setRegion(scaled);
                                break;
                            }
                        }
                    } });
            })(),
            !showSettings && (tourStep !== null || tourPaused !== null) && (() => {
                const step = tourStep === null ? null : TOUR[tourStep];
                const key = formatHotkeyLabel(hotkey, t);
                const copy = (part, id) => (t[`tour${part}_${id}`] ?? "").split("{key}").join(key);
                return element(WasmPanel, { name: "tour", data: {
                        t: panelStrings(t, ["tour"], ["startManual"]),
                        step: step && { index: tourStep, count: TOUR.length, title: copy("T", step.id), body: copy("B", step.id), arrow: step.sel ? Boolean(step.open) : null },
                    }, onAction: (action) => {
                        switch (action) {
                            case "skip":
                                if (tourStep !== null)
                                    endTour(`skip:${tourStep}`);
                                break;
                            case "previous":
                                if (tourStep !== null)
                                    setTourStep(tourStep - 1);
                                break;
                            case "next":
                                if (tourStep !== null)
                                    setTourStep(tourStep + 1);
                                break;
                            case "finish":
                                endTour("done");
                                break;
                            case "manual":
                                reportEvent("help", "tour:manual");
                                openGuide(region.lang, "manual/");
                                break;
                            case "dismiss":
                                reportEvent("help", "tour:lookup_stop");
                                setTourPaused(null);
                                break;
                            case "resume": {
                                if (tourPaused === null)
                                    break;
                                reportEvent("help", "tour:resume");
                                const at = Math.max(tourPaused, TOUR.findIndex((s) => s.id === "f2") + 1);
                                setTourPaused(null);
                                tourStepRef.current = at;
                                setTourStep(at);
                                break;
                            }
                        }
                    } });
            })(),
            !showSettings && cardRadar && (element(RadarPanel, { party: party, partyRecommendations, data: viewedRadar, loading: radarLoading, t: t, lang: region.lang, showScav: radarShowScav, onToggleScav: (v) => {
                    setRadarShowScav(v);
                    localStorage.setItem(RADAR_SCAV_KEY, String(v));
                }, onPickMap: (id) => {
                    setReferenceMap(null);
                    radarMapRef.current = id;
                    void loadRadar();
                }, story: radarStory, onPickStory: pickRadarStory,
                onClose: () => { setReferenceMap(null); setRadarActive(false); }, size: radarSize, mini: miniOn, onMini: pickRadarMini, miniSize: miniSize, onMiniSize: pickMiniSize, mapAlpha: mapAlpha, onMapAlpha: pickMapAlpha, textScale: mapTextScale, onTextScale: pickMapTextScale, dragRegion: !pinned, highlightKey: keyLocks ? result?.item_id ?? null : null, keySpawnGroups, keyPins: displayedKeyPins, onUnpinKey: removeKeyPin, referencePoint: referencePoint, onReference: openMapReference, onSize: (px) => {
                    setRadarSize(px);
                    try {
                        localStorage.setItem(RADAR_SIZE_KEY, String(px));
                    }
                    catch { }
                }, width: radarWidth, onWidth: (px) => {
                    setRadarWidth(px);
                    try {
                        localStorage.setItem(RADAR_WIDTH_KEY, String(px));
                    }
                    catch { }
                }, autoShot: autoShot, onToggleAutoShot: toggleAutoShot })),
            !showSettings && !radarActive && tourStep === null && status === "idle" && !startCard && (element(fragment, null,
                element("div", { className: "hint" }, t.hintIdle),
                element("div", { className: "player-level-inline" },
                    element("label", { htmlFor: "player-level-idle", title: t.playerLevelHint },
                        t.playerLevelShort,
                        ":"),
                    element("input", { id: "player-level-idle", className: "player-level-input", type: "number", min: PLAYER_LEVEL_MIN, max: PLAYER_LEVEL_MAX, placeholder: "1\u201379", value: playerLevelDraft, onChange: (e) => updatePlayerLevelInput(e.target.value), onBlur: commitPlayerLevelBlur })))),
            !showSettings && !radarActive && tourStep === null && status === "idle" && startCard && (element("div", { className: "start-card" },
                element("div", { className: "start-title" }, t.startTitle),
                element("div", { className: "start-row" },
                    element("span", { className: "start-key" }, formatHotkeyLabel(hotkey, t)),
                    element("span", null, t.startF2)),
                element("div", { className: "start-row" },
                    element("span", { className: "start-key" }, "PrtScn"),
                    element("span", null, t.startShot)),
                element("div", { className: "start-row" },
                    element("span", { className: "start-key" },
                        element(Icon, { name: "gear" })),
                    element("span", null, t.startSettings)),
                element("div", { className: "start-actions" },
                    element("button", { className: "reset-btn start-manual", onClick: () => {
                            reportEvent("help", "start:manual");
                            openGuide(region.lang, "manual/");
                        } },
                        element(Icon, { name: "book" }),
                        " ",
                        t.startManual),
                    element("button", { className: "reset-btn start-gotit", onClick: () => markStartDone("got_it") }, t.startGotIt)))),
            !showSettings && !radarActive && tourStep === null && status === "loading" && (element("div", { className: "hint loading-hint" },
                element("span", { className: "loading-spinner", "aria-hidden": "true" }),
                element("span", null, t.hintLoading),
                element("div", { className: "hint-sub" }, t.hintFirstLoad))),
            !showSettings && !radarActive && status === "error" && (element("div", { className: "error" },
                element(Icon, { name: "warn" }),
                " ",
                error,
                " ",
                (error === t.sidecarMissing || error === t.sidecarDead || error.startsWith(t.connError)) && (element("button", { className: "status-link", onClick: () => openGuide(region.lang, "manual/#trouble") }, t.troubleHelp)),
                element("button", { className: "status-link", onClick: () => {
                        dailyAdd("ste"); // 하루 요약: 오류 안내의 '서비스 상태 확인' 누름
                        const why = error === t.sidecarMissing ? "sidecarMissing" : error === t.sidecarDead ? "sidecarDead" : error.startsWith(t.connError) ? "connError" : "other";
                        openStatusPage(region.lang, "status_err", why);
                    }, title: t.statusPageHint }, t.statusPageCheck))),
            !showSettings && !cardRadar && (tourStep === null || result?.item_name == null) && status === "success" && result && (element("div", { className: priceTier ? `result price-${priceTier}` : "result" },
                element("div", { className: "item-row" },
                    result.icon && (element("img", { className: "item-icon", src: result.icon, alt: "", loading: "lazy", onError: (e) => {
                            e.currentTarget.style.display =
                                "none";
                        } })),
                    element("div", { className: "item-name", "data-fullname": result.item_name ?? undefined }, result.item_name ??
                        (result.raw_text.trim() ? `(${t.noMatch}) "${result.raw_text}"` : `(${t.noMatch})`)),
                    result.item_id && (element("button", { type: "button", className: "wiki-btn", title: t.refTitle, "aria-label": t.refTitle, onClick: () => openReference({ kind: "item", id: result.item_id }) },
                        element("svg", { className: "ui-icon", viewBox: "0 0 16 16", "aria-hidden": "true" },
                            element("circle", { cx: "6.8", cy: "6.8", r: "4.3" }),
                            element("path", { d: "m10 10 4 4" })))),
                    (() => {
                        // 11-04: 위키 대신 우리 가이드로. 가이드에 아이템별 페이지는 없으므로 아이템을 다루는 목록
                        // 페이지로 보내고 검색칸을 채운다(?q= — 한글·영문 이름 모두 걸림). 가이드가 다루지 않는
                        // 아이템만 위키로 남긴다.
                        // 11-16: 가이드에 아이템 사전(/guide/item/?id=)이 생겨, 목록 페이지에 없는 아이템은 위키 대신 사전으로.
                        // 위키는 아이템 id 를 모를 때만 남는다(사전은 id 로 찾는다).
                        if (!result.item_name)
                            return null;
                        // 원본 번역에 제어 문자가 섞인 이름이 있다(예: "CPU \bfan 쿨러") — 가이드 검색이 안 걸리므로 빼고 넘긴다
                        const q = encodeURIComponent(result.item_name.replace(/[\u0000-\u001f\u007f]/g, "").replace(/\s+/g, " ").trim());
                        // 가이드가 빌드 때 내보낸 '행이 있는 아이템' 목록(item-pages.json)으로만 판단한다 —
                        // 필요 아이템 페이지는 택일 목표를 빼고 모으므로 퀘스트에 쓰인다고 다 있지 않다(11-04 실측: 이스크라)
                        // 11-19 통계: 앱에서 가이드로 가는 사람이 가장 많이 찾는 것이 열쇠 → 목록 검색(?q=) 대신 상세로 바로.
                        // 열쇠는 열쇠 상세(/guide/key/<slug>/ — 여는 곳·퀘스트·구하는 곳), 목록 행이 있는 아이템은 아이템 사전 상세.
                        // 슬러그를 모르면(옛 시세 목록) 예전처럼 목록 검색. ?q= 가 사이트 검색 통계에 섞이던 것도 줄어든다.
                        const slug = result.slug && /^[a-z0-9-]{1,120}$/.test(result.slug) ? result.slug : null;
                        const guidePath = result.guide_page === "keys" ? (slug ? `key/${slug}/` : `keys/?q=${q}`)
                            : result.guide_page === "items" ? (result.item_id ? `item/?id=${encodeURIComponent(result.item_id)}` : `items/?q=${q}`)
                                : result.guide_page === "usage" && result.item_id ? `untradeable/#u-${result.item_id}`
                                    : null;
                        if (guidePath) {
                            return (element("button", { className: "wiki-btn", "data-href": guideUrl(region.lang, guidePath), title: t.guideLink, "aria-label": t.guideLink, onClick: () => {
                                    if (guidePath.startsWith("key/"))
                                        stat("gdk"); // 11-19 하루 요약: 카드에서 열쇠 상세를 연 횟수
                                    openGuide(region.lang, guidePath);
                                } },
                                element(Icon, { name: "book" })));
                        }
                        if (result.item_id) {
                            const dictPath = `item/?id=${encodeURIComponent(result.item_id)}`;
                            return (element("button", { className: "wiki-btn", "data-href": guideUrl(region.lang, dictPath), title: t.dictLink, "aria-label": t.dictLink, onClick: () => {
                                    stat("dic"); // 11-16 하루 요약: 아이템 사전을 연 횟수(가이드 전체 gd 에도 같이 센다)
                                    openGuide(region.lang, dictPath);
                                } },
                                element(Icon, { name: "book" })));
                        }
                        return result.wiki ? (element("button", { className: "wiki-btn", "data-href": result.wiki, title: t.wikiLink, "aria-label": t.wikiLink, onClick: () => (stat("wk"), openUrl(result.wiki)).catch((e) => log(`wiki: openUrl failed — ${String(e)}`)) },
                            element(Icon, { name: "book" }))) : null;
                    })()),
                !result.item_name && !result.raw_text.trim() && (element("div", { className: "hint" }, t.emptyCaptureHint)),
                !result.item_name &&
                    result.raw_text.trim() &&
                    result.attempt === "wide" && (element("div", { className: "hint" }, t.wideCaptureHint)),
                seasonMissing && (element("div", { className: "price-modehint" },
                    t.seasonMissingHint,
                    " ",
                    ["regular", "pve"].map((g) => (element("button", { key: g, type: "button", className: "reset-btn", onClick: () => {
                            updateRegion("gameMode", g);
                            setModeHintSwitched(g);
                            dailyAdd(g === "pve" ? "ssv" : "ssp"); // 시즌 멈춤 안내와 같은 키(바꾼 모드)
                        } }, t.modeMismatchSwitch.replace("{mode}", g === "pve" ? t.gameModePve : t.gameModePvp)))),
                    element("button", { type: "button", className: "price-modehint-x", "aria-label": "\u2715", onClick: () => {
                            setSeasonHintClosed(true);
                            dailyAdd("ssx");
                        } }, "\u2715"))),
                !seasonMissing && !result.item_name && result.raw_text.trim() && result.attempt !== "wide" && (element("div", { className: "hint" }, currentWebUi()?.lookup_unexamined(result.raw_text ?? "") ? t.unexaminedHint : t.noMatchHint)),
                !result.item_name && result.catalog_refreshing && (element("div", { className: "hint" }, t.catalogRefreshingHint)),
                !result.item_name && result.raw_text.trim() && result.game_updated_hours != null && (element("div", { className: "hint" }, t.recentPatchHint.replace("{h}", String(result.game_updated_hours)))),
                !result.item_name && captureHelp && (element("div", { className: "capture-help", role: "status" },
                    element("div", { className: "capture-help-title" },
                        element(Icon, { name: "warn" }),
                        " ",
                        captureHelp.mode === "tip" ? t.tipHelpTitle : t.captureHelpTitle),
                    element("div", { className: "capture-help-body" }, captureHelp.mode === "tip"
                        ? t.tipHelpBody
                        : t.captureHelpBody.replace("{res}", `${Math.round((window.screen?.width ?? 0) * (window.devicePixelRatio || 1))}×${Math.round((window.screen?.height ?? 0) * (window.devicePixelRatio || 1))} · ${Math.round((window.devicePixelRatio || 1) * 100)}%`)),
                    captureHelp.scaled && element("div", { className: "capture-help-done" }, t.captureHelpScaled),
                    element("div", { className: "capture-help-actions" },
                        !(captureHelp.mode === "tip" && helpActionsRef.current >= 3) && (element(fragment, null,
                            element("button", { className: "reset-btn update-btn", onClick: () => {
                                    reportEvent("help", "capture");
                                    noteHelpAction("capture");
                                    setShowSettings(true);
                                    setCaptureModalOpen(true);
                                } }, t.captureHelpOpen),
                            element("button", { className: "reset-btn", onClick: async () => {
                                    reportEvent("help", "autoscale");
                                    noteHelpAction("autoscale");
                                    const r = await applyMonitorScaling(true);
                                    if (r)
                                        setRegion(r);
                                    setCaptureHelp((h) => (h ? { ...h, scaled: true } : h));
                                }, title: t.autoScaleHint }, t.autoScaleToMonitor))),
                        element("button", { className: "reset-btn", onClick: () => {
                                reportEvent("help", "manual:help");
                                noteHelpAction("manual");
                                openGuide(region.lang, "manual/#f-read");
                            } }, t.captureHelpManual),
                        element("button", { className: "settings-btn", onClick: () => {
                                reportEvent("help", "dismiss");
                                try {
                                    localStorage.setItem(CAPTURE_HELP_DISMISS_KEY, String(Date.now()));
                                }
                                catch { }
                                setCaptureHelp(null);
                            }, title: t.dismiss },
                            element(Icon, { name: "x" }))))),
                scanMoved && (element("div", { className: "hint scan-moved" },
                    t.scanMovedText,
                    " ",
                    element("button", { className: "link-btn", onClick: () => {
                            dailyAdd("scu"); // 자동 조정을 되돌린 횟수
                            try {
                                localStorage.setItem(SCAN_FIT_OFF_KEY, scanFitText(scanMoved));
                                localStorage.removeItem(SCAN_FIT_KEY);
                            }
                            catch { }
                            scanStreakRef.current = null;
                            setRegion((prev) => ({ ...prev, ...scanMoved }));
                            setScanMoved(null);
                        } }, t.scanMovedUndo),
                    " ",
                    element("button", { className: "link-btn", onClick: () => setScanMoved(null) }, t.dismiss))),
                keySpawns && element("div", { className: "key-locks key-spawns" },
                    element("span", null, keySpawns.reason === "no_coords" ? t.keySpawnsNone : t.keySpawnsTitle),
                    keySpawns.reason !== "no_coords" && element(fragment, null,
                        ...(keySpawns.map && keySpawns.spawns.length ? [element("button", { key: keySpawns.map.id, className: "link-btn", onClick: () => showKeyMap(keySpawns.map.id) }, `${keySpawns.map.name} · ${keySpawns.spawns.length}`)] : []),
                        ...keySpawns.others.map((map) => element("button", { key: map.id, className: "link-btn", onClick: () => showKeyMap(map.id) }, `${map.name} · ${map.n}`)),
                        element("button", { type: "button", className: "link-btn", onClick: () => {
                                const pinned = keyPins.some((pin) => pin.id === keySpawns.item_id);
                                if (pinned) removeKeyPin(keySpawns.item_id);
                                else saveKeyPins([...keyPins, { id: keySpawns.item_id, name: result?.item_name || keySpawns.short, short: keySpawns.short }].slice(-8));
                            } }, keyPins.some((pin) => pin.id === keySpawns.item_id) ? t.keySpawnUnpin : t.keySpawnPin),
                        element("label", { className: "radar-chk" }, element("input", { type: "checkbox", checked: keySpawnsOn, onChange: (e) => {
                                setKeySpawnsOn(e.target.checked);
                                localStorage.setItem("tarkov.keySpawns.on", String(e.target.checked));
                            } }), t.keySpawnShow))),
                keyLocks && keyLocks.map && (element("div", { className: "key-locks" },
                    element("span", null,
                        element(Icon, { name: "map" }),
                        " ",
                        t.keyLocksLine.replace("{map}", keyLocks.map.name).replace("{n}", String(keyLocks.locks.length)),
                        keyLocks.locks[0]?.dist != null && ` · ${t.keyLocksNearest.replace("{d}", String(Math.round(keyLocks.locks[0].dist)))}`),
                    !wideMode && !radarActive && (element("button", { className: "link-btn", onClick: () => void openRadar(false) }, t.keyLocksShow)))),
                result.item_name && (() => {
                    const rawPrice = fleaPrices.primary ?? result.trader_price;
                    const slots = (result.width ?? 0) * (result.height ?? 0);
                    const slotPrice = rawPrice == null ? null : rawPrice / Math.max(1, slots);
                    // 11-05: 고른 서버 기준으로 끝낸(완료·실패, 카드에서 직접 달성 찍은 것 포함) 퀘스트와
                    // 이미 지은 은신처 단계는 등급 가산·보관 판정에서 뺀다 — 전엔 다 쓴 퀘스트템이 계속 C 이상이었다.
                    // 상태를 모르는 퀘스트(연동 꺼짐)·은신처 레벨 미입력은 예전처럼 아직 필요로 본다.
                    const doneManual = new Set(manualQuestDone[questDisplayMode] ?? []);
                    // 11-06 진영: 내 진영이 아닌 진영 전용 퀘스트는 빼고, 진영을 모르면 같은 두 판을 한 줄로(factionQuests.js)
                    const factionRows = filterFactionQuests(result.used_in_tasks ?? [], effectiveFaction(region.faction, result.faction_by_mode?.[questDisplayMode]));
                    const questRows = [...factionRows, ...(result.repeatable_tasks_by_mode?.[questDisplayMode] ?? [])];
                    const adviceQuests = questRows.map((q) => {
                        const st = q.task_status_by_mode ? q.task_status_by_mode[questDisplayMode] ?? null : q.task_status;
                        return {
                            name: q.name,
                            count: q.count,
                            fir: Boolean(q.fir),
                            kappa: Boolean(q.kappa_required),
                            alternatives: q.alternatives ?? null,
                            status: q.id && doneManual.has(q.id) ? "completed" : st,
                        };
                    });
                    const adviceHideout = (result.needed_for_hideout ?? []).map((n) => ({
                        station: n.station,
                        station_id: n.station_id,
                        level: n.level,
                        count: n.count,
                    }));
                    const need = stillNeeded(adviceQuests, adviceHideout, hideoutLevels);
                    const sellAdv = region.showSellAdvice
                        ? sellAdvice({
                            basePrice: result.base_price,
                            fleaPrice: fleaPrices.primary,
                            noFlea: result.no_flea,
                            rates: result.flea_fee_rates,
                            traders: (result.sell_for ?? []).map((s) => ({ name: s.name, price: s.price })),
                            quests: adviceQuests,
                            hideoutLevels,
                            hideoutMgmtLevel,
                        })
                        : null;
                    const hasKappa = need.kappa;
                    const hasQuestOrHideout = need.any;
                    const lootTier = region.showLootTier && slotPrice && slots > 0
                        ? computeLootTier(slotPrice, hasQuestOrHideout, hasKappa, false)
                        : null;
                    const bestTraderName = result.sell_for[0]?.name ?? null;
                    // Show the notice when both prices and the flea offer count are unavailable.
                    const noMarketPrice = rawPrice == null && (result.sell_for?.length ?? 0) === 0 && (result.no_flea || result.flea_last_offer_count == null);
                    return (element("div", { className: "prices" },
                        noticeBelow && !noticeBelowClosed && (element("div", { className: "notice-below", role: "status" },
                            element("span", null, noticeBelow[region.lang] ?? noticeBelow.ko ?? noticeBelow.en ?? Object.values(noticeBelow)[0]),
                            element("button", { type: "button", className: "notice-below-x", "aria-label": "\u2715", onClick: () => {
                                    setNoticeBelowClosed(true);
                                    dailyAdd("nbx"); // 하루 요약: 옛 버전 안내를 닫은 횟수
                                } }, "\u2715"))),
                        staleNote(result, t),
                        autoSwitch?.result === result && (autoSwitch.undone || region.gameMode === autoSwitch.to) && (() => {
                            const name = (mode) => mode === "pve" ? t.gameModePve : mode === "pvp-season" ? t.gameModeSeason : t.gameModePvp;
                            return element("div", { className: "price-modehint", "data-hint": "auto-mode" },
                                autoSwitch.undone ? t.autoModeUndone.replace("{mode}", name(autoSwitch.from)) : element(fragment, null,
                                    t.autoModeSwitched.replace("{mode}", name(autoSwitch.to)), " ",
                            element("button", { type: "button", className: "reset-btn", onClick: () => {
                                    setModeFollowing(false);
                                    updateRegion("gameMode", autoSwitch.from);
                                    setAutoSwitch({ ...autoSwitch, undone: true });
                                } }, t.autoModeUndo)));
                        })(),
                        modeMismatch && result.live_game_mode && (() => {
                            const name = (g) => (g === "pve" ? t.gameModePve : g === "pvp-season" ? t.gameModeSeason : t.gameModePvp);
                            const live = result.live_game_mode;
                            return (element("div", { className: "price-modehint" },
                                t.modeMismatchHint.replace("{mode}", name(live)).replace("{setting}", name(region.gameMode)),
                                " ",
                                element("button", { type: "button", className: "reset-btn", onClick: () => {
                                        updateRegion("gameMode", live);
                                        setModeHintSwitched(live);
                                        dailyAdd("gms"); // 하루 요약: 안내에서 모드를 바꾼 횟수
                                    } }, t.modeMismatchSwitch.replace("{mode}", name(live))),
                                element("button", { type: "button", className: "price-modehint-x", "aria-label": "\u2715", onClick: () => {
                                        setModeHintClosed(true);
                                        dailyAdd("gmx"); // 하루 요약: 안내를 닫은 횟수
                                    } }, "\u2715")));
                        })(),
                        seasonFrozen && (() => {
                            const hours = Math.floor((result.market_age_sec ?? 0) / 3600);
                            const toMode = (g, key) => (element("button", { type: "button", className: "reset-btn", onClick: () => {
                                    updateRegion("gameMode", g);
                                    setModeHintSwitched(g);
                                    dailyAdd(key); // 하루 요약: 시즌 멈춤 안내에서 바꾼 모드 ssp=PVP·ssv=PVE
                                } }, t.modeMismatchSwitch.replace("{mode}", g === "pve" ? t.gameModePve : t.gameModePvp)));
                            return (element("div", { className: "price-modehint" },
                                t.seasonFrozenHint.replace("{n}", String(hours)),
                                " ",
                                toMode("regular", "ssp"),
                                " ",
                                toMode("pve", "ssv"),
                                element("button", { type: "button", className: "price-modehint-x", "aria-label": "\u2715", onClick: () => {
                                        setSeasonHintClosed(true);
                                        dailyAdd("ssx"); // 하루 요약: 시즌 멈춤 안내를 닫은 횟수
                                    } }, "\u2715")));
                        })(),
                        modeHintSwitched && modeHintSwitched === region.gameMode && !modeMismatch && (element("div", { className: "price-modehint" }, t.modeMismatchDone.replace("{mode}", modeHintSwitched === "pve" ? t.gameModePve : modeHintSwitched === "pvp-season" ? t.gameModeSeason : t.gameModePvp))),
                        PRICE_ALARM_ON && alarmOn && result.item_id && !result.no_flea && (element(AlarmLine, { key: `${result.item_id}-${region.gameMode}`, alarm: alarms.find((a) => a.id === result.item_id && a.mode === region.gameMode) ?? null, current: result.flea_price ?? null, t: t, onSet: (dir, price) => {
                                dailyAdd("pas"); // 하루 요약: 카드에서 알람을 건 횟수
                                putAlarms(upsertAlarm(alarms, { id: result.item_id, name: result.item_name ?? result.item_id, mode: region.gameMode, dir, price }, result.flea_price ?? null));
                            }, onDelete: () => putAlarms(removeAlarm(alarms, result.item_id, region.gameMode)) })),
                        noMarketPrice ? (element("div", { className: "no-market-note" },
                            result.no_flea === false ? t.noPriceYet : t.noMarketPrice,
                            result.is_event && element("span", { className: "usage-event" }, t.usageEvent),
                            result.no_flea === false && result.game_updated_hours != null && (element("div", null, t.recentPatchHint.replace("{h}", String(result.game_updated_hours)))),
                            (() => {
                                // 11-06 시세 없음 카드에도 '어디에 쓰는지' 한두 줄. 순서 = 진행 중 퀘스트 제출 > 아직 안 한 퀘스트 >
                                // 은신처 필요 > 상인 교환 재료 > 제작 재료 > 손글 쓰임새 표(위키 확인, 사이드카 item_usage).
                                // 시세 없음이면 상인 판매가는 원래 없다. 자세한 목록은 아래 각 섹션이 그대로 보여 준다.
                                const lines = [];
                                const open = adviceQuests
                                    .map((q, i) => ({ q, i }))
                                    .filter(({ q }) => q.status !== "completed" && q.status !== "failed" && !((q.alternatives ?? 1) > WEAK_ALTERNATIVES));
                                open.sort((a, b) => (a.q.status === "started" ? 0 : 1) - (b.q.status === "started" ? 0 : 1) || a.i - b.i);
                                if (open[0]) {
                                    const q = open[0].q;
                                    lines.push(t.usageQuest.replace("{name}", q.name) + (q.count ? ` ×${q.count}` : "") + (q.fir ? " · FiR" : "") +
                                        (open.length > 1 ? ` (+${open.length - 1})` : ""));
                                }
                                const hasLv = Object.keys(hideoutLevels).length > 0;
                                const hOpen = adviceHideout.filter((h) => !hasLv || (hideoutLevels[h.station_id] ?? 0) < h.level);
                                if (hOpen[0]) {
                                    lines.push(t.usageHideout.replace("{station}", hOpen[0].station).replace("{level}", String(hOpen[0].level)) +
                                        ` ×${hOpen[0].count}` + (hOpen.length > 1 ? ` (+${hOpen.length - 1})` : ""));
                                }
                                const bu = result.barters_using?.[0];
                                if (bu) {
                                    lines.push(t.usageBarter.replace("{trader}", `${bu.trader} LL${bu.level}`)
                                        .replace("{reward}", bu.rewards.map((r) => r.short_name ?? r.name).join(", ")));
                                }
                                const cu = result.crafts_using?.[0];
                                if (cu) {
                                    lines.push(t.usageCraft.replace("{station}", `${cu.station} ${cu.level}`)
                                        .replace("{reward}", cu.rewards.map((r) => r.short_name ?? r.name).join(", ")));
                                }
                                for (const u of result.usage ?? []) {
                                    lines.push(u[region.lang] || u.en);
                                }
                                if (lines.length === 0)
                                    return null;
                                return (element("ul", { className: "usage-lines" }, lines.slice(0, 2).map((l, i) => element("li", { key: i }, l))));
                            })())) : (element(fragment, null,
                            element(WasmPanel, { name: "prices", data: {
                                    t: panelStrings(t, ["flea", "sellKeep"], ["trader", "playerLevelHint", "playerLevelShort", "sellFir", "slotPrice", "lootTierHint"]),
                                    fleaLastLow: fleaPrices.lastLow, fleaAverage: fleaPrices.average,
                                    fleaOfferCount: result.flea_last_offer_count, trader: result.trader_price, traderName: bestTraderName,
                                    fleaLevel: result.flea_min_level, playerLevel, levelOpen: levelEditOpen, levelDraft: playerLevelDraft,
                                    levelMin: PLAYER_LEVEL_MIN, levelMax: PLAYER_LEVEL_MAX, noFlea: !!result.no_flea,
                                    pct: result.flea_change_48h_pct, keep: sellAdv?.keep ?? null,
                                    slotPrice, slotSize: slots > 1 ? `${result.width}×${result.height}` : null, lootTier,
                                }, onAction: (event) => {
                                    if (event.kind === "update_level")
                                        updatePlayerLevelInput(event.value);
                                    else if (event.kind === "toggle_level")
                                        setLevelEditOpen((open) => !open);
                                    else if (event.kind === "close_level")
                                        setLevelEditOpen(false);
                                    else
                                        commitPlayerLevelBlur();
                                } }))),
                        region.showBuyFor &&
                            result.buy_for &&
                            result.buy_for.length > 0 && (element("details", { className: "all-traders", open: region.detailsOpenDefault, style: secStyle("buyFor") },
                            element("summary", { onClick: countDetailsOpen },
                                element(Icon, { name: "store" }),
                                " ",
                                t.buyFor,
                                " (",
                                result.buy_for.length,
                                ")"),
                            element("div", { className: "trader-list" }, result.buy_for.map((bo) => (element("div", { key: bo.name + bo.min_level, className: "price sub-price" },
                                element("span", { className: "label" },
                                    bo.name,
                                    element("span", { className: "vendor-name" },
                                        " Lv",
                                        bo.min_level)),
                                element("span", { className: "value sub-value" }, fmt(bo.price)))))))),
                        region.showBartersFor &&
                            result.barters_for &&
                            result.barters_for.length > 0 && (element("details", { className: "all-traders barters", open: region.detailsOpenDefault, style: secStyle("bartersFor") },
                            element("summary", { onClick: countDetailsOpen },
                                element(Icon, { name: "exchange" }),
                                " ",
                                t.barterFor,
                                " (",
                                result.barters_for.length,
                                ")"),
                            element("div", { className: "trader-list" }, result.barters_for.map((b, idx) => (element("div", { key: idx, className: "barter-row" },
                                element("div", { className: "barter-trader" },
                                    b.trader,
                                    " ",
                                    element("span", { className: "barter-level" },
                                        "Lv",
                                        b.level),
                                    (() => {
                                        const tu = b.task_unlock;
                                        if (!tu)
                                            return null;
                                        const st = tu.status_by_mode
                                            ? tu.status_by_mode[questDisplayMode] ?? null
                                            : tu.status ?? null;
                                        const done = st === "completed";
                                        return (element("span", { className: `barter-quest-lock${done ? " unlocked" : ""}`, title: done ? t.barterQuestUnlockedHint : t.barterQuestLockHint },
                                            element(Icon, { name: done ? "check" : "lock" }),
                                            " ",
                                            tu.name));
                                    })()),
                                element("div", { className: "barter-items" }, b.items.map((it, i) => (element("span", { key: i, className: "barter-item", "data-fullname": it.name },
                                    i > 0 && element("span", { className: "barter-plus" }, " + "),
                                    it.short_name ?? it.name,
                                    element("span", { className: "barter-count", title: it.approx ? t.barterNeedApproxHint : undefined },
                                        "\u00D7",
                                        it.approx ? "~" : "",
                                        it.count))))))))))),
                        region.showBartersUsing &&
                            result.barters_using &&
                            result.barters_using.length > 0 && (element("details", { className: "all-traders barters", open: region.detailsOpenDefault, style: secStyle("bartersUsing") },
                            element("summary", { onClick: countDetailsOpen },
                                element(Icon, { name: "send" }),
                                " ",
                                t.barterUsing,
                                " (",
                                result.barters_using.length,
                                ")"),
                            element("div", { className: "trader-list" }, result.barters_using.map((u, idx) => (element("div", { key: idx, className: "barter-row" },
                                element("div", { className: "barter-trader" },
                                    u.trader,
                                    " ",
                                    element("span", { className: "barter-level" },
                                        "Lv",
                                        u.level),
                                    (() => {
                                        const tu = u.task_unlock;
                                        if (!tu)
                                            return null;
                                        const st = tu.status_by_mode
                                            ? tu.status_by_mode[questDisplayMode] ?? null
                                            : tu.status ?? null;
                                        const done = st === "completed";
                                        return (element("span", { className: `barter-quest-lock${done ? " unlocked" : ""}`, title: done ? t.barterQuestUnlockedHint : t.barterQuestLockHint },
                                            element(Icon, { name: done ? "check" : "lock" }),
                                            " ",
                                            tu.name));
                                    })()),
                                element("div", { className: "barter-items" },
                                    u.need_count != null && (element("span", { className: "barter-need", title: u.need_approx
                                            ? t.barterNeedApproxHint
                                            : t.barterNeedHint },
                                        "\u00D7",
                                        u.need_approx ? "~" : "",
                                        u.need_count)),
                                    " ",
                                    t.barterUsingArrow,
                                    " ",
                                    u.rewards.map((it, i) => (element("span", { key: i, className: "barter-item", "data-fullname": it.name },
                                        i > 0 && (element("span", { className: "barter-plus" }, ", ")),
                                        it.short_name ?? it.name,
                                        element("span", { className: "barter-count" },
                                            "\u00D7",
                                            it.count))))))))))),
                        region.showCraftsFor &&
                            result.crafts_for &&
                            result.crafts_for.length > 0 && (() => {
                            // Same convention as needed_for_hideout: when the user
                            // hasn't set any station levels we treat everything as
                            // available instead of locking the whole list.
                            const hasLevels = Object.keys(hideoutLevels).length > 0;
                            return (element("details", { className: "all-traders barters", open: region.detailsOpenDefault, style: secStyle("craftsFor") },
                                element("summary", { onClick: countDetailsOpen },
                                    element(Icon, { name: "hammer" }),
                                    " ",
                                    t.craftFor,
                                    " (",
                                    result.crafts_for.length,
                                    ")"),
                                element("div", { className: "trader-list" }, result.crafts_for.map((c, idx) => {
                                    const locked = hasLevels &&
                                        !!c.station_id &&
                                        (hideoutLevels[c.station_id] ?? 0) < c.level;
                                    return (element("div", { key: idx, className: `barter-row${locked ? " craft-locked" : ""}` },
                                        element("div", { className: "barter-trader" },
                                            c.station,
                                            " ",
                                            element("span", { className: "barter-level" },
                                                "Lv",
                                                c.level,
                                                " \u00B7 ",
                                                fmtDuration(c.duration_sec)),
                                            locked && (element("span", { className: "craft-lock-badge", title: t.craftLockedHint },
                                                element(Icon, { name: "lock" }),
                                                " Lv",
                                                c.level,
                                                " ",
                                                t.craftLockedBadge))),
                                        element("div", { className: "barter-items" }, c.items.map((it, i) => (element("span", { key: i, className: "barter-item", "data-fullname": it.name },
                                            i > 0 && (element("span", { className: "barter-plus" }, " + ")),
                                            it.short_name ?? it.name,
                                            element("span", { className: "barter-count" },
                                                "\u00D7",
                                                it.count)))))));
                                }))));
                        })(),
                        region.showCraftsUsing &&
                            result.crafts_using &&
                            result.crafts_using.length > 0 && (() => {
                            // 피드백 #46 B: 이 아이템이 재료로 들어가는 제작.
                            // 잠금 표시는 위 '은신처 제작' 패널과 같은 규칙.
                            const hasLevels = Object.keys(hideoutLevels).length > 0;
                            const craftsUsing = result.crafts_using;
                            return (element("details", { className: "all-traders barters", open: region.detailsOpenDefault, style: secStyle("craftsUsing") },
                                element("summary", { onClick: countDetailsOpen },
                                    element(Icon, { name: "flask" }),
                                    " ",
                                    t.craftUsing,
                                    " (",
                                    craftsUsing.length,
                                    ")"),
                                element("div", { className: "trader-list" }, craftsUsing.map((c, idx) => {
                                    const locked = hasLevels &&
                                        !!c.station_id &&
                                        (hideoutLevels[c.station_id] ?? 0) < c.level;
                                    return (element("div", { key: idx, className: `barter-row${locked ? " craft-locked" : ""}` },
                                        element("div", { className: "barter-trader" },
                                            c.station,
                                            " ",
                                            element("span", { className: "barter-level" },
                                                "Lv",
                                                c.level,
                                                " \u00B7 ",
                                                fmtDuration(c.duration_sec)),
                                            locked && (element("span", { className: "craft-lock-badge", title: t.craftLockedHint },
                                                element(Icon, { name: "lock" }),
                                                " Lv",
                                                c.level,
                                                " ",
                                                t.craftLockedBadge))),
                                        element("div", { className: "barter-items" },
                                            c.need_count != null && (element("span", { className: "barter-need", title: t.craftUsingNeedHint },
                                                "\u00D7",
                                                c.need_count)),
                                            " ",
                                            t.barterUsingArrow,
                                            " ",
                                            c.rewards.map((it, i) => (element("span", { key: i, className: "barter-item", "data-fullname": it.name },
                                                i > 0 && (element("span", { className: "barter-plus" }, ", ")),
                                                it.short_name ?? it.name,
                                                element("span", { className: "barter-count" },
                                                    "\u00D7",
                                                    it.count)))))));
                                }))));
                        })(),
                        region.showQuests && result.gunsmith && result.gunsmith.length > 0 && (element("div", { className: "quest-warning gunsmith", title: t.gunsmithHint, style: secStyle("gunsmith") },
                            element(Icon, { name: "wrench" }),
                            " ",
                            t.gunsmithTitle,
                            " (",
                            result.gunsmith.length,
                            ")",
                            element("div", { className: "quest-list" }, result.gunsmith.map((g, i) => (element("div", { key: `${g.quest}-${g.kind}-${i}`, className: "quest-row" },
                                element("span", { className: "quest-trader" }, g.kind === "req" ? t.gunsmithReq : t.gunsmithEx),
                                element("span", { className: "quest-name" },
                                    g.quest,
                                    g.weapon ? element("span", { className: "quest-sub" },
                                        " \u00B7 ",
                                        g.weapon) : null))))))),
                        region.showHideoutNeeds &&
                            result.needed_for_hideout &&
                            result.needed_for_hideout.length > 0 && (() => {
                            const hasLevels = Object.keys(hideoutLevels).length > 0;
                            const neededCount = hasLevels
                                ? result.needed_for_hideout.filter((n) => (hideoutLevels[n.station_id] ?? 0) < n.level).length
                                : result.needed_for_hideout.length;
                            const total = result.needed_for_hideout.length;
                            const countLabel = hasLevels
                                ? `${neededCount}/${total}`
                                : `${total}`;
                            return (element("details", { className: "all-traders barters", open: region.detailsOpenDefault, style: secStyle("hideoutNeeds") },
                                element("summary", { onClick: countDetailsOpen },
                                    element(Icon, { name: "hideout" }),
                                    " ",
                                    t.hideoutNeed,
                                    " (",
                                    countLabel,
                                    ")"),
                                element("div", { className: "trader-list" }, result.needed_for_hideout.map((n, idx) => {
                                    const done = hasLevels &&
                                        (hideoutLevels[n.station_id] ?? 0) >= n.level;
                                    const togglable = !!n.station_id;
                                    return (element("div", { key: idx, className: `hideout-need-row${done ? " done" : ""}${togglable ? " toggleable" : ""}`, title: togglable
                                            ? done
                                                ? t.hideoutNeedUndoHint
                                                : t.hideoutNeedDoneHint
                                            : undefined, onClick: togglable
                                            ? () => toggleHideoutNeedDone(n.station_id, n.level, done)
                                            : undefined },
                                        element("span", { className: "hideout-need-station" }, n.station),
                                        element("span", { className: "hideout-need-level" },
                                            "Lv",
                                            n.level),
                                        n.station_slug && (element("button", { className: "guide-link-btn", "data-href": guideUrl(region.lang, `hideout/${n.station_slug}/#lv${n.level}`), title: t.guideHideoutLink, "aria-label": t.guideHideoutLink, onClick: (e) => {
                                                e.stopPropagation();
                                                openGuide(region.lang, `hideout/${n.station_slug}/#lv${n.level}`);
                                            } },
                                            element(Icon, { name: "book" }))),
                                        element("span", { className: "hideout-need-count" },
                                            "\u00D7",
                                            n.count),
                                        n.fir && (element("span", { className: "quest-fir", title: t.questFirHint },
                                            element(Icon, { name: "lock" }),
                                            " ",
                                            t.questFirBadge))));
                                }))));
                        })(),
                        region.showAmmoMatrix &&
                            result.caliber &&
                            ammoData?.calibers[result.caliber] && (() => {
                            const slot = ammoData.calibers[result.caliber];
                            const display = result.caliber_display ?? slot.display;
                            // Highlight the current round when the lookup IS a
                            // round (name match) or an ammo PACK (the round it
                            // contains — id match first, localized-name fallback
                            // for stale caches without the id). Weapon lookups
                            // match no row, so no highlight.
                            const packRoundId = result.ammo_pack_round_id ?? null;
                            const packRoundName = result.ammo_pack_round_name ?? null;
                            return (
                            // Always open — the ammo matrix is the headline
                            // feature for weapon/round lookups, not a secondary
                            // detail panel. Hiding it behind detailsOpenDefault
                            // (regression since v1.0.7) made users assume the
                            // panel "didn't show up" when their result was a
                            // weapon or ammo. Other details (barters/crafts/
                            // quests) stay user-controlled because they're
                            // auxiliary info.
                            element("details", { className: "all-traders barters", open: true, style: secStyle("ammoMatrix") },
                                element("summary", null,
                                    element(Icon, { name: "target" }),
                                    " ",
                                    t.ammoCompare,
                                    " \u00B7 ",
                                    display,
                                    " (",
                                    slot.rounds.length,
                                    ")"),
                                element(WasmPanel, { name: "ammo-matrix", data: { t: panelStrings(t, ["ammo"]), rounds: slot.rounds, itemName: result.item_name ?? null, packRoundId, packRoundName } })));
                        })(),
                        region.showQuests &&
                            questRows.length > 0 && (() => {
                            // Reproject each task's status to the user's chosen
                            // quest-display mode. The backend sends
                            // task_status_by_mode so we don't need a re-capture
                            // when the user flips the dropdown — the same lookup
                            // payload renders correctly for either server.
                            // Older backends only send task_status (no by_mode
                            // dict), so we fall through to the original value.
                            // 피드백 #49-②: 카드에서 직접 '달성' 찍은 퀘스트는
                            // 이 서버 기준 completed로 본다(로그 동기화와 별개).
                            const manualSet = new Set(manualQuestDone[questDisplayMode] ?? []);
                            const projected = questRows.map((q) => {
                                const base = q.task_status_by_mode
                                    ? {
                                        ...q,
                                        task_status: q.task_status_by_mode[questDisplayMode] ?? null,
                                    }
                                    : q;
                                const manual = !!q.id &&
                                    manualSet.has(q.id) &&
                                    base.task_status !== "completed";
                                return manual
                                    ? { ...base, task_status: "completed", manual }
                                    : { ...base, manual: false };
                            });
                            // Filter out completed quests entirely if the user
                            // chose "hide" — otherwise we keep them and just
                            // grey them in the list. Started/failed/unknown
                            // quests are always shown. 직접 찍은 것은 숨기지 않는다
                            // — 숨기면 다시 눌러 해제할 방법이 없어진다.
                            const visibleQuests = region.completedQuestDisplay === "hide"
                                ? projected.filter((q) => q.task_status !== "completed" || q.manual)
                                : projected;
                            if (visibleQuests.length === 0)
                                return null;
                            // Item-count total only sums quests the player still
                            // needs (not completed ones), so the header reflects
                            // what the player actually has to grind out.
                            const remainingCount = visibleQuests.reduce((acc, q) => acc +
                                (q.task_status === "completed" ? 0 : q.count ?? 0), 0);
                            const completedShown = visibleQuests.filter((q) => q.task_status === "completed").length;
                            return (element("div", { className: "quest-warning", style: secStyle("quests") },
                                element(Icon, { name: "quests" }),
                                " ",
                                t.usedInTasks,
                                " (",
                                visibleQuests.length,
                                ")",
                                remainingCount > 0 && (element("span", { className: "quest-total" },
                                    " ",
                                    "\u00B7 ",
                                    t.questTotal,
                                    " ",
                                    element("strong", null, remainingCount))),
                                completedShown > 0 && (element("span", { className: "quest-completed-badge", title: t.questCompletedHint },
                                    " ",
                                    "\u00B7 ",
                                    element(Icon, { name: "check" }),
                                    " ",
                                    completedShown)),
                                element("div", { className: "quest-list" }, visibleQuests.map((q, idx) => {
                                    const statusClass = q.task_status === "completed"
                                        ? " completed"
                                        : q.task_status === "started"
                                            ? " started"
                                            : "";
                                    // 로그가 완료라고 한 퀘스트는 수동 토글 대상이
                                    // 아니다(진짜 진행도를 덮지 않도록).
                                    const togglable = !!q.id &&
                                        (q.manual || q.task_status !== "completed");
                                    return (element("div", { key: q.id ?? idx, className: `quest-row${statusClass}${togglable ? " toggleable" : ""}`, title: togglable
                                            ? q.manual
                                                ? t.questManualUndoHint
                                                : t.questManualDoneHint
                                            : undefined, onClick: togglable
                                            ? () => {
                                                if (!q.manual)
                                                    dailyAdd("qmd"); // 11-20 하루 요약: 퀘스트 줄을 눌러 손으로 달성 표시(되돌리기는 안 셈)
                                                toggleManualQuestDone(questDisplayMode, q.id);
                                            }
                                            : undefined },
                                        element("span", { className: "quest-trader" }, q.trader),
                                        element("span", { className: "quest-name" }, q.name),
                                        (q.factionTag === "BEAR" || q.factionTag === "USEC") && (element("span", { className: "quest-faction", title: t.factionTagHint }, q.factionTag)),
                                        q.slug && (element("button", { className: "guide-link-btn", "data-href": guideUrl(region.lang, `quest/${q.slug}/`), title: t.guideQuestLink, "aria-label": t.guideQuestLink, onClick: (e) => {
                                                e.stopPropagation();
                                                openGuide(region.lang, `quest/${q.slug}/`);
                                            } },
                                            element(Icon, { name: "book" }))),
                                        element("span", { className: "quest-count" },
                                            q.task_status === "completed" && (element("span", { className: "quest-status-icon completed", title: t.questCompletedHint },
                                                element(Icon, { name: "check" }))),
                                            q.task_status === "started" && (element("span", { className: "quest-status-icon started", title: t.questInProgressHint },
                                                element(Icon, { name: "play" }))),
                                            q.count != null && (element("span", { className: "quest-count-num" },
                                                "\u00D7",
                                                q.count)),
                                            q.fir ? (element("span", { className: "quest-fir", title: t.questFirHint },
                                                element(Icon, { name: "lock" }),
                                                " ",
                                                t.questFirBadge)) : (q.count != null && (element("span", { className: "quest-anyitem", title: t.questAnyHint },
                                                element(Icon, { name: "check" }),
                                                " ",
                                                t.questAnyBadge))))));
                                }))));
                        })()));
                })())),
            cardVisible && !captureModalOpen && (reference || !pinned || showSettings) && (element("div", { className: reference ? "card-resize-handle reference-resize-handle" : "card-resize-handle", title: reference ? t.refResizeHint : t.cardResizeHint, onPointerDown: onResizeHandleDown, onDoubleClick: resetCardSize }))),
        wideMode && (element("div", { ref: paneRef, className: `card wide-pane${cardVisible ? "" : " card-hidden"}`, style: {
                "--card-fs": `${region.fontSize}px`,
                // 숨김(.card-hidden = opacity 0)을 인라인 값이 덮지 않게 — 시세 카드와 같은 방식(11-04 'Shift+F2 로 숨기면 지도만 남음')
                opacity: cardVisible ? Math.max(region.opacity, RADAR_MIN_OPACITY) / 100 : undefined,
                ["--card-bg-alpha"]: String(region.bgOpacity / 100),
                ["--side-h"]: sideH ? `${sideH}px` : undefined,
            } },
            element(RadarPanel, { party: party, partyRecommendations, data: viewedRadar, loading: radarLoading, mapAlpha: mapAlpha, onMapAlpha: pickMapAlpha, textScale: mapTextScale, onTextScale: pickMapTextScale, t: t, lang: region.lang, showScav: radarShowScav, onToggleScav: (v) => {
                    setRadarShowScav(v);
                    localStorage.setItem(RADAR_SCAV_KEY, String(v));
                }, onPickMap: (id) => {
                    setReferenceMap(null);
                    radarMapRef.current = id;
                    void loadRadar();
                }, story: radarStory, onPickStory: pickRadarStory,
                onClose: toggleWide, size: paneSize, highlightKey: keyLocks ? result?.item_id ?? null : null, keySpawnGroups, keyPins: displayedKeyPins, onUnpinKey: removeKeyPin, referencePoint: referencePoint, onReference: openMapReference, onSize: () => { }, fill: true, onSideHeight: setSideWant, autoShot: autoShot, onToggleAutoShot: toggleAutoShot })))));
}
export default App;
