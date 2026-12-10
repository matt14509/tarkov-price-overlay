// 지도 패널(RadarMap + 대상 목록). 데이터는 사이드카 /radar(radar.py)가 계산한다 —
// 게임 스크린샷 파일명의 좌표·방향 + 게임 로그로 판정한 맵 + tarkov.dev 좌표.
import { getCurrentWindow } from "@tauri-apps/api/window";
import { PYTHON_API } from "./engine";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { openUrl } from "@tauri-apps/plugin-opener";
import type { Strings as LiteralStrings } from "./i18n";
import { RadarMap, loadJson, LAYER_KEY, DEFAULT_LAYERS } from "./RadarMap";
import { SetupCheck, SafetyNote } from "./SetupCheck";
import type { Layers } from "./RadarMap";
import { Icon } from "./Icon";
import { type useParty, type Friend, type PartyMapQuests, defaultPartyName, partyQuestsForMap } from "./party";
import { currentWebUi, panelStrings, WasmPanel } from "./WasmPanel";
import { stat } from "./statBus";
import type { AutoShotStatus } from "./autoShot";
import type { ReferenceLocation, ReferenceView } from "./reference";
import { activeArrowFocusSet, loadArrowFocusMap, saveArrowFocusMap, toggleArrowFocusList } from "./questArrowFocus";

type PartyApi = ReturnType<typeof useParty>;

const GUIDE_URL = "https://tarkov.aquapado.com/guide/";
// 11-22 사용자 '겹친 기능 점검': 지도 아래 '설치 점검'·'이 앱이 읽는 것'은 설정 맨 위와 같은 화면이라 숨긴다(지도 사용법·출처는 그대로)
const MAP_SETUP_HELP_ON = false;
// 카드(App.tsx guideUrl)와 같은 규칙: UI 언어별 가이드 + src=app(GA4 앱발 방문 표식)
const guideQuestUrl = (lang: string, slug: string) =>
  `${GUIDE_URL}${lang === "ko" ? "" : `${lang}/`}quest/${slug}/?src=app&utm_source=overlay&utm_medium=app&utm_content=map_quest`;
// 11-20 하루 요약: 지도를 열었는데 빈 상태(세션당 1번) — rnf 스크린샷 폴더 없음 · rns 스크린샷 없음 · rnm 맵 모름 · rde 지도 자료 오류
const emptySeen = new Set<string>();
function statEmpty(k: string): void {
  if (emptySeen.has(k)) return;
  emptySeen.add(k);
  stat(k);
}
const emptyKey = (d: RadarState) => (!d.folder ? "rnf" : !d.shot && !d.pre_raid ? "rns" : "rnm");
const HIDDEN_Q_KEY = "tarkov.radar.hiddenQuests"; // 사용자가 목록에서 ✕ 로 숨긴 퀘스트 [{id, name}] — 맵과 무관하게 유지, 복원 전까지
type HiddenQuest = { id: string; name: string };
function loadHidden(): HiddenQuest[] {
  try {
    const v = JSON.parse(localStorage.getItem(HIDDEN_Q_KEY) ?? "[]");
    return Array.isArray(v) ? v.filter((x) => x && typeof x.id === "string") : [];
  } catch {
    return [];
  }
}

// i18n은 글자 값까지 고정된 타입이라 언어별 객체가 서로 대입되지 않는다 — 키만 맞으면 되게 넓힌다
type Strings = { [K in keyof LiteralStrings]: string };

export type RadarTarget = {
  kind: "extract" | "transit" | "quest";
  name: string;
  en?: string; // 탈출구의 게임 표기(영어 원문) — 한국어 화면에선 name 이 우리 한국어 이름(12-01)
  dist: number | null; // 레이드 시작 전(pre_raid, 내 위치 모름)엔 null
  rel: number | null; // 0 = 정면, +90 = 오른쪽, -90 = 왼쪽
  dy: number | null; // 대상 높이 - 내 높이 (m) — 레이드 시작 전엔 null
  faction?: string; // 탈출구: pmc | scav | shared
  switch?: boolean;
  paid?: boolean;
  cond?: string[]; // 탈출구 조건 태그(python-core/extract_conditions.py, 위키 기준)
  dest?: string | null; // 트랜짓 목적지
  objective?: string;
  optional?: boolean;
  task?: string;
  slug?: string; // 가이드 퀘스트 페이지 slug(tarkov.dev normalizedName)
  keys?: string[]; // 목표에 필요한 열쇠(대체 열쇠는 ' / ')
  story?: string; // 스토리(메인 퀘스트) 목표면 챕터 id — 사용자가 고른 챕터만 온다
  cand?: number; // 12-04 퀘스트 아이템이 n곳 중 하나에 있다(후보 자리를 모두 찍는다)
  alt?: boolean; // 그 후보 중 가장 가까운 곳이 아님 — 목록에는 안 넣고 지도에 작게
  stale?: boolean; // 11-25 스토리 자동: 지금 단계의 목표 자료가 없어 앞 단계 목표를 낸 것(흐리게·'이전 단계일 수 있음')
  // 전체 지도용 게임 좌표(2단계)
  x?: number;
  y?: number;
  z?: number;
};

