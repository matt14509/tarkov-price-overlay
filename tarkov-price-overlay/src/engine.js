import { invoke } from "./desktop.js";
import { listen } from "./desktop.js";
import { loadWebUi } from "./WasmPanel.js";
export const DEFAULT_ENGINE_PORT = 8765;
export let enginePort = DEFAULT_ENGINE_PORT;
export let ENGINE_API = `http://127.0.0.1:${DEFAULT_ENGINE_PORT}`;
export async function initializeFrontend() {
    const webUi = await loadWebUi();
    webUi.initialize_native_bridge(invoke);
    return webUi.initialize_frontend((notify) => listen("engine-port", ({ payload }) => notify(payload)), () => invoke("engine_port"), (port) => {
        enginePort = port;
        ENGINE_API = `http://127.0.0.1:${port}`;
    });
}
