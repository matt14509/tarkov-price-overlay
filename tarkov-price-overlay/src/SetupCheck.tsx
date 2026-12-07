import { useEffect, useRef, useState } from "react";
import { PYTHON_API } from "./engine";
import { stat } from "./statBus";

type Strings = Record<string, string>;
type SetupView = {
  update(strings: Strings): void;
  free(): void;
};
type WebUi = {
  default(): Promise<unknown>;
  mount_setup_check(host: HTMLElement, strings: Strings, endpoint: () => string, record: (key: string) => void): SetupView;
};

let loading: Promise<WebUi> | undefined;

function loadWebUi(): Promise<WebUi> {
  const url = new URL("rust-ui/tpo_web_ui.js", document.baseURI).href;
  return loading ??= import(/* @vite-ignore */ url).then(async (module: WebUi) => {
    await module.default();
    return module;
  }).catch((error: unknown) => {
    loading = undefined;
    throw error;
  });
}

function setupStrings(strings: Strings): Strings {
  return Object.fromEntries(Object.entries(strings).filter(([key]) => key.startsWith("setup")));
}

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
        view.current = module.mount_setup_check(element, setupStrings(strings.current), () => `${PYTHON_API}/diag/setup`, stat);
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
    view.current?.update(setupStrings(t));
  }, [t]);

  return <><div ref={host} />{unavailable && <div className="setup-row bad" role="status">{t.setupErr}</div>}</>;
}

/** 안전 안내: 이 앱이 읽는 것과 읽지 않는 것. 과장 없이 — 게임사 공식 확인은 없다는 점까지 적는다 */
export function SafetyNote({ t }: { t: Strings }) {
  return (
    <div className="safety-note">
      <div><b>{t.safetyReads}</b> {t.safetyReadsList}</div>
      <div><b>{t.safetyNever}</b> {t.safetyNeverList}</div>
      <div className="dim">{t.safetyCaveat}</div>
    </div>
  );
}
