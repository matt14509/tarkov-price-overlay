import { useEffect, useRef, useState } from "react";
import { PYTHON_API } from "./engine";
import { stat } from "./statBus";
import { loadWebUi, panelStrings, WasmPanel } from "./WasmPanel";

type Strings = Record<string, string>;
type SetupView = {
  update(strings: Strings): void;
  free(): void;
};
export function SetupCheck({ t }: { t: Strings }) {
  const host = useRef<HTMLDivElement>(null);
  const view = useRef<SetupView | null>(null);
  const strings = useRef(t);
  const [unavailable, setUnavailable] = useState(false);
  strings.current = t;

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let cancelled = false;
    void loadWebUi().then((module) => {
      if (!cancelled) {
        view.current = module.mount_setup_check(element, panelStrings(strings.current, ["setup"]), () => `${PYTHON_API}/diag/setup`, stat);
      }
    }).catch(() => {
      if (!cancelled) setUnavailable(true);
    });
    return () => {
      cancelled = true;
      view.current?.free();
      view.current = null;
    };
  }, []);

  useEffect(() => {
    view.current?.update(panelStrings(t, ["setup"]));
  }, [t]);

  return <><div ref={host} />{unavailable && <div className="setup-row bad" role="status">{t.setupErr}</div>}</>;
}

/** 안전 안내: 이 앱이 읽는 것과 읽지 않는 것. 과장 없이 — 게임사 공식 확인은 없다는 점까지 적는다 */
export function SafetyNote({ t }: { t: Strings }) {
  return <WasmPanel name="safety-note" data={panelStrings(t, ["safety"])} />;
}
