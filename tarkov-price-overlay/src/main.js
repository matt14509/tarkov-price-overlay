import { element, mount } from "./view.js";
import { initializeFrontend } from "./engine.js";

const minimap = await initializeFrontend().catch((error) => {
    console.error("Could not initialize the Rust frontend", error);
    return new URLSearchParams(window.location.search).get("window") === "minimap";
});

const root = document.getElementById("root");
const View = minimap ? (await import("./MiniWindow.js")).MiniWindow : (await import("./App.js")).default;
const unmount = mount(root, element(View));
window.addEventListener("pagehide", unmount, { once: true });
