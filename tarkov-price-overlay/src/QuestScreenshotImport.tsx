import { useRef, useState } from "react";
import { ENGINE_API } from "./engine";
import type { T } from "./i18n";
import type { QuestModeKey } from "./manualStarted";

type Props = {
  mode: QuestModeKey;
  t: (typeof T)[keyof typeof T];
  onImported: () => void;
};

type ImportResult = {
  added: number;
  matched: Record<string, string>;
  unmatched: string[];
};

export function QuestScreenshotImport({ mode, t, onImported }: Props) {
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [result, setResult] = useState<{ added: number; matched: number; failed: number; unmatched: string[] }>();

  const importFiles = async (files: File[]) => {
    if (!files.length) return;
    setBusy(true);
    setResult(undefined);
    const matched = new Set<string>();
    const unmatched = new Set<string>();
    let added = 0;
    let failed = 0;
    for (const file of files) {
      try {
        const response = await fetch(`${ENGINE_API}/quests/import-screenshot?game_mode=${mode}`, {
          method: "POST",
          body: file,
          signal: AbortSignal.timeout(60_000),
        });
        if (!response.ok) throw new Error(String(response.status));
        const data: ImportResult = await response.json();
        added += data.added;
        Object.keys(data.matched).forEach((id) => matched.add(id));
        data.unmatched.forEach((text) => unmatched.add(text));
      } catch {
        failed += 1;
      }
    }
    setResult({ added, failed, matched: matched.size, unmatched: [...unmatched] });
    setBusy(false);
    if (added) onImported();
  };

  return <>
    <div className="settings-row">
      <label>{t.questScreenshotImport} ({mode === "season" ? t.gameModeSeason : mode.toUpperCase()})</label>
      <button type="button" className="reset-btn" disabled={busy} onClick={() => input.current?.click()}>
        {t.questScreenshotChoose}
      </button>
      <input ref={input} type="file" accept=".png,.jpg,.jpeg,.bmp" multiple hidden onChange={(event) => {
        const files = Array.from(event.currentTarget.files ?? []);
        event.currentTarget.value = "";
        void importFiles(files);
      }} />
    </div>
    <div className="settings-sub">{t.questScreenshotHint}</div>
    <div role="status">
      {busy && <div className="settings-sub">{t.questScreenshotReading}</div>}
      {result && <>
        <div className="settings-sub">
          {t.questScreenshotResult.replace("{matched}", String(result.matched)).replace("{added}", String(result.added))}
        </div>
        {result.failed > 0 && <div className="settings-sub">{t.questScreenshotErrors.replace("{n}", String(result.failed))}</div>}
        {result.unmatched.length > 0 && <div className="settings-sub">{t.questScreenshotUnmatched} {result.unmatched.join(", ")}</div>}
      </>}
    </div>
  </>;
}
