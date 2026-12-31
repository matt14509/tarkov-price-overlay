import { effect, element, state } from "./view.js";
import { ENGINE_API } from "./engine.js";
import { rustUi } from "./WasmPanel.js";

export const repeatableLabels = {
    en: { title: "Daily and weekly tasks", daily: "Daily", weekly: "Weekly", name: "Task name", objective: "Objective", map: "Any map", link: "Link to an active task", unlinked: "None", item: "Exact item name", current: "Use recognized item", add: "Add item", save: "Save task", remove: "Remove", edit: "Edit", fresh: "New task", load: "Loading…", error: "Could not save or load tasks.", empty: "No active tasks" },
    ru: { title: "Ежедневные и еженедельные задания", daily: "Ежедневное", weekly: "Еженедельное", name: "Название задания", objective: "Цель", map: "Любая карта", link: "Привязка к активному заданию", unlinked: "Без привязки", item: "Точное название предмета", current: "Добавить распознанный предмет", add: "Добавить предмет", save: "Сохранить задание", remove: "Удалить", edit: "Изменить", fresh: "Новое задание", load: "Загрузка…", error: "Не удалось сохранить или загрузить задания.", empty: "Нет активных заданий" },
    ko: { title: "일일 및 주간 과제", daily: "일일", weekly: "주간", name: "과제 이름", objective: "목표", map: "모든 지도", link: "진행 중인 과제 연결", unlinked: "연결 없음", item: "정확한 아이템 이름", current: "인식한 아이템 추가", add: "아이템 추가", save: "과제 저장", remove: "삭제", edit: "수정", fresh: "새 과제", load: "불러오는 중…", error: "과제를 저장하거나 불러올 수 없습니다.", empty: "진행 중인 과제 없음" },
    zh: { title: "每日和每周任务", daily: "每日", weekly: "每周", name: "任务名称", objective: "目标", map: "任意地图", link: "关联进行中的任务", unlinked: "不关联", item: "物品全名", current: "添加已识别物品", add: "添加物品", save: "保存任务", remove: "删除", edit: "编辑", fresh: "新任务", load: "加载中…", error: "无法保存或加载任务。", empty: "没有进行中的任务" },
};

export const repeatableText = (lang) => repeatableLabels[lang] ?? repeatableLabels.en;
const emptyTask = () => ({ title: "", kind: "daily", objective: "", map: "", game_id: "", items: [] });
const emptyItem = () => ({ name: "", item_id: "", count: 1, fir: false });

export function RepeatableTasks({ lang, gameMode, maps = [], item, onChanged }) {
    const labels = repeatableText(lang);
    const [open, setOpen] = state(false);
    const [data, setData] = state(null);
    const [draft, setDraft] = state(emptyTask);
    const [busy, setBusy] = state(false);
    const [failed, setFailed] = state(false);
    effect(() => {
        setData(null);
        setDraft(emptyTask());
        setFailed(false);
        setBusy(false);
        if (!open) return;
        let active = true;
        rustUi().system_json(ENGINE_API, "repeatable_list", { game_mode: gameMode, lang }).then((result) => {
            if (active) setData(result);
        }).catch(() => {
            if (active) setFailed(true);
        });
        return () => { active = false; };
    }, [open, gameMode, lang]);
    const edit = async (change) => {
        setBusy(true);
        setFailed(false);
        try {
            const result = await rustUi().system_json(ENGINE_API, "repeatable_edit", { ...change, game_mode: gameMode });
            setData((data) => ({ ...data, ...result }));
            setDraft(emptyTask());
            onChanged?.();
        } catch {
            setFailed(true);
        } finally {
            setBusy(false);
        }
    };
    const update = (key, value) => setDraft((task) => ({ ...task, [key]: value }));
    const updateItem = (index, change) => update("items", draft.items.map((item, i) => i === index ? { ...item, ...change } : item));
    const options = [...new Set([...(data?.candidates ?? []), draft.game_id].filter(Boolean))];
    const mapOptions = data?.maps?.length ? data.maps : maps;
    return element("div", { className: "repeatable-tasks" },
        element("button", { type: "button", className: "link-btn", onClick: () => setOpen(!open), "aria-expanded": open }, labels.title),
        open && element("div", { className: "repeatable-body" },
            failed && element("div", { role: "alert" }, labels.error),
            !data && !failed && element("div", { role: "status" }, labels.load),
            data && element("div", { className: "repeatable-list" },
                data.tasks.length === 0 && element("span", null, labels.empty),
                data.tasks.map((task) => element("div", { key: task.id, className: "settings-row" },
                    element("span", null, task.title),
                    element("button", { type: "button", className: "link-btn", disabled: busy, onClick: () => setDraft(task) }, labels.edit),
                    element("button", { type: "button", className: "link-btn", disabled: busy, onClick: () => void edit({ action: "remove", id: task.id }) }, labels.remove)))),
            data && element("form", { onSubmit: (event) => { event.preventDefault(); void edit({ action: "save", task: draft }); } },
                element("label", null, labels.name, element("input", { required: true, maxLength: 120, value: draft.title, onInput: (event) => update("title", event.target.value) })),
                element("select", { value: draft.kind, "aria-label": labels.title, onChange: (event) => update("kind", event.target.value) },
                    element("option", { value: "daily" }, labels.daily), element("option", { value: "weekly" }, labels.weekly)),
                element("label", null, labels.objective, element("input", { maxLength: 500, value: draft.objective, onInput: (event) => update("objective", event.target.value) })),
                element("select", { value: draft.map, "aria-label": labels.map, onChange: (event) => update("map", event.target.value) },
                    element("option", { value: "" }, labels.map),
                    draft.map && !mapOptions.some(({ id }) => id === draft.map) && element("option", { value: draft.map }, draft.map),
                    mapOptions.map(({ id, name }) => element("option", { key: id, value: id }, name))),
                element("label", null, labels.link, element("select", { value: draft.game_id, onChange: (event) => update("game_id", event.target.value) },
                    element("option", { value: "" }, labels.unlinked),
                    options.map((id) => element("option", { key: id, value: id }, id)))),
                draft.items.map((row, index) => element("div", { className: "repeatable-item", key: index },
                    element("input", { value: row.name, required: true, maxLength: 180, placeholder: labels.item, "aria-label": labels.item, onInput: (event) => updateItem(index, { name: event.target.value, item_id: "" }) }),
                    element("input", { type: "number", value: row.count, required: true, min: 1, max: 999, "aria-label": "×", onInput: (event) => updateItem(index, { count: Number(event.target.value) }) }),
                    element("label", null, element("input", { type: "checkbox", checked: row.fir, onChange: (event) => updateItem(index, { fir: event.target.checked }) }), "FiR"),
                    element("button", { type: "button", className: "link-btn", onClick: () => update("items", draft.items.filter((_, i) => i !== index)) }, labels.remove))),
                draft.items.length < 12 && element("button", { type: "button", className: "link-btn", onClick: () => update("items", [...draft.items, emptyItem()]) }, labels.add),
                draft.items.length < 12 && item?.item_id && element("button", { type: "button", className: "link-btn", onClick: () => update("items", [...draft.items, { ...emptyItem(), name: item.item_name, item_id: item.item_id }]) }, labels.current),
                draft.id && element("button", { type: "button", className: "link-btn", onClick: () => setDraft(emptyTask()) }, labels.fresh),
                element("button", { type: "submit", className: "reset-btn", disabled: busy }, labels.save))));
}
