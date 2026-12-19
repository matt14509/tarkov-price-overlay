import { element, fragment } from "./view.js";
import { reference as viewRef, state as viewState } from "./view.js";
import { ENGINE_API } from "./engine.js";
import { rustUi } from "./WasmPanel.js";
export function QuestScreenshotImport({ mode, t, onImported }) {
    const input = viewRef(null);
    const [busy, setBusy] = viewState(false);
    const [result, setResult] = viewState();
    const importFiles = async (files) => {
        if (!files.length)
            return;
        setBusy(true);
        setResult(undefined);
        try {
            const result = await rustUi().import_quest_screenshots(ENGINE_API, mode, files);
            setResult(result);
            if (result.added) onImported();
        } catch {
            setResult({ added: 0, matched: 0, failed: files.length, unmatched: [] });
        } finally {
            setBusy(false);
        }
    };
    return element(fragment, null,
        element("div", { className: "settings-row" },
            element("label", null,
                t.questScreenshotImport,
                " (",
                mode === "season" ? t.gameModeSeason : mode.toUpperCase(),
                ")"),
            element("button", { type: "button", className: "reset-btn", disabled: busy, onClick: () => input.current?.click() }, t.questScreenshotChoose),
            element("input", { ref: input, type: "file", accept: ".png,.jpg,.jpeg,.bmp", multiple: true, hidden: true, onChange: (event) => {
                    const files = Array.from(event.currentTarget.files ?? []);
                    event.currentTarget.value = "";
                    void importFiles(files);
                } })),
        element("div", { className: "settings-sub" }, t.questScreenshotHint),
        element("div", { role: "status" },
            busy && element("div", { className: "settings-sub" }, t.questScreenshotReading),
            result && element(fragment, null,
                element("div", { className: "settings-sub" }, t.questScreenshotResult.replace("{matched}", String(result.matched)).replace("{added}", String(result.added))),
                result.failed > 0 && element("div", { className: "settings-sub" }, t.questScreenshotErrors.replace("{n}", String(result.failed))),
                result.unmatched.length > 0 && element("div", { className: "settings-sub" },
                    t.questScreenshotUnmatched,
                    " ",
                    result.unmatched.join(", ")))));
}
