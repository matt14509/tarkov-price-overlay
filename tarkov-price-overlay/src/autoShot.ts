export type AutoShotStatus = {
  enabled: boolean;
  in_game: boolean;
  interval_ms?: number;
  count: number;
  error: string | null;
  key?: string;
  manual_key?: string | null;
  game_key?: string;
};

export const DEFAULT_AUTO_SHOT_KEY = "Pause";
export const SCREENSHOT_KEYS = [
  DEFAULT_AUTO_SHOT_KEY, "PrintScreen",
  ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
  "Insert", "Delete", "Home", "End", "PageUp", "PageDown", "Space", "ScrollLock",
  ..."ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789",
];

export type AutoShotState = "off" | "on" | "wait" | "err";

export type AutoShotStrings = {
  radarAutoShotOff?: string;
  radarAutoShotOn?: string;
  radarAutoShotWait?: string;
  radarAutoShotErr?: string;
  radarAutoShotHint?: string;
  [k: string]: string | undefined;
};

export function autoShotView(
  status: AutoShotStatus | null | undefined,
  t: AutoShotStrings
): { state: AutoShotState; active: boolean; label: string; title: string } {
  const key = status?.key ?? DEFAULT_AUTO_SHOT_KEY;
  const hint = (t.radarAutoShotHint ?? "").replace("{key}", key);
  if (!status?.enabled) {
    return { state: "off", active: false, label: (t.radarAutoShotOff ?? "{key}").replace("{key}", key), title: hint };
  }
  if (status.error === "uipi") {
    const err = t.radarAutoShotErr ?? "Admin required";
    return { state: "err", active: true, label: err, title: err };
  }
  if (!status.in_game) {
    return { state: "wait", active: true, label: (t.radarAutoShotWait ?? "Wait").replace("{key}", key), title: hint };
  }
  return { state: "on", active: true, label: t.radarAutoShotOn ?? "On", title: hint };
}

export function sameAutoShot(a: AutoShotStatus | null, b: AutoShotStatus | null): boolean {
  if (a === b) return true;
  if (!a || !b) return false;
  return (
    a.enabled === b.enabled &&
    a.in_game === b.in_game &&
    a.count === b.count &&
    a.key === b.key &&
    a.manual_key === b.manual_key &&
    a.game_key === b.game_key &&
    (a.error ?? null) === (b.error ?? null)
  );
}
