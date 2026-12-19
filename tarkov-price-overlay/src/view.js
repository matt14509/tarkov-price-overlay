// Browser view primitives for the overlay. Each view owns its state and DOM
// range. Updating a view preserves the actual elements, focus, scroll position,
// and the independently mounted Rust/Yew panels inside it.
export const fragment = Symbol("fragment");

export function element(type, props, ...children) {
    return { type, props: props ?? {}, children };
}

const text = Symbol("text");
const empty = Symbol("empty");
const svgNamespace = "http://www.w3.org/2000/svg";
let activeView;
const pendingViews = new Set();
let updateQueued = false;
const layoutEffects = [];
const effects = [];

function descriptor(value) {
    if (value == null || typeof value === "boolean") return element(empty);
    if (Array.isArray(value)) return element(fragment, null, ...value);
    if (typeof value !== "object") return element(text, { value: String(value) });
    return value;
}

function schedule(view) {
    if (!view.alive) return;
    pendingViews.add(view);
    if (updateQueued) return;
    updateQueued = true;
    queueMicrotask(flushUpdates);
}

function flushUpdates() {
    updateQueued = false;
    // Ancestor renders already update their descendants. Process them first.
    const views = [...pendingViews].sort((a, b) => a.depth - b.depth);
    for (const view of views) {
        if (view.alive && pendingViews.has(view)) renderView(view);
    }
    flushEffects();
}

function slot() {
    if (!activeView) throw new Error("State can only be used while rendering a view");
    const view = activeView;
    const position = view.slotIndex++;
    return view.slots[position] ??= {};
}

export function state(initial) {
    const view = activeView;
    const entry = slot();
    if (!entry.set) {
        entry.value = typeof initial === "function" ? initial() : initial;
        entry.set = (next) => {
            if (!view.alive) return;
            const value = typeof next === "function" ? next(entry.value) : next;
            if (Object.is(value, entry.value)) return;
            entry.value = value;
            schedule(view);
        };
    }
    return [entry.value, entry.set];
}

export function reference(initial) {
    const entry = slot();
    return entry.value ??= { current: initial };
}

function sameDependencies(previous, next) {
    return previous !== undefined && next !== undefined &&
        previous.length === next.length && previous.every((value, i) => Object.is(value, next[i]));
}

export function memo(calculate, dependencies) {
    const entry = slot();
    if (!sameDependencies(entry.dependencies, dependencies)) {
        entry.value = calculate();
        entry.dependencies = dependencies;
    }
    return entry.value;
}

export function callback(fn, dependencies) {
    return memo(() => fn, dependencies);
}

function queueEffect(queue, run, dependencies) {
    const view = activeView;
    const entry = slot();
    if (sameDependencies(entry.dependencies, dependencies)) return;
    entry.dependencies = dependencies;
    const revision = entry.revision = (entry.revision ?? 0) + 1;
    queue.push({ depth: view.depth, run: () => {
        if (!view.alive || entry.revision !== revision) return;
        entry.cleanup?.();
        const cleanup = run();
        entry.cleanup = typeof cleanup === "function" ? cleanup : undefined;
    } });
}

export function effect(run, dependencies) {
    queueEffect(effects, run, dependencies);
}

export function layoutEffect(run, dependencies) {
    queueEffect(layoutEffects, run, dependencies);
}

function flushEffects() {
    // Child views finish mounting before the enclosing view observes its DOM.
    for (const queue of [layoutEffects, effects]) {
        const work = queue.splice(0).sort((a, b) => b.depth - a.depth);
        for (const entry of work) entry.run();
    }
}

function assignRef(ref, node) {
    if (typeof ref === "function") ref(node);
    else if (ref) ref.current = node;
}

const unitlessStyles = new Set([
    "aspectRatio", "flex", "flexGrow", "flexShrink", "fontWeight", "gridColumn",
    "gridRow", "lineHeight", "opacity", "order", "scale", "strokeWidth", "zIndex",
    "fillOpacity", "strokeOpacity", "zoom",
]);