export type RadarState = {
  site?: Record<string, number> | null; // 11-20 사이트 연동 횟수(App takeSiteCounts)
  folder: string | null;
  shot: { id: string; ts: number; age: number; x: number; y: number; z: number; heading: number | null } | null;
  map: { id: string; name: string; rot?: number } | null; // rot = tarkov.dev 지도 기준 기본 회전
  map_source: "log" | "manual" | null;
  targets: RadarTarget[];
  maps: { id: string; name: string }[];
  light?: boolean;
  error?: string;
  active_quests?: number;
  active_quests_other?: Record<string, number>;
  quest_mode?: string; // 11-23 지도 퀘스트를 센 모드(regular·pve·pvp-season) — 지금 하는 게임 모드(로그)를 따른다
  quest_mode_source?: "log" | "setting";
  setting_mode?: string;
  manual_started?: string[]; // 11-23 손으로 '진행 중' 표시해 지도에 더한 퀘스트
  manual_resolved?: Record<string, string[]>; // 11-23 로그에 완료·실패가 와 손 표시를 지울 퀘스트(모드별) // 11-23 진행 중 퀘스트가 0개일 때 다른 모드(pvp·pve·season)의 진행 중 수
  my_exits?: string[]; // 11-06 이번 레이드 내 탈출구(탈출구 목록 사진 OCR, 영어 원문)
  raid_side?: "pmc" | "scav"; // 11-07 이번 레이드 진영(로그의 레이드 프로필 = 본 프로필이면 PMC)
  raid_ts?: number; // 이번 레이드 맵 로딩 시각 — 레이드가 바뀌었는지 알 때
  raid_started_ts?: number | null;
  pre_raid?: boolean; // 11-08 새 레이드 로딩 중·첫 스크린샷 전 — 맵은 로그로 알지만 내 위치(shot)는 없다
  loading?: { map: string; ts: number }; // 11-08 마지막 스크린샷 뒤에 시작한 맵 로딩 — 가벼운 응답에도 실려 앱이 지도를 미리 받는다
  raid?: { state: "raid" | "out" | "menu"; ts: number | null }; // 11-28 #67 지금 게임 세션의 레이드 상태(out = 레이드가 끝나 은신처·메뉴)
  story_chapters?: { id: string; name: string }[]; // 스토리 챕터 선택 목록(스토리 순)
  story_auto?: string[]; // '자동' 일 때 로그로 추정한 진행 중 챕터 id 들(없으면 빈 배열)
  story_site_hidden?: number; // 11-10 가이드 사이트에서 체크해 지도에서 뺀 스토리 목표 수(POST /progress/story)
  auto_shot?: AutoShotStatus | null;
};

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
function loadNum(key: string, lo: number, hi: number, dflt: number): number {
  try {
    const n = parseInt(localStorage.getItem(key) ?? "", 10);
    if (Number.isFinite(n)) return Math.max(lo, Math.min(hi, n));
  } catch {}
  return dflt;
}
export const loadMiniSize = () => loadNum(RADAR_MINI_SIZE_KEY, RADAR_MINI_MIN, RADAR_MINI_MAX, RADAR_MINI_DEFAULT);
export const loadMapAlpha = () => loadNum(RADAR_MAP_ALPHA_KEY, 0, 100, 100);
export function loadRadarSize(): number {
  try {
    const n = parseInt(localStorage.getItem(RADAR_SIZE_KEY) ?? "", 10);
    if (Number.isFinite(n)) return Math.max(RADAR_SIZE_MIN, Math.min(RADAR_SIZE_MAX, n));
  } catch {}
  return RADAR_SIZE_DEFAULT;
}

// 11-17 카드 지도 가로(px). 0·없음 = 카드 폭을 꽉 채움(예전 그대로). 카드는 지도 가로 + 30 까지 넓어진다
export const RADAR_WIDTH_KEY = "tarkov.radar.width";
export const RADAR_WIDTH_MIN = 200;
export const RADAR_WIDTH_MAX = 730; // 카드 최대 폭(760) − 여백
export function loadRadarWidth(): number {
  try {
    const n = parseInt(localStorage.getItem(RADAR_WIDTH_KEY) ?? "", 10);
    if (Number.isFinite(n) && n > 0) return Math.max(RADAR_WIDTH_MIN, Math.min(RADAR_WIDTH_MAX, n));
  } catch {}
  return 0;
}
const WIDE_MAP_CAPW_KEY = "tarkov.wideMode.mapCapW"; // 나란히 보기에서 줄인 지도 가로(0·없음 = 목록 열을 뺀 나머지 전부)
const WIDE_MAP_CAPW_MIN = 240;
const WIDE_SIDE_W = 300 + 12; // 오른쪽 목록 열 기본 폭 + 간격(App.css .radar-side·.radar-maprow)

const STALE_SEC = 15 * 60;
function ago(sec: number, t: Strings): string {
  if (sec < 60) return t.radarAgoNow;
  if (sec < 3600) return t.radarAgoMin.replace("{n}", String(Math.floor(sec / 60)));
  return t.radarAgoHour.replace("{n}", String(Math.floor(sec / 3600)));
}

// 탈출구 조건 태그 → 짧은 표시. vex(차량)는 유료와 겹쳐 따로 안 쓴다. 옛 사이드카(cond 없음)는 switch/paid로
const COND_KEYS: [string, keyof Strings][] = [
  ["lever", "radarSwitch"], ["key", "radarKey"], ["flare", "radarFlare"], ["item", "radarItem"], ["paid", "radarPaid"],
  ["coop", "radarCoop"], ["nobag", "radarNoBag"], ["climb", "radarClimb"], ["time", "radarTime"],
];
function condLabels(x: RadarTarget, t: Strings): string[] {
  const tags = x.cond ?? [...(x.switch ? ["lever"] : []), ...(x.paid ? ["paid"] : [])];
  return COND_KEYS.filter(([k]) => tags.includes(k)).map(([, s]) => t[s]);
}

