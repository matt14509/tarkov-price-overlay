import { element } from "./view.js";
import { callback as viewCallback, effect as viewEffect, reference as viewRef } from "./view.js";
let wasm;
let initialized;
export function loadWebUi() {
    const url = new URL("rust-ui/tpo_web_ui.js", document.baseURI).href;
    return wasm ??= import(url).then(async (module) => {
        await module.default();
        initialized = module;
        return module;
    }).catch((error) => {
        wasm = undefined;
        throw error;
    });
}
export function currentWebUi() {
    return initialized;
}
export function rustUi() {
    if (!initialized) throw new Error("Rust WebAssembly has not been initialized");
    return initialized;
}
export function panelStrings(strings, prefixes, keys = []) {
    return Object.fromEntries(Object.entries(strings).filter(([key]) => keys.includes(key) || prefixes.some((prefix) => key.startsWith(prefix))));
}
export function WasmPanel({ name, data, onAction, svg = false }) {
    const host = viewRef(null);
    const view = viewRef(null);
    const latest = viewRef({ data, onAction });
    latest.current = { data, onAction };
    viewEffect(() => {
        const element = host.current;
        if (!element)
            return;
        let active = true;
        void loadWebUi().then((module) => {
            if (active)
                view.current = module.mount_panel(name, element, latest.current.data, (event) => latest.current.onAction?.(event));
        }).catch((error) => console.error(`Could not mount Rust panel ${name}`, error));
        return () => {
            active = false;
            view.current?.free();
            view.current = null;
        };
    }, [name, svg]);
    viewEffect(() => {
        try {
            view.current?.update(data);
        }
        catch (error) {
            console.error(`Could not update Rust panel ${name}`, error);
        }
    }, [data, name]);
    const attach = viewCallback((element) => { host.current = element; }, []);
    return svg ? element("g", { ref: attach, "data-wasm-host": "" }) : element("div", { ref: attach, className: "wasm-panel", "data-panel": name, style: { display: "contents" } });
}
