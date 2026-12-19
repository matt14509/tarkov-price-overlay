import { element } from "./view.js";
// 루팅 계획(11-13 지도 기능 계획 5·6단계): 지도에서 고른 지점을 순서대로 이은 '내 경로'.
// 스폰 무리에 붙여 두면, 레이드 첫 스크린샷 좌표가 그 스폰 근처일 때 자동으로 뜬다(유저 스캐브 파밍용).
// 전부 이 PC 의 localStorage 에만 둔다(서버 호출 없음). 공유는 글자 코드 복사·붙여넣기.
// 유캐브 보조: 이번 레이드 '내 탈출구' 중 가장 가까운 것을 경로 끝에 잇고, 남은 시간으로 갈 수 있는 지점을 어림하고,
// 경로가 지뢰밭을 지나거나 보스 구역 근처면 경고한다.
import { panelStrings, rustUi, WasmPanel } from "./WasmPanel.js";
export const PLAN_KEY = "tarkov.radar.plans";
export const PLAN_REACH_M = 15; // 이 안에 들어오면 그 지점은 '지남'
export const PLAN_SPAWN_M = 80; // 첫 스크린샷이 스폰 무리 중심에서 이 안이면 그 스폰으로 본다
export const loadPlans = () => rustUi().load_route_plans();
export const savePlans = (plans) => rustUi().save_route_plans(plans);
export const newPlanId = () => rustUi().new_route_id();
export const nearestGroup = (groups, x, z, max = PLAN_SPAWN_M) => rustUi().nearest_spawn_group(groups, x, z, max);
export const planExit = (plan, extracts, mine, me) => rustUi().route_exit(plan, extracts, mine ? [...mine] : null, me);
export const planWarnings = (plan, exit, hazards, bosses) => rustUi().route_warnings(plan, exit, hazards, bosses);
export const planCode = (plan) => rustUi().route_code(plan);
export const planFromCode = (code) => rustUi().route_from_code(code);
/** 지도 위 경로: 지점을 잇는 선 + 번호. 지난 지점은 흐리게, 내 위치 → 다음 지점은 점선, 마지막 지점 → 내 탈출구도 점선 */
export function PlanOverlay({ plan, done, me, exit, warns, toScreen }) {
    const hazards = [...new Set(warns.filter((warning) => warning.kind === "mine").map((warning) => warning.at))];
    return element(WasmPanel, { name: "plan-overlay", svg: true, data: { points: plan.stops.map((stop) => toScreen(stop.p[0], stop.p[2])), done: [...done], me: me ? toScreen(me.x, me.z) : null, exit: exit ? toScreen(exit.p[0], exit.p[2]) : null, hazards } });
}
export function PlanPanel({ t, plans, plan, done, hereGroup, me, exit, warns, autoLeftSec, keys, onSelect, onNew, onChange, onDelete, onAddMe, onImport, onResetDone }) {
    function handle(event) {
        switch (event.kind) {
            case "select": return onSelect(event.id || null);
            case "new": return onNew();
            case "delete": return onDelete(event.id);
            case "rename":
                if (plan)
                    onChange({ ...plan, name: event.name });
                return;
            case "add_me": return onAddMe();
            case "set_spawn":
                if (plan)
                    onChange({ ...plan, spawn: event.id });
                return;
            case "move": {
                if (!plan || !plan.stops[event.from] || !plan.stops[event.to])
                    return;
                const stops = plan.stops.slice();
                [stops[event.from], stops[event.to]] = [stops[event.to], stops[event.from]];
                return onChange({ ...plan, stops });
            }
            case "remove":
                if (plan)
                    onChange({ ...plan, stops: plan.stops.filter((_, index) => index !== event.index) });
                return;
            case "reset_done": return onResetDone();
            case "copy": return plan && navigator.clipboard ? navigator.clipboard.writeText(planCode(plan)).then(() => true, () => false) : false;
            case "import": {
                const imported = planFromCode(event.code);
                if (!imported)
                    return false;
                onImport(imported);
                return true;
            }
        }
    }
    return element(WasmPanel, { name: "loot-plan", data: { t: panelStrings(t, ["radarPlan"]), plans, plan, done: [...done], hereId: hereGroup?.id ?? null, me, exit, warns, autoLeftSec, keys }, onAction: handle });
}
