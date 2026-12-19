// 11-16 상인 재입고(초기화) 알림 — 언제 알림을 띄우고 언제 시각을 다시 받을지 정하는 계산만(화면·네트워크 없음, tests/traderReset.test.mjs).
// 시각은 사이드카 GET /traders/resets 가 json.tarkov.dev 에서 받아 준다. 주기 폴링은 하지 않는다 — 받는 때는 앱 시작 때 한 번과
// 고른 상인의 초기화가 지난 1분 뒤뿐이고, tarkov.dev 값이 아직 그대로면 간격을 늘려(2·4·8·10분) 다시 묻는다.
import { rustUi } from "./WasmPanel.js";

export const RST_ON_KEY = "tarkov.traderReset.on"; // "1" = 켬(기본 꺼짐)
export const RST_LEAD_KEY = "tarkov.traderReset.lead"; // 몇 분 전
export const RST_TRADERS_KEY = "tarkov.traderReset.traders"; // 고른 상인 key 목록(JSON)
export const RST_LEADS = [5, 10];
export const RST_DEFAULT_TRADERS = ["prapor", "therapist", "skier", "peacekeeper", "mechanic", "ragman", "jaeger"];
export const loadLead = (store) => rustUi().load_trader_lead(store);
export const loadTraders = (store) => rustUi().load_trader_keys(store);
export const notifyKey = (r) => `${r.key}:${r.reset}`;
/** 지금 띄울 알림(fire)과 다음 알림까지 남은 초(nextInSec, 없으면 null). 이미 알린 것(notified)·이미 지난 것·30초도 안 남은 것은 뺀다. */
export function planAlerts(rows, nowSec, leadMin, notified) {
    return rustUi().trader_plan_alerts(rows, nowSec, leadMin, [...notified]);
}
/** 시각을 다시 받기까지 기다릴 초. 고른 상인 중 지난 값이 있으면(tarkov.dev 가 아직 안 바꿈) 간격을 늘려 가며, 아니면 가장 이른 초기화 1분 뒤. */
export function refetchInSec(rows, nowSec, staleTries) {
    return rustUi().trader_refetch_in_sec(rows, nowSec, Math.max(staleTries, 0));
}
/** 알림에 쓸 '약 n분' — 반올림, 최소 1. */
export function minutesLeft(r, nowSec) {
    return rustUi().trader_minutes_left(r.reset, nowSec);
}
