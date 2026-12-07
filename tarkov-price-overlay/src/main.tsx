import React from "react";
import ReactDOM from "react-dom/client";
import { MiniWindow } from "./MiniWindow";
import { initializeFrontend } from "./engine";
import "./App.css";

void initializeFrontend().catch((error: unknown) => {
  console.error("Could not initialize the Rust frontend", error);
  return new URLSearchParams(window.location.search).get("window") === "minimap";
}).then(async (minimap) => {
  const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);
  if (minimap) {
    root.render(<MiniWindow />);
    return;
  }
  const { default: App } = await import("./App");
  root.render(<React.StrictMode><App /></React.StrictMode>);
});