function patchStyle(node, previous = {}, next = {}) {
    for (const name of Object.keys(previous)) {
        if (!(name in next)) node.style.removeProperty(cssName(name));
    }
    for (const [name, value] of Object.entries(next)) {
        if (value === previous[name]) continue;
        const number = typeof value === "number" && value !== 0 && !name.startsWith("--") && !unitlessStyles.has(name);
        if (value == null || value === "") node.style.removeProperty(cssName(name));
        else node.style.setProperty(cssName(name), number ? `${value}px` : String(value));
    }
}

function cssName(name) {
    if (name.startsWith("--")) return name;
    return name.replace(/[A-Z]/g, (letter) => `-${letter.toLowerCase()}`);
}

const svgAttributes = new Set([
    "alignmentBaseline", "clipPath", "clipRule", "dominantBaseline", "fillOpacity",
    "fillRule", "fontFamily", "fontSize", "fontWeight", "pointerEvents", "shapeRendering",
    "strokeDasharray", "strokeDashoffset", "strokeLinecap", "strokeLinejoin", "strokeMiterlimit",
    "strokeOpacity", "strokeWidth", "textAnchor", "vectorEffect",
]);

const booleanAttributes = new Set([
    "allowFullScreen", "autoFocus", "checked", "disabled", "hidden", "multiple", "open",
    "readOnly", "required", "selected",
]);

function eventName(node, name) {
    if (name === "onDoubleClick") return "dblclick";
    if (name === "onChange") {
        if (node.localName === "textarea") return "input";
        if (node.localName === "input" && !["checkbox", "radio", "file"].includes(node.type)) return "input";
        return "change";
    }
    return name.slice(2).toLowerCase();
}

function patchEvent(view, name, handler) {
    const node = view.first;
    const previous = view.listeners.get(name);
    const event = eventName(node, name);
    if (previous && (!handler || previous.event !== event)) {
        node.removeEventListener(previous.event, previous.dispatch);
        view.listeners.delete(name);
    }
    if (!handler) return;
    const existing = view.listeners.get(name);
    if (existing) {
        existing.handler = handler;
    } else {
        const entry = { event, handler, dispatch: (e) => entry.handler(e) };
        view.listeners.set(name, entry);
        node.addEventListener(event, entry.dispatch);
    }
}

function setAttribute(node, name, value) {
    if (name === "className") name = "class";
    else if (name === "htmlFor") name = "for";
    else if (node.namespaceURI === svgNamespace && svgAttributes.has(name)) name = cssName(name);
    if (booleanAttributes.has(name)) {
        if (value) node.setAttribute(name.toLowerCase(), "");
        else node.removeAttribute(name.toLowerCase());
    } else if (value == null || (typeof value === "boolean" && !name.startsWith("aria-") && !name.startsWith("data-") && name !== "draggable")) {
        node.removeAttribute(name);
    } else {
        node.setAttribute(name, String(value));
    }
}

function patchAttributes(view, previous, next) {
    const node = view.first;
    for (const name of new Set([...Object.keys(previous), ...Object.keys(next)])) {
        if (["key", "ref", "children", "value", "checked"].includes(name)) continue;
        const value = next[name];
        if (name.startsWith("on") && name[2] === name[2]?.toUpperCase()) {
            patchEvent(view, name, value);
        } else if (value !== previous[name]) {
            if (name === "style") patchStyle(node, previous.style ?? {}, value ?? {});
            else setAttribute(node, name, value);
        }
    }
    if (previous.ref !== next.ref) {
        assignRef(previous.ref, null);
        assignRef(next.ref, node);
    }
}

function updateControl(node, previous, next) {
    if (next.value != null) {
        const value = String(next.value);
        if (["input", "textarea", "select", "option"].includes(node.localName)) {
            if (node.value !== value) node.value = value;
        } else if (next.value !== previous.value) setAttribute(node, "value", next.value);
    } else if (previous.value != null && !["input", "textarea", "select"].includes(node.localName)) {
        node.removeAttribute("value");
    }
    if (next.checked != null && node.checked !== next.checked) node.checked = next.checked;
}