type Props = {
  data: RadarState | null;
  loading: boolean;
  t: Strings;
  lang: string;
  showScav: boolean;
  onToggleScav: (v: boolean) => void;
  onPickMap: (id: string | null) => void;
  onClose: () => void;
  size: number; // 지도 높이(px)
  onSize: (px: number) => void;
  width?: number; // 카드 지도 가로(px, 0 = 카드 폭) — 11-17
  onWidth?: (px: number) => void;
  fill?: boolean; // 패널이 크기를 정한다 — 크기 슬라이더 숨김
  highlightKey?: string | null; // 시세로 조회한 열쇠 — 지도에서 여는 문 강조
  referencePoint?: ReferenceLocation | null;
  onReference?: (entry?: ReferenceView) => void;
  story: string; // 지도에 띄울 스토리 챕터 id("" = 안 띄움)
  onPickStory: (id: string) => void;
  mini?: boolean; // 미니맵 모드(카드 안에서만 — 나란히 패널은 안 씀)
  onMini?: (v: boolean) => void;
  miniSize?: number;
  onMiniSize?: (px: number) => void;
  mapAlpha?: number; // 0~100
  onMapAlpha?: (v: number) => void;
  textScale?: number; // 11-22 지도 글자 크기 80~200(%)
  onTextScale?: (v: number) => void;
  dragRegion?: boolean; // 미니맵 옮기기 손잡이를 창 끌기 영역으로(고정 모드면 false)
  onMiniClose?: () => void; // 나란히 보기와 함께 띄운 미니맵 창(MiniWindow.tsx) — '펼치기' 대신 ✕(큰 지도는 이미 옆에 있다)
  party?: PartyApi; // 파티 방(친구 위치 공유) — 없으면 버튼도 없음
  companionQuests?: PartyMapQuests[];
  autoShot?: AutoShotStatus | null;
  onToggleAutoShot?: () => void;
};

const BIGME_KEY = "tarkov.radar.bigMe"; // "1" = 내 위치 크게(11-04)
const FIXED_KEY = "tarkov.radar.fixed"; // "1" = 지도 고정(내 화살표가 돈다) · "0" = 바라보는 쪽이 위. 기본 고정

// 11-07 레이드 진영 자동: 이 레이드(raid_ts)에 칩을 이미 맞췄는가 — 지도를 다시 열면 패널이 새로 만들어지므로 모듈에 둔다
let sideAppliedFor: string | null = null;

