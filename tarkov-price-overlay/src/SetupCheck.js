import { element, fragment } from "./view.js";
import { effect as viewEffect, reference as viewRef, state as viewState } from "./view.js";
import { ENGINE_API } from "./engine.js";
import { stat } from "./statBus.js";
import { loadWebUi, panelStrings, WasmPanel } from "./WasmPanel.js";
export function SetupCheck({ t }) {
    const host = viewRef(null);
    const view = viewRef(null);
    const strings = viewRef(t);
    const [unavailable, setUnavailable] = viewState(false);
    strings.current = t;
    viewEffect(() => {
        const element = host.current;
        if (!element)
            return;
        let cancelled = false;
        void loadWebUi().then((module) => {
            if (!cancelled) {
                view.current = module.mount_setup_check(element, panelStrings(strings.current, ["setup"]), () => `${ENGINE_API}/diag/setup`, stat);
            }
        }).catch(() => {
            if (!cancelled)
                setUnavailable(true);
        });
        return () => {
            cancelled = true;
            view.current?.free();
            view.current = null;
        };
    }, []);
    viewEffect(() => {
        view.current?.update(panelStrings(t, ["setup"]));
    }, [t]);
    return element(fragment, null,
        element("div", { ref: host }),
        unavailable && element("div", { className: "setup-row bad", role: "status" }, t.setupErr));
}
/** 안전 안내: 이 앱이 읽는 것과 읽지 않는 것. 과장 없이 — 게임사 공식 확인은 없다는 점까지 적는다 */
export function SafetyNote({ t }) {
    return element(WasmPanel, { name: "safety-note", data: panelStrings(t, ["safety"]) });
}