function moveBefore(parent, view, before) {
    if (view.last.nextSibling === before) return;
    let node = view.first;
    while (node) {
        const next = node.nextSibling;
        if (typeof parent.moveBefore === "function") parent.moveBefore(node, before);
        else parent.insertBefore(node, before);
        if (node === view.last) break;
        node = next;
    }
}

function dispose(view) {
    view.alive = false;
    pendingViews.delete(view);
    for (const entry of view.slots ?? []) entry.cleanup?.();
    for (const child of view.children) dispose(child);
    if (typeof view.value.type === "string") assignRef(view.value.props.ref, null);
    let node = view.first;
    while (node) {
        const next = node.nextSibling;
        node.remove();
        if (node === view.last) break;
        node = next;
    }
}

function renderView(view) {
    pendingViews.delete(view);
    const previous = activeView;
    activeView = view;
    view.slotIndex = 0;
    let result;
    try {
        const { type, props, children } = view.value;
        result = type({ ...props, children: children.length === 1 ? children[0] : children });
    } finally {
        activeView = previous;
    }
    view.children = patchChildren(view.parent, view.children, [result], view.last, view.depth + 1, view.svg);
}

function updateView(view, value, parent, before, depth, svg) {
    if (!view) {
        view = { parent, value, depth, svg, children: [], alive: true };
        const { type } = value;
        if (type === text || type === empty) {
            view.first = view.last = type === text ? document.createTextNode(value.props.value) : document.createComment("");
            parent.insertBefore(view.first, before);
        } else if (typeof type === "string") {
            const useSvg = svg || type === "svg";
            view.first = view.last = useSvg ? document.createElementNS(svgNamespace, type) : document.createElement(type);
            view.listeners = new Map();
            parent.insertBefore(view.first, before);
        } else {
            view.first = document.createComment("");
            view.last = document.createComment("");
            parent.insertBefore(view.first, before);
            parent.insertBefore(view.last, before);
            if (typeof type === "function") view.slots = [];
        }
        patchView(view, {}, value);
    } else {
        const previous = view.value.props;
        view.value = value;
        patchView(view, previous, value);
    }
    return view;
}

function patchView(view, previous, value) {
    const { type, props, children } = value;
    if (type === text) {
        if (previous.value !== props.value) view.first.data = props.value;
    } else if (type === fragment) {
        view.children = patchChildren(view.parent, view.children, children, view.last, view.depth + 1, view.svg);
    } else if (typeof type === "function") {
        renderView(view);
    } else if (typeof type === "string") {
        const node = view.first;
        patchAttributes(view, previous, props);
        const svg = (view.svg || type === "svg") && type !== "foreignObject";
        view.children = patchChildren(node, view.children, children, null, view.depth + 1, svg);
        updateControl(node, previous, props);
        if (props.autoFocus && !previous.autoFocus) layoutEffects.push({ depth: view.depth, run: () => node.focus() });
    }
}

function patchChildren(parent, oldChildren, children, before, depth, svg) {
    const used = new Set();
    const keyed = new Map();
    for (const child of oldChildren) {
        const key = child.value.props.key;
        if (key != null) keyed.set(String(key), child);
    }
    const next = children.map((item, index) => {
        const value = descriptor(item);
        const key = value.props.key;
        const existing = key == null ? oldChildren[index] : keyed.get(String(key));
        const match = existing && !used.has(existing) && existing.value.type === value.type &&
            (existing.value.props.key == null ? key == null : String(existing.value.props.key) === String(key));
        if (match) used.add(existing);
        return updateView(match ? existing : undefined, value, parent, before, depth, svg);
    });
    for (const old of oldChildren) {
        if (!used.has(old)) dispose(old);
    }
    let cursor = before;
    for (let i = next.length - 1; i >= 0; i--) {
        moveBefore(parent, next[i], cursor);
        cursor = next[i].first;
    }
    return next;
}

export function mount(container, value) {
    let children = patchChildren(container, [], [value], null, 0, false);
    flushEffects();
    return () => {
        for (const child of children) dispose(child);
        children = [];
    };
}
