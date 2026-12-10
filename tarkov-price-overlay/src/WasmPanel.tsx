import { useCallback, useEffect, useRef } from "react";
import type { AutoShotAction, AutoShotStatus } from "./autoShot";
import type { PartyQuestSnapshot } from "./party";

type Strings = Record<string, string>;
type View<T> = {
  update(data: T): void;
  free(): void;
};
type MapView = { cx: number; cz: number; s: number };
type MapViewport = { cx: number; cz: number; scale: number; width: number; height: number; rotation: number };
export type WideMapSide = "left" | "right" | "top" | "bottom";
export type MapPreference = "mini_snap" | "mini_auto_hide" | "mini_with_wide" | "radar_enabled";
export type MapFolder = { folder: string | null; source: "auto" | "manual"; prune_keep: number | null };
type WideRect = { x: number; y: number; w: number; h: number };
type ScreenPoint = { x: number; y: number };
type ScreenBounds = { position: ScreenPoint; size: { width: number; height: number } };
type ScreenMonitor = ScreenBounds & { scaleFactor: number; workArea?: ScreenBounds };
type MinimapHost = {
  cursor(): Promise<ScreenPoint & { left?: boolean }>;
  bounds(): Promise<ScreenBounds>;
  monitors(): Promise<ScreenMonitor[]>;
  setPosition(position: ScreenPoint): Promise<unknown>;
  setClickThrough(ignore: boolean): Promise<unknown>;
  reportSnap(): Promise<unknown>;
};
export type MinimapSession = {
  set_snap(snap: boolean): void;
  moved(): void;
  free(): void;
};

type WebUi = {
  default(): Promise<unknown>;
  initialize_frontend(listenPort: (notify: (port: number) => void) => Promise<unknown>, readPort: () => Promise<number>, updatePort: (port: number) => void): Promise<boolean>;
  request_auto_shot(engine: string, action: AutoShotAction, signal?: AbortSignal): Promise<AutoShotStatus>;
  start_minimap_window(host: MinimapHost, snap: boolean): MinimapSession;
  snap_minimap(bounds: ScreenBounds, monitors: ScreenMonitor[]): ScreenPoint;
  lookup_target(passthrough: boolean, matched: boolean, wide: boolean): "result" | "keep" | "map";
  lookup_press(passthrough: boolean, mapShown: boolean, wide: boolean): { reveal: boolean; loading: boolean };
  lookup_screenshot(wide: boolean, passthrough: boolean, inFlight: boolean, msSincePress: number, msSinceToggle: number): "popup" | "refresh" | "quiet";
  lookup_miss(text: string): string;
  lookup_unexamined(text: string): boolean;
  overlay_classes(wide: boolean, side: WideMapSide, portrait: boolean, pip: boolean, dodging: boolean, settling: boolean): string;
  wide_side_code(side: WideMapSide): "L" | "R" | "T" | "B";
  load_wide_side(): WideMapSide;
  save_wide_side(side: WideMapSide): boolean;
  load_map_collapsed(bottom: boolean): boolean;
  encode_party_quests(snapshot: PartyQuestSnapshot): string | undefined;
  decode_party_quests(code: string): PartyQuestSnapshot | null;
  save_map_collapsed(bottom: boolean, collapsed: boolean): boolean;
  wide_side_reserve(vertical: boolean, hidden: boolean, width: number): number;
  wide_monitor_rect(rect: WideRect, monitors: WideRect[]): WideRect | null;
  load_map_preference(id: MapPreference): boolean;
  save_map_preference(id: MapPreference, enabled: boolean): boolean;
  request_map_folder(engine: string, action: { kind: "load" } | { kind: "set_path"; path: string }): Promise<MapFolder>;
  request_map_folder(engine: string, action: { kind: "set_prune"; keep: number }): Promise<{ prune_keep: number | null }>;
  request_map_folder(engine: string, action: { kind: "open" }): Promise<null>;
  mount_setup_check(host: HTMLElement, strings: Strings, endpoint: () => string, record: (key: string) => void): View<Strings>;
  mount_panel<Input, Event>(name: string, host: Element, data: Input, onAction: (event: Event) => unknown): View<Input>;
  map_zoom(view: MapViewport, x: number, y: number, inward: boolean, minSpan: number, maxSpan: number): { view: MapView; span: number };
  map_pan(view: MapViewport, startX: number, startZ: number, dx: number, dy: number): MapView;
  map_label_position(view: MapViewport, x: number, y: number): [number, number];
};

let wasm: Promise<WebUi> | undefined;
let initialized: WebUi | undefined;

export function loadWebUi(): Promise<WebUi> {
  const url = new URL("rust-ui/tpo_web_ui.js", document.baseURI).href;
  return wasm ??= import(/* @vite-ignore */ url).then(async (module: WebUi) => {
    await module.default();
    initialized = module;
    return module;
  }).catch((error: unknown) => {
    wasm = undefined;
    throw error;
  });
}

export function currentWebUi(): WebUi | undefined {
  return initialized;
}

export function panelStrings(strings: Strings, prefixes: string[], keys: string[] = []): Strings {
  return Object.fromEntries(Object.entries(strings).filter(([key]) => keys.includes(key) || prefixes.some((prefix) => key.startsWith(prefix))));
}

export function WasmPanel<Input, Event = never>({ name, data, onAction, svg = false }: { name: string; data: Input; onAction?: (event: Event) => unknown; svg?: boolean }) {
  const host = useRef<Element | null>(null);
  const view = useRef<View<Input> | null>(null);
  const latest = useRef({ data, onAction });
  latest.current = { data, onAction };

  useEffect(() => {
    const element = host.current;
    if (!element) return;
    let active = true;
    void loadWebUi().then((module) => {
      if (active) view.current = module.mount_panel<Input, Event>(name, element, latest.current.data, (event) => latest.current.onAction?.(event));
    }).catch((error) => console.error(`Could not mount Rust panel ${name}`, error));
    return () => {
      active = false;
      view.current?.free();
      view.current = null;
    };
  }, [name, svg]);

  useEffect(() => {
    try {
      view.current?.update(data);
    } catch (error) {
      console.error(`Could not update Rust panel ${name}`, error);
    }
  }, [data, name]);

  const attach = useCallback((element: HTMLDivElement | SVGGElement | null) => { host.current = element; }, []);
  return svg ? <g ref={attach} data-wasm-host="" /> : <div ref={attach} className="wasm-panel" data-panel={name} style={{ display: "contents" }} />;
}
