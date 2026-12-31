import { element, state } from "./view.js";
import { invoke } from "./desktop.js";

const strings = {
    en: { list: "Find builds", update: "Update", rollback: "Roll back", switch: "Switch", current: "Current", wait: "Checking builds…", stage: "Verifying and preparing the build…", confirm: "Switch to", cancel: "Cancel", empty: "No verified builds found.", error: "Could not load or start the selected build." },
    ru: { list: "Найти сборки", update: "Обновить", rollback: "Откатить", switch: "Переключить", current: "Текущая", wait: "Поиск сборок…", stage: "Проверка и подготовка сборки…", confirm: "Переключиться на", cancel: "Отмена", empty: "Проверенные сборки не найдены.", error: "Не удалось загрузить или запустить сборку." },
    ko: { list: "빌드 찾기", update: "업데이트", rollback: "이전 버전", switch: "전환", current: "현재", wait: "빌드 확인 중…", stage: "빌드 확인 및 준비 중…", confirm: "전환할 빌드", cancel: "취소", empty: "검증된 빌드가 없습니다.", error: "빌드를 불러오거나 시작하지 못했습니다." },
    zh: { list: "查找构建", update: "更新", rollback: "回退", switch: "切换", current: "当前", wait: "正在查找构建…", stage: "正在验证并准备构建…", confirm: "切换到", cancel: "取消", empty: "没有找到已验证的构建。", error: "无法加载或启动所选构建。" },
};

// Stable cohort assignment, shared with the upstream distribution policy.
function rolloutBucket(installId, tag) {
    let hash = 0x811c9dc5;
    for (const char of `${installId.toLowerCase()}|${tag}`) {
        hash = Math.imul(hash ^ char.charCodeAt(0), 0x01000193);
    }
    hash = Math.imul(hash ^ (hash >>> 16), 0x85ebca6b);
    return ((hash ^ (hash >>> 13)) >>> 0) % 100;
}

export async function forkUpdateOffer(appVersion) {
    const data = await invoke("fork_release_list");
    const installId = localStorage.getItem("tarkov.installId") ?? "";
    const compareVersions = (left, right) => {
        const a = left.split(".").map(Number);
        const b = right.split(".").map(Number);
        return a[0] - b[0] || a[1] - b[1] || a[2] - b[2];
    };
    return data.releases.find((release) => (release.relation === "update"
        || (release.relation === "available" && compareVersions(release.version, appVersion) > 0))
        && rolloutBucket(installId, release.tag) < (release.rollout ?? 100));
}

export function ForkUpdates({ lang, offer }) {
    const labels = strings[lang] ?? strings.en;
    const [data, setData] = state(null);
    const [selected, setSelected] = state(null);
    const [busy, setBusy] = state("");
    const [error, setError] = state("");
    const load = async () => {
        setBusy("wait");
        setError("");
        try {
            setData(await invoke("fork_release_list"));
        } catch (cause) {
            setError(String(cause));
        } finally {
            setBusy("");
        }
    };
    const apply = async () => {
        setBusy("stage");
        setError("");
        try {
            await invoke("fork_release_switch", { tag: selected.tag });
        } catch (cause) {
            setError(String(cause));
            setBusy("");
        }
    };
    return element("div", { className: "fork-updates" },
        element("button", { type: "button", className: "link-btn", disabled: Boolean(busy), onClick: () => void load() },
            offer && !data ? `${labels.update} · v${offer.version} · ${offer.tag}` : labels.list),
        busy && element("div", { role: "status" }, labels[busy]),
        error && element("div", { role: "alert", title: error }, labels.error),
        data && !data.releases.length && element("div", null, labels.empty),
        data?.releases.map((release) => element("div", { className: "settings-row", key: release.tag },
            element("span", null, `v${release.version} · ${release.tag}`),
            release.relation === "current" ? element("span", null, labels.current)
                : element("button", { type: "button", className: "link-btn", disabled: Boolean(busy), onClick: () => setSelected(release) }, labels[release.relation] ?? labels.switch))),
        selected && element("div", { className: "settings-row" },
            element("span", null, `${labels.confirm} v${selected.version} · ${selected.tag}`),
            element("button", { type: "button", className: "reset-btn", disabled: Boolean(busy), onClick: () => void apply() }, labels[selected.relation] ?? labels.switch),
            element("button", { type: "button", className: "link-btn", disabled: Boolean(busy), onClick: () => setSelected(null) }, labels.cancel)));
}
