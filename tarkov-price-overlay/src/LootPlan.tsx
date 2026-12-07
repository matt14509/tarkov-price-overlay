// 루팅 계획(11-13 지도 기능 계획 5·6단계): 지도에서 고른 지점을 순서대로 이은 '내 경로'.
// 스폰 무리에 붙여 두면, 레이드 첫 스크린샷 좌표가 그 스폰 근처일 때 자동으로 뜬다(유저 스캐브 파밍용).
// 전부 이 PC 의 localStorage 에만 둔다(서버 호출 없음). 공유는 글자 코드 복사·붙여넣기.
// 유캐브 보조: 이번 레이드 '내 탈출구' 중 가장 가까운 것을 경로 끝에 잇고, 남은 시간으로 갈 수 있는 지점을 어림하고,
// 경로가 지뢰밭을 지나거나 보스 구역 근처면 경고한다.
import { panelStrings, WasmPanel } from "./WasmPanel";

type Strings = { [k: string]: string };
type P3 = [number, number, number];
export type PlanStop = { p: P3; name: string };
export type LootPlan = { id: string; map: string; name: string; spawn: string | null; stops: PlanStop[] };
export type SpawnGroup = { id: string; c: [number, number]; n: number; p: number; s: number }; // p·s = PMC·스캐브 지점 수
export type PlanExit = { name: string; p: P3 };
export type PlanWarn = { at: number; kind: "mine" | "boss"; text: string }; // at = 지점 번호(0부터). mine 은 at → at+1 구간

export const PLAN_KEY = "tarkov.radar.plans";
export const PLAN_REACH_M = 15; // 이 안에 들어오면 그 지점은 '지남'
export const PLAN_SPAWN_M = 80; // 첫 스크린샷이 스폰 무리 중심에서 이 안이면 그 스폰으로 본다
const BOSS_NEAR_M = 35;
const CODE_PREFIX = "TPO-PLAN1:";

export function loadPlans(): LootPlan[] {
  try {
    const v = JSON.parse(localStorage.getItem(PLAN_KEY) || "[]");
    return Array.isArray(v) ? v.filter((p) => p && typeof p.id === "string" && Array.isArray(p.stops)) : [];
  } catch {
    return [];
  }
}

export function savePlans(plans: LootPlan[]): void {
  try {
    localStorage.setItem(PLAN_KEY, JSON.stringify(plans));
  } catch {
    /* 저장 실패는 무시 */
  }
}

export const newPlanId = (): string => Date.now().toString(36) + Math.random().toString(36).slice(2, 6);

export function nearestGroup(groups: SpawnGroup[] | undefined, x: number, z: number, max = PLAN_SPAWN_M): SpawnGroup | null {
  let best: SpawnGroup | null = null;
  let bd = max;
  for (const g of groups ?? []) {
    const d = Math.hypot(g.c[0] - x, g.c[1] - z);
    if (d <= bd) {
      bd = d;
      best = g;
    }
  }
  return best;
}

/** 이번 레이드 내 탈출구 중, 경로 마지막 지점(없으면 내 위치)에서 가장 가까운 것. 내 탈출구를 모르면 null */
export function planExit(plan: LootPlan, extracts: { name: string; en?: string; p: P3 }[], mine: Set<string> | null, me: { x: number; z: number } | null): PlanExit | null {
  if (!mine) return null;
  const last = plan.stops.length ? plan.stops[plan.stops.length - 1].p : me ? ([me.x, 0, me.z] as P3) : null;
  if (!last) return null;
  let best: PlanExit | null = null;
  let bd = Infinity;
  for (const e of extracts) {
    if (!e.en || !mine.has(e.en)) continue;
    const d = Math.hypot(e.p[0] - last[0], e.p[2] - last[2]);
    if (d < bd) {
      bd = d;
      best = { name: e.name, p: e.p };
    }
  }
  return best;
}

function inPoly(x: number, z: number, poly: [number, number][]): boolean {
  let inside = false;
  for (let i = 0, j = poly.length - 1; i < poly.length; j = i++) {
    const [xi, zi] = poly[i];
    const [xj, zj] = poly[j];
    if (zi > z !== zj > z && x < ((xj - xi) * (z - zi)) / (zj - zi) + xi) inside = !inside;
  }
  return inside;
}

/** 경로 경고: 구간이 지뢰밭 윤곽을 지나는지(5m 간격으로 찍어 봄) · 지점이 보스 구역 점에서 BOSS_NEAR_M 안인지 */
export function planWarnings(
  plan: LootPlan,
  exit: PlanExit | null,
  hazards: { name: string; type: string; outline: [number, number][] }[],
  bosses: { name: string; pts: [number, number][]; bosses: { name: string; chance: number }[]; anywhere?: boolean }[],
): PlanWarn[] {
  const pts: P3[] = [...plan.stops.map((s) => s.p), ...(exit ? [exit.p] : [])];
  const mines = hazards.filter((h) => h.type === "minefield" && h.outline.length >= 3);
  const out: PlanWarn[] = [];
  for (let i = 0; i + 1 < pts.length; i++) {
    const [ax, , az] = pts[i];
    const [bx, , bz] = pts[i + 1];
    const n = Math.max(1, Math.ceil(Math.hypot(bx - ax, bz - az) / 5));
    const hit = mines.find((h) => {
      for (let k = 0; k <= n; k++) if (inPoly(ax + ((bx - ax) * k) / n, az + ((bz - az) * k) / n, h.outline)) return true;
      return false;
    });
    if (hit) out.push({ at: i, kind: "mine", text: hit.name });
  }
  plan.stops.forEach((s, i) => {
    const z = bosses.find((b) => !b.anywhere && b.pts.some((q) => Math.hypot(q[0] - s.p[0], q[1] - s.p[2]) <= BOSS_NEAR_M));
    if (z) out.push({ at: i, kind: "boss", text: z.bosses.slice(0, 2).map((b) => `${b.name} ${Math.round(b.chance * 100)}%`).join(", ") });
  });
  return out;
}

