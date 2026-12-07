import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { loadWebUi } from "./WasmPanel";

export const DEFAULT_ENGINE_PORT = 8765;
export let enginePort = DEFAULT_ENGINE_PORT;
export let PYTHON_API = `http://127.0.0.1:${DEFAULT_ENGINE_PORT}`;

export async function initializeFrontend(): Promise<boolean> {
  const webUi = await loadWebUi();
  return webUi.initialize_frontend(
    (notify) => listen<number>("engine-port", ({ payload }) => notify(payload)),
    () => invoke<number>("engine_port"),
    (port) => {
      enginePort = port;
      PYTHON_API = `http://127.0.0.1:${port}`;
    },
  );
}