export function RadarPanel({ data, loading, t, lang, showScav, onToggleScav, onPickMap, onClose, size, onSize, width = 0, onWidth, fill, highlightKey, referencePoint, onReference, story, onPickStory, mini, onMini, miniSize = RADAR_MINI_DEFAULT, onMiniSize, mapAlpha = 100, onMapAlpha, textScale = 100, onTextScale, dragRegion, party, companionQuests, onMiniClose, autoShot, onToggleAutoShot }: Props) {
  const [showParty, setShowParty] = useState(false);
  const [showHelp, setShowHelp] = useState(false); // 지도 사용법 — 나란히에선 파티 창과 같은 자리에 떠서 하나를 열면 다른 하나를 닫는다(12-04)
  // 나란히(fill): 지도 높이를 '패널 − 고정값'이 아니라 실제로 그려진 나머지(머리글·경고·칩·아래 조작부·세로면 목록 열) 높이를
  // 재서 정한다 — 경고 줄이 생겨도 패널 밖으로 넘치지 않게(11-05: 고정값이라 아래가 잘렸다)
  const radarRef = useRef<HTMLDivElement>(null);
  const siteSeen = useRef(false); // 11-10 사이트 스토리 체크 줄 노출 지표(ssh)는 패널을 연 동안 한 번만
  const [fitSize, setFitSize] = useState<number | null>(null);
  // 11-17 나란히 보기 지도 크기 −/＋: 패널에 맞는 크기(fitSize)가 최대, 사용자가 줄인 높이(px)를 따로 기억한다(0 = 최대)
  const [wideCap, setWideCap] = useState<number>(() => {
    try {
      const n = parseInt(localStorage.getItem(WIDE_MAP_CAP_KEY) ?? "", 10);
      return Number.isFinite(n) && n > 0 ? n : 0;
    } catch {
      return 0;
    }
  });
  const pickWideCap = (px: number) => {
    const max = fitSize ?? px;
    const v = px >= max - 9 ? 0 : Math.max(WIDE_MAP_CAP_MIN, px); // 막대는 10px 단위라 최대값에 딱 닿지 않는다 — 한 칸 안이면 최대(0)
    setWideCap(v);
    try {
      localStorage.setItem(WIDE_MAP_CAP_KEY, String(v));
    } catch {}
  };
  const wideSize = Math.min(fitSize ?? size, wideCap > 0 ? wideCap : Infinity);
  // 나란히 보기 지도 가로: 최대 = 목록 열(300)을 뺀 나머지(fitW), 줄이면 그만큼 목록 열이 넓어진다
  const [fitW, setFitW] = useState<number | null>(null);
  const [wideCapW, setWideCapW] = useState<number>(() => {
    try {
      const n = parseInt(localStorage.getItem(WIDE_MAP_CAPW_KEY) ?? "", 10);
      return Number.isFinite(n) && n > 0 ? n : 0;
    } catch {
      return 0;
    }
  });
  const pickWideCapW = (px: number) => {
    const max = fitW ?? px;
    const v = px >= max - 4 ? 0 : Math.max(WIDE_MAP_CAPW_MIN, px);
    setWideCapW(v);
    try {
      localStorage.setItem(WIDE_MAP_CAPW_KEY, String(v));
    } catch {}
  };
  const resetWideMap = () => {
    setWideCap(0);
    setWideCapW(0);
    try {
      localStorage.setItem(WIDE_MAP_CAP_KEY, "0");
      localStorage.setItem(WIDE_MAP_CAPW_KEY, "0");
    } catch {}
  };
  const leftW = wideCapW > 0 ? Math.min(wideCapW, fitW ?? wideCapW) : null;
  // 11-09 통계: 파티 방이 안 쓰이는 게 '몰라서'인지 — 지도를 열 때 파티 버튼이 창 안에 보였나(pbv) / 화면 밖이었나(pbo), 누름(pbc)
  useEffect(() => {
    const id = window.setTimeout(() => {
      const btn = radarRef.current?.querySelector(".radar-party-btn") as HTMLElement | null;
      if (!btn) return;
      const r = btn.getBoundingClientRect();
      const inView = r.height > 0 && r.top >= 0 && r.bottom <= window.innerHeight && r.left >= 0 && r.right <= window.innerWidth;
      stat(inView ? "pbv" : "pbo");
    }, 400); // 첫 그리기·높이 맞춤이 끝난 뒤
    return () => window.clearTimeout(id);
  }, []);
  const [hideBottom, setHideBottom] = useState<boolean>(() => currentWebUi()?.load_map_collapsed(true) ?? false);
  const [hideSide, setHideSide] = useState<boolean>(() => currentWebUi()?.load_map_collapsed(false) ?? false);
  const togglePanel = (setter: React.Dispatch<React.SetStateAction<boolean>>, bottom: boolean) =>
    setter((v) => {
      const n = !v;
      currentWebUi()?.save_map_collapsed(bottom, n);
      return n;
    });
  const measureFit = () => {
    const el = radarRef.current;
    if (!fill || !el) return;
    const wrap = el.querySelector(".radar-mapwrap") as HTMLElement | null;
    if (!wrap) return;
    const top = el.getBoundingClientRect().top;
    let bottom = wrap.getBoundingClientRect().bottom;
    const parts = [...Array.from(el.children), ...Array.from(el.querySelectorAll(".radar-leftcol > *, .radar-mapblock > *"))];
    for (const c of parts) {
      if ((c as HTMLElement).classList?.contains("radar-maprow")) continue;
      bottom = Math.max(bottom, (c as HTMLElement).getBoundingClientRect().bottom);
    }
    const row = el.querySelector(".radar-maprow") as HTMLElement | null;
    const vertical = row ? getComputedStyle(row).flexDirection === "column" : false;
    if (vertical && !hideSide) {
      const sideEl = el.querySelector(".radar-side") as HTMLElement | null;
      if (sideEl) bottom = Math.max(bottom, sideEl.getBoundingClientRect().bottom);
    }
    const extra = Math.max(0, bottom - top - wrap.offsetHeight);
    let avail = el.clientHeight;
    const pane = el.closest(".wide-pane") as HTMLElement | null;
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
  useLayoutEffect(measureFit);
  useEffect(() => {
    const el = radarRef.current;
    if (!fill || !el) return;
    const ro = new ResizeObserver(() => measureFit());
    ro.observe(el);
    const under = el.querySelector(".radar-under");
    if (under) ro.observe(under);
    // 계획·준비 패널·상자 묶음 줄을 열고 닫으면 지도 블록 높이가 바뀐다 — 그때도 다시 잰다
    const block = el.querySelector(".radar-mapblock");
    if (block) ro.observe(block);
    return () => ro.disconnect();
  });
  // 이 맵에 있는 친구(위치가 있는 사람만) — 지도에 그린다. 다른 맵 친구는 파티 패널 목록에만
  const mapId = data?.map?.id ?? null;
  const friendsHere: Friend[] = party && mapId ? party.friends.filter((f) => f.map === mapId && f.x != null) : [];
  const questMode = data?.quest_mode ?? data?.setting_mode ?? "regular";
  const showQuestContent = data?.raid_side !== "scav" || data.raid?.state === "out" || data.raid?.state === "menu";
  const partyQuests = showQuestContent
    ? (party?.showQuests ? partyQuestsForMap(party.questShares, mapId, questMode) : companionQuests)
    : undefined;
  const [fixed, setFixed] = useState<boolean>(() => localStorage.getItem(FIXED_KEY) !== "0");
  const [bigMe, setBigMe] = useState<boolean>(() => localStorage.getItem(BIGME_KEY) === "1");
  // 표시 필터(PMC 탈출구·트랜짓·퀘스트 + 스캐브는 showScav) — 지도 칩과 목록이 한 상태를 쓴다
  const [layers, setLayers] = useState<Layers>(() => {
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
    } catch {}
    return L;
  });
  const toggleLayer = (k: keyof Layers) =>
    setLayers((L) => {
      const n = { ...L, [k]: !L[k] };
      try {
        localStorage.setItem(LAYER_KEY, JSON.stringify(n));
      } catch {}
      return n;
    });
  // 11-07 레이드 진영 자동(PMC/스캐브): 레이드가 바뀌거나 같은 레이드에서 진영 판정이 바뀔 때(11-08: 로그엔 없다가 내 탈출구로
  // 정해짐 등) PMC 탈출구·스캐브 탈출구 칩을 그 진영에 맞춘다. 판정이 안 바뀌는 동안 직접 바꾼 칩은 그대로(지도를 다시 열어도).
  useEffect(() => {
    const side = data?.raid_side;
    // 11-08: 열쇠에 진영도 — 같은 레이드에서 진영 판정이 나중에 바뀌면(로그엔 없다가 내 탈출구로 정해짐 등) 다시 맞춘다
    const key = data?.raid_ts != null && side ? `${data.raid_ts}|${side}` : null;
    if (!side || !key || sideAppliedFor === key) return;
    sideAppliedFor = key;
    const scav = side === "scav";
    setLayers((L) => {
      if (L.pmc === !scav) return L;
      const n = { ...L, pmc: !scav };
      try {
        localStorage.setItem(LAYER_KEY, JSON.stringify(n));
      } catch {}
      return n;
    });
    if (showScav !== scav) onToggleScav(scav);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [data?.raid_side, data?.raid_ts]);
  // 퀘스트 개별 숨김: 목록의 ✕ 로 숨기고, '숨긴 퀘스트 n개' 줄에서 하나씩·전부 복원
  const [hiddenQ, setHiddenQ] = useState<HiddenQuest[]>(loadHidden);
  const [showHidden, setShowHidden] = useState(false);
  const saveHidden = (list: HiddenQuest[]) => {
    setHiddenQ(list);
    try {
      localStorage.setItem(HIDDEN_Q_KEY, JSON.stringify(list));
    } catch {}
  };
  const questKey = (x: RadarTarget) => x.task ?? x.name;
  const hiddenSet = new Set(hiddenQ.map((h) => h.id));
  const [arrowFocusMap, setArrowFocusMap] = useState<Record<string, string[]>>(() => loadArrowFocusMap(localStorage));
  const arrowScopeKey = data?.map?.id ?? "__all__";
  const arrowFocusIds = arrowFocusMap[arrowScopeKey] ?? [];
  const toggleArrowFocus = (id: string) => {
    setArrowFocusMap((prev) => {
      const nextList = toggleArrowFocusList(prev[arrowScopeKey] ?? [], id);
      const next = { ...prev };
      if (nextList.length) next[arrowScopeKey] = nextList;
      else delete next[arrowScopeKey];
      saveArrowFocusMap(localStorage, next);
      return next;
    });
  };
  const clearArrowFocus = () => {
    setArrowFocusMap((prev) => {
      if (!(arrowScopeKey in prev)) return prev;
      const next = { ...prev };
      delete next[arrowScopeKey];
      saveArrowFocusMap(localStorage, next);
      return next;
    });
  };
  const pickBigMe = (v: boolean) => {
    setBigMe(v);
    try {
      localStorage.setItem(BIGME_KEY, v ? "1" : "0");
    } catch {}
  };
  const pickFixed = (v: boolean) => {
    setFixed(v);
    try {
      localStorage.setItem(FIXED_KEY, v ? "1" : "0");
    } catch {}
  };
  const ageBadge = data?.shot ? (
    <span className={`radar-age${data.shot.age > STALE_SEC ? " stale" : ""}`}>{ago(data.shot.age, t)}</span>
  ) : null;
  const closeBtn = (
    <button className="settings-btn" onClick={onClose} title={t.radarClose}>
      <Icon name="back" />
    </button>
  );
  const header = (
    <div className="radar-head radar-head-only">
      {ageBadge}
      {closeBtn}
    </div>
  );

  if (mini) {
    // 지도만 남긴 미니맵 — 상태 안내도 지도 자리 안에서 한 줄로. 도구(옮기기·작게·크게·펼치기)는 마우스를 올렸을 때만(CSS)
    const ready = !!(data && data.folder && (data.shot || data.pre_raid) && data.map);
    const msg = !data ? (loading ? t.hintLoading : t.radarNoShot) : !data.folder ? t.radarNoFolder : !data.shot && !data.pre_raid ? t.radarNoShot : t.radarNoMap;
    if (data && !ready) statEmpty(emptyKey(data));
    const badge = !ready ? null : !data!.shot ? { text: t.radarPreRaidShort, title: t.radarPreRaid } : data!.shot.age > STALE_SEC ? { text: ago(data!.shot.age, t), title: t.radarStale } : null;
    return (
      <div className="radar radar-mini" style={{ width: miniSize }}>
        {ready && (
          <RadarMap data={data!} lang={lang} t={t} showScav={showScav} onToggleScav={onToggleScav} layers={layers} onToggleLayer={toggleLayer} showQuestContent={showQuestContent} hiddenQuests={hiddenSet} arrowFocusIds={arrowFocusIds} onToggleArrowFocus={toggleArrowFocus} onClearArrowFocus={clearArrowFocus} size={miniSize} fixed={fixed} highlightKey={highlightKey} bigMe={bigMe} mini mapAlpha={mapAlpha / 100} friends={friendsHere} partyQuests={partyQuests} onReference={onReference} />
        )}
        <WasmPanel name="mini-controls" data={{
          t: panelStrings(t, ["radarMini"]), size: miniSize, min: RADAR_MINI_MIN, max: RADAR_MINI_MAX,
          drag: Boolean(dragRegion), separate: Boolean(onMiniClose), empty: ready ? null : msg, badge,
        }} onAction={(event: { kind: "drag" | "close" } | { kind: "resize"; size: number }) => {
          if (event.kind === "resize") onMiniSize?.(event.size);
          if (event.kind === "drag") getCurrentWindow().startDragging().catch(() => {});
          if (event.kind === "close") {
            if (onMiniClose) onMiniClose();
            else onMini?.(false);
          }
        }} />
      </div>
    );
  }

  if (!data) {
    return (
      <div className="radar">
        {header}
        <div className="hint">{loading ? t.hintLoading : t.radarNoShot}</div>
      </div>
    );
  }

  const mapPicker = (
    <WasmPanel name="map-picker" data={{
      label: t.radarPickMap, selected: data.map_source === "manual" && data.map ? data.map.id : "",
      choices: [{ id: "", name: data.map_source === "log" && data.map ? `${t.radarFromLog}: ${data.map.name}` : t.radarPickMap }, ...data.maps],
    }} onAction={(map: string) => {
        if (map) stat("mpk");
        onPickMap(map || null);
      }}
    />
  );


  const fixedCtl = (
    <label className="radar-chk" title={t.radarFixedHint}>
      <input type="checkbox" checked={fixed} onChange={(e) => pickFixed(e.target.checked)} /> {t.radarFixed}
    </label>
  );
  const bigMeCtl = (
    <label className="radar-chk" title={t.radarBigMeHint}>
      <input type="checkbox" checked={bigMe} onChange={(e) => pickBigMe(e.target.checked)} /> {t.radarBigMe}
    </label>
  );

  // 목록은 퀘스트 목표만(퀘스트 칩·개별 숨김을 따른다). 11-06 사용자: '탈출구까지 나와 목록이 너무 길어 가려지는 게 많다'
  // → 탈출구·트랜짓은 지도 위 표시로만. 퀘스트가 없을 때 이유는 지도 칩 아래 안내 줄(RadarMap questNote)이 알려 준다.
  const visible = (data.targets ?? []).filter((x) => x.kind === "quest" && !x.alt && layers.quests && !hiddenSet.has(questKey(x)));
  const activeArrowFocus = activeArrowFocusSet(visible, arrowFocusIds);
  const heading = data.shot?.heading ?? null;
  const stale = (data.shot?.age ?? 0) > STALE_SEC;
  type QuestAction = { kind: "guide"; slug: string } | { kind: "pin" | "restore" | "reference"; id: string } | { kind: "hide"; id: string; name: string } | { kind: "restore_all" | "clear_focus" | "toggle_hidden" };
  const targetList = showQuestContent && <WasmPanel name="map-quests" data={{
    t: panelStrings(t, ["radar"], ["refTitle"]), fit: Boolean(fill), hidden: hiddenQ, showHidden, focusCount: activeArrowFocus.size, hasHeading: heading !== null,
    quests: visible.slice(0, fill ? 40 : 8).map((quest) => ({
      id: questKey(quest), name: quest.name, story: quest.story, objective: quest.objective, cand: quest.cand, keys: quest.keys, flags: condLabels(quest, t),
      slug: quest.slug, reference: Boolean(onReference && quest.task && !quest.story), pinned: activeArrowFocus.has(questKey(quest)), dist: quest.dist, rel: quest.rel, dy: quest.dy,
    })),
  }} onAction={(event: QuestAction) => {
    switch (event.kind) {
      case "guide":
        stat("gq");
        void openUrl(guideQuestUrl(lang, event.slug)).catch(() => {});
        break;
      case "reference": onReference?.({ kind: "quest", id: event.id }); break;
      case "pin": toggleArrowFocus(event.id); break;
      case "hide":
        if (!hiddenSet.has(event.id)) saveHidden([...hiddenQ, { id: event.id, name: event.name }]);
        break;
      case "restore": saveHidden(hiddenQ.filter((quest) => quest.id !== event.id)); break;
      case "restore_all": saveHidden([]); break;
      case "clear_focus": clearArrowFocus(); break;
      case "toggle_hidden": setShowHidden((value) => !value); break;
    }
  }} />;
  // 맵 선택·스토리·크기·고정·내 위치 크게·지도 불투명도·파티·미니맵·사용법 — 카드는 지도 아래, 나란히는 오른쪽 열 위
  // (나란히 패널은 지도 높이를 '패널 − 210px'로 잡아서, 아래에 붙이면 파티 패널 등이 잘렸다 — 11-05 피드백)
  // 11-11 통계: 지도를 열 때 파티 버튼이 화면 밖 13/23명. 실측(창 731): 카드 내용 1,191px — 목표 목록 396px(한 줄에 설명 3줄)과
  // 위아래로 쌓인 조작부 234px 때문에 파티 버튼이 창 아래 410px 밖(카드 안 스크롤)이었다.
  // → 자주 쓰는 도구(맵·스토리·크기·파티·미니맵)는 한 줄로 지도 바로 아래(파티 창도 그 바로 밑), 목록은 그다음, 덜 만지는 것은 맨 아래
  // 11-18 파티·미니맵 버튼 — 지도가 그려질 때는 지도 아래 도구 줄(레이드 준비·내 라벨·지도 크기 옆)로, 지도가 아직 없을 때
  // (스크린샷·맵 없음 — 레이드 전에 파티 방부터 들어가는 경우)는 맵 선택 줄에 둔다
  const partyBtn = party && (
    <button type="button" className={`radar-mini-btn radar-party-btn${showParty || party.code ? " on" : ""}`} onClick={() => {
      if (!showParty) stat("pbc");
      if (!showParty && fill) setShowHelp(false);
      setShowParty((v) => !v);
    }} aria-expanded={showParty} data-tool="party">
      👥 {t.partyBtn}
      {party.code ? ` · ${party.friends.filter((f) => f.online).length + 1}` : ""}
    </button>
  );
  const miniBtn = onMini && !fill && (
    <button type="button" className="radar-mini-btn" onClick={() => onMini(true)} title={t.radarMiniHint} data-tool="mini">
      <Icon name="map" /> {t.radarMini}
    </button>
  );
  const sideBtns = (
    <>
      {partyBtn}
      {miniBtn}
    </>
  );
  const partyPanel = party && showParty ? <PartyPanel party={party} t={t} data={data} hidden={hiddenSet} /> : null;
  const toolbarOf = (withBtns: boolean) => (
    <>
      <div className="radar-foot">
          {mapPicker}
          {/* 스토리(메인 퀘스트) 챕터 — 게임이 스토리 진행을 로그에 안 남겨 자동 감지가 안 된다 → 진행 중인 챕터를 직접 고른다 */}
          {showQuestContent && (data.story_chapters?.length ?? 0) > 0 && (
            <WasmPanel name="map-picker" data={{
              label: t.radarStoryPick, title: t.radarStoryHint,
              selected: story === "all" || story === "auto" || data.story_chapters?.some((chapter) => chapter.id === story) ? story : "",
              choices: [{ id: "", name: t.radarStoryOff }, { id: "auto", name: t.radarStoryAuto }, ...(data.story_chapters ?? []).map(({ id, name }) => ({ id, name: `${t.radarStory}: ${name}` })), { id: "all", name: t.radarStoryAll }],
            }} onAction={(id: string) => { stat("stc"); onPickStory(id); }} />
          )}
          {withBtns && sideBtns}
        </div>
      </>
  );
  const toolbar = toolbarOf(false); // 지도가 있는 화면 — 버튼은 도구 줄에
  // 덜 만지는 것 — 카드에선 목표 목록 아래 맨 끝
  const moreControls = (
    <>
        {fixedCtl}
        {bigMeCtl}
        {onMapAlpha && (
          <label className="radar-size" title={t.radarMapOpacityHint}>
            <span>{t.radarMapOpacity}</span>
            <input type="range" min={0} max={100} step={5} value={mapAlpha} onChange={(e) => onMapAlpha(Number(e.target.value))} aria-label={t.radarMapOpacity} />
            <span className="radar-size-val">{mapAlpha}%</span>
          </label>
        )}
        {onTextScale && (
          <label className="radar-size" title={t.radarTextScaleHint}>
            <span>{t.radarTextScale}</span>
            <input type="range" min={80} max={200} step={10} value={textScale} onChange={(e) => onTextScale(Number(e.target.value))} aria-label={t.radarTextScale} />
            <span className="radar-size-val">{textScale}%</span>
          </label>
        )}
        {/* 긴 사용법 안내는 접어 둔다 — 칩·슬라이더·맵 선택과 함께 한 화면에 있으면 하단이 복잡하다(11-02 점검) */}
        {/* 12-04 안내 문단은 상자 하나(radar-help-body)에 — 나란히에선 이 상자가 지도 위에 뜨는데, 문단마다 띄우면 같은 자리에서 서로 덮었다 */}
        <details className="radar-help" open={showHelp}>
          <summary onClick={(e) => {
            e.preventDefault();
            if (!showHelp && fill) setShowParty(false);
            setShowHelp(!showHelp);
          }}>{t.radarHelp}</summary>
          <div className="radar-help-body">
            <div className="radar-note">{t.radarMapNote}</div>
            <div className="radar-note">{t.radarMyExitsNote}</div>
          </div>
        </details>
        {MAP_SETUP_HELP_ON && (<>
        <details className="radar-help">
          <summary>{t.setupTitle}</summary>
          <SetupCheck t={t} />
        </details>
        <details className="radar-help">
          <summary>{t.safetyTitle}</summary>
          <SafetyNote t={t} />
        </details>
        </>)}
      </>
  );
  const controls = (
    <>
      {toolbar}
      {moreControls}
    </>
  );
  const controlsNoMap = (
    <>
      {toolbarOf(true)}
      {partyPanel && <div className="radar-party-inline">{partyPanel}</div>}
      {moreControls}
    </>
  );
  // 11-27 시즌 2 대비 하루 요약(세션당 1번): 스토리 '자동'인데 로그로 추정한 챕터가 없음 sa0 · 있음 sau — 게임 패치로 스토리 경고 줄이
  // 없어지면(story_progress 가 읽는 신호) sa0 만 늘어 조용한 고장을 다음 날 알 수 있다
  if (showQuestContent && story === "auto" && data.story_auto) statEmpty(data.story_auto.length ? "sau" : "sa0");
  // 11-06 친구 시험 피드백 '맵을 고르기 전엔 지도 옵션이 안 뜬다' — 스크린샷 폴더·스크린샷·맵이 아직 없어도 안내 문구 아래에
  // 맵 선택·크기·고정·내 위치 크게·불투명도·파티·미니맵을 그대로 보여 준다(레이드 전에 파티 방부터 들어가는 경우 등).
  // 전엔 이 세 경우에 패널이 옵션을 만들기 전에 끝나 머리글과 안내 한 줄만 보였다.
  const mapPreview = data.map && (data.map_source === "manual" || data.map.id === referencePoint?.map);
  const noMapHint = mapPreview ? null : !data.folder ? t.radarNoFolder : !data.shot && !data.pre_raid ? t.radarNoShot : !data.map ? t.radarNoMap : null;
  if (noMapHint) {
    statEmpty(emptyKey(data));
    return (
      <div className="radar" ref={radarRef}>
        {header}
        {error(data, t)}
        <div className="hint">{noMapHint}</div>
        {controlsNoMap}
      </div>
    );
  }
  const mapAge = data.shot ? { text: ago(data.shot.age, t), stale: data.shot.age > STALE_SEC } : null;
  return (
    <div className="radar" ref={radarRef}>
      {error(data, t)}
      {stale && <div className="radar-warn">{t.radarStale}</div>}
      {/* 11-08 레이드 로딩 화면에서 맵을 미리 띄운 상태 — 위치·방향은 첫 스크린샷부터 */}
      {!data.shot && data.pre_raid && <div className="hint">{t.radarPreRaid}</div>}
      {data.shot && heading == null && <div className="hint">{t.radarDirUnknown}</div>}
      {showQuestContent && story === "auto" && data.story_auto && data.story_auto.length === 0 && <div className="hint">{t.radarStoryAutoNone}</div>}
      {/* 11-10 사이트에서 체크한 스토리 목표는 지도에서 뺀다 — 몇 개 뺐는지 + 다시 보이기(지표 ssh 노출·ssc 다시 보이기) */}
      {showQuestContent && story && (data.story_site_hidden ?? 0) > 0 && (
        <div className="hint" ref={(el) => { if (el && !siteSeen.current) { siteSeen.current = true; stat("ssh"); } }}>
          {t.radarStorySite.replace("{n}", String(data.story_site_hidden))}{" "}
          <button type="button" className="radar-link" onClick={() => {
            stat("ssc");
            fetch(`${PYTHON_API}/progress/story`, { method: "POST", headers: { "Content-Type": "application/json" }, body: JSON.stringify({ v: 1, clear: true }) }).catch(() => {});
          }}>{t.radarStorySiteShow}</button>
        </div>
      )}
      {fill ? (
        <div className={`radar-maprow${leftW != null ? " capw" : ""}`}>
          <div className="radar-leftcol" style={leftW != null ? { flex: "0 0 auto", width: leftW } : undefined}>
            <RadarMap data={data} lang={lang} t={t} showScav={showScav} onToggleScav={onToggleScav} layers={layers} onToggleLayer={toggleLayer} hiddenQuests={hiddenSet} arrowFocusIds={arrowFocusIds} onToggleArrowFocus={toggleArrowFocus} onClearArrowFocus={clearArrowFocus} size={wideSize} fixed={fixed} highlightKey={highlightKey} bigMe={bigMe} mapAlpha={mapAlpha / 100} friends={friendsHere} partyQuests={partyQuests}
              referencePoint={referencePoint} onReference={onReference} showQuestContent={showQuestContent}
              onSize={pickWideCap} sizeRange={[WIDE_MAP_CAP_MIN, fitSize ?? wideSize]} onWidth={pickWideCapW} widthRange={[WIDE_MAP_CAPW_MIN, fitW ?? WIDE_MAP_CAPW_MIN]} onSizeReset={resetWideMap} extraTools={sideBtns}
              partyPanel={partyPanel}
              hideBottom={hideBottom} onToggleBottom={() => togglePanel(setHideBottom, true)}
              hideSide={hideSide} onToggleSide={() => togglePanel(setHideSide, false)}
              mapAge={hideSide ? mapAge : null} onMapClose={hideSide ? onClose : undefined}
              autoShot={autoShot ?? data.auto_shot ?? null} onToggleAutoShot={onToggleAutoShot} />
            {!hideBottom && <div className="radar-under">{controls}</div>}
          </div>
          {!hideSide && (
            <div className="radar-side">
              <div className="radar-side-in">
                <div className="radar-side-head">
                  {ageBadge}
                  {closeBtn}
                </div>
                {targetList}
              </div>
            </div>
          )}
        </div>
      ) : (
        <>
          <RadarMap data={data} lang={lang} t={t} showScav={showScav} onToggleScav={onToggleScav} layers={layers} onToggleLayer={toggleLayer} hiddenQuests={hiddenSet} arrowFocusIds={arrowFocusIds} onToggleArrowFocus={toggleArrowFocus} onClearArrowFocus={clearArrowFocus} size={size} fixed={fixed} highlightKey={highlightKey} bigMe={bigMe} mapAlpha={mapAlpha / 100} friends={friendsHere} partyQuests={partyQuests}
            referencePoint={referencePoint} onReference={onReference} showQuestContent={showQuestContent}
            onSize={(px) => { const v = Math.max(RADAR_SIZE_MIN, Math.min(RADAR_SIZE_MAX, px)); if (v !== size) onSize(v); }} sizeRange={[RADAR_SIZE_MIN, RADAR_SIZE_MAX]}
            width={width || undefined} widthRange={[RADAR_WIDTH_MIN, RADAR_WIDTH_MAX]}
            onWidth={onWidth ? (px) => { const v = Math.max(RADAR_WIDTH_MIN, Math.min(RADAR_WIDTH_MAX, px)); if (v !== width) onWidth(v); } : undefined}
            onSizeReset={() => { onWidth?.(0); onSize(RADAR_SIZE_DEFAULT); }} extraTools={sideBtns}
            partyPanel={partyPanel}
            hideBottom={hideBottom} onToggleBottom={() => togglePanel(setHideBottom, true)}
            mapAge={mapAge} onMapClose={onClose}
            autoShot={autoShot ?? data.auto_shot ?? null} onToggleAutoShot={onToggleAutoShot} />
          {!hideBottom && (
            <>
              {toolbar}
              {targetList}
              {moreControls}
            </>
          )}
        </>
      )}
    </div>
  );
}

function error(data: RadarState, t: Strings) {
  if (data.error) statEmpty("rde");
  return data.error ? <div className="radar-warn">{t.radarDataError}</div> : null;
}

type PartyAction =
  | { kind: "name"; value: string }
  | { kind: "apply_name" | "create" | "leave" | "copy" | "resume" | "export_quests" }
  | { kind: "join"; code: string }
  | { kind: "alias"; id: string; value: string }
  | { kind: "share" | "show_quests"; enabled: boolean }
  | { kind: "copy_quests" | "import_quests"; code: string }
  | { kind: "remove_quests"; id: string };

function PartyPanel({ party, t, data, hidden }: { party: PartyApi; t: Strings; data: RadarState; hidden: Set<string> }) {
  const maps = data.maps;
  const mapId = data.map?.id ?? null;
  const mode = data.quest_mode ?? data.setting_mode ?? "regular";
  const canExport = Boolean(mapId && !data.light && !data.error && data.active_quests != null && party.me && party.status === "on");
  const copy = (code: string) => navigator.clipboard?.writeText(code).then(() => true, () => false) ?? false;
  function handle(event: PartyAction) {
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
      case "remove_quests": return party.removeQuests(event.id);
      case "copy_quests": return copy(event.code);
      case "export_quests": {
        if (!canExport || !mapId || !party.code || !party.me) return;
        const goals = data.targets.flatMap(({ kind, stale, task, name, objective, x, y, z }) => {
          if (kind !== "quest" || stale || hidden.has(task ?? name) || x == null || z == null) return [];
          const p: [number, number, number] = [x, y ?? 0, z];
          if (!p.every(Number.isFinite)) return [];
          return [{ name: name.replace(/\s+/g, " ").trim(), objective: objective?.replace(/\s+/g, " ").trim() ?? "", p }];
        });
        return currentWebUi()?.encode_party_quests({ room: party.code, mid: party.me.mid, map: mapId, mode, at: Date.now(), goals });
      }
      case "import_quests": {
        const snapshot = currentWebUi()?.decode_party_quests(event.code);
        if (!snapshot || (snapshot.map !== mapId && !maps.some((map) => map.id === snapshot.map))) return "invalid";
        return party.importQuests(snapshot);
      }
    }
  }

  return <WasmPanel name="party" data={{
    t: panelStrings(t, ["party", "radarAgo"]), maps, mapId, defaultName: defaultPartyName(),
    name: party.name, code: party.code, status: party.status, pauseWhy: party.pauseWhy, share: party.share, me: party.me, friends: party.friends,
    quests: {
      canExport, mode, show: party.showQuests,
      shares: party.questShares.map(({ id, name, color, map, mode, goals }) => ({
        id, name, color, map: maps.find((entry) => entry.id === map)?.name ?? map, mode, count: goals.length,
      })),
    },
  }} onAction={handle} />;
}