export function planCode(p: LootPlan): string {
  const body = JSON.stringify({ m: p.map, n: p.name, s: p.spawn, t: p.stops.map((x) => [x.p[0], x.p[1], x.p[2], x.name]) });
  return CODE_PREFIX + btoa(unescape(encodeURIComponent(body)));
}

export function planFromCode(code: string): LootPlan | null {
  try {
    const c = code.trim();
    if (!c.startsWith(CODE_PREFIX)) return null;
    const o = JSON.parse(decodeURIComponent(escape(atob(c.slice(CODE_PREFIX.length)))));
    if (typeof o.m !== "string" || !Array.isArray(o.t)) return null;
    const stops: PlanStop[] = o.t
      .filter((x: unknown) => Array.isArray(x) && x.length >= 3 && [0, 1, 2].every((i) => Number.isFinite(Number((x as unknown[])[i]))))
      .slice(0, 200)
      .map((x: unknown[]) => ({ p: [Number(x[0]), Number(x[1]), Number(x[2])], name: String(x[3] ?? "").slice(0, 80) }));
    return { id: newPlanId(), map: o.m, name: String(o.n ?? "").slice(0, 60), spawn: typeof o.s === "string" ? o.s : null, stops };
  } catch {
    return null;
  }
}

/** 지도 위 경로: 지점을 잇는 선 + 번호. 지난 지점은 흐리게, 내 위치 → 다음 지점은 점선, 마지막 지점 → 내 탈출구도 점선 */
export function PlanOverlay({ plan, done, me, exit, warns, toScreen }: { plan: LootPlan; done: Set<number>; me: { x: number; z: number } | null; exit: PlanExit | null; warns: PlanWarn[]; toScreen: (x: number, z: number) => { x: number; y: number } }) {
  const hazards = [...new Set(warns.filter((warning) => warning.kind === "mine").map((warning) => warning.at))];
  return <WasmPanel name="plan-overlay" svg data={{ points: plan.stops.map((stop) => toScreen(stop.p[0], stop.p[2])), done: [...done], me: me ? toScreen(me.x, me.z) : null, exit: exit ? toScreen(exit.p[0], exit.p[2]) : null, hazards }} />;
}

type PanelProps = {
  t: Strings;
  plans: LootPlan[]; // 이 맵의 계획
  plan: LootPlan | null;
  done: Set<number>;
  hereGroup: SpawnGroup | null; // 지금 내 위치가 속한 스폰 무리(없으면 null)
  me: { x: number; z: number } | null;
  exit: PlanExit | null;
  warns: PlanWarn[];
  keys: { name: string; own: boolean }[]; // 경로 지점 근처 잠긴 문의 열쇠(가졌는지 표시)
  autoLeftSec: number | null; // 로그로 어림한 남은 레이드 시간(PMC 만). 직접 넣은 값이 있으면 그 값이 우선
  onSelect: (id: string | null) => void;
  onNew: () => void;
  onChange: (p: LootPlan) => void;
  onDelete: (id: string) => void;
  onAddMe: () => void;
  onImport: (p: LootPlan) => void;
  onResetDone: () => void;
};

type PlanAction =
  | { kind: "select" | "delete"; id: string }
  | { kind: "new" | "add_me" | "reset_done" | "copy" }
  | { kind: "rename"; name: string }
  | { kind: "set_spawn"; id: string | null }
  | { kind: "move"; from: number; to: number }
  | { kind: "remove"; index: number }
  | { kind: "import"; code: string };

export function PlanPanel({ t, plans, plan, done, hereGroup, me, exit, warns, autoLeftSec, keys, onSelect, onNew, onChange, onDelete, onAddMe, onImport, onResetDone }: PanelProps) {
  function handle(event: PlanAction): void | boolean | Promise<boolean> {
    switch (event.kind) {
      case "select": return onSelect(event.id || null);
      case "new": return onNew();
      case "delete": return onDelete(event.id);
      case "rename": if (plan) onChange({ ...plan, name: event.name }); return;
      case "add_me": return onAddMe();
      case "set_spawn": if (plan) onChange({ ...plan, spawn: event.id }); return;
      case "move": {
        if (!plan || !plan.stops[event.from] || !plan.stops[event.to]) return;
        const stops = plan.stops.slice();
        [stops[event.from], stops[event.to]] = [stops[event.to], stops[event.from]];
        return onChange({ ...plan, stops });
      }
      case "remove": if (plan) onChange({ ...plan, stops: plan.stops.filter((_, index) => index !== event.index) }); return;
      case "reset_done": return onResetDone();
      case "copy": return plan && navigator.clipboard ? navigator.clipboard.writeText(planCode(plan)).then(() => true, () => false) : false;
      case "import": {
        const imported = planFromCode(event.code);
        if (!imported) return false;
        onImport(imported);
        return true;
      }
    }
  }

  return <WasmPanel name="loot-plan" data={{ t: panelStrings(t, ["radarPlan"]), plans, plan, done: [...done], hereId: hereGroup?.id ?? null, me, exit, warns, autoLeftSec, keys }} onAction={handle} />;
}
