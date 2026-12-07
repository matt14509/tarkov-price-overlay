import { useCallback, useEffect, useRef } from "react";

type Strings = Record<string, string>;
type View<T> = {
  update(data: T): void;
  free(): void;
};
type MapView = { cx: number; cz: number; s: number };
type MapViewport = { cx: number; cz: number; scale: number; width: number; height: number; rotation: number };

type WebUi = {
  default(): Promise<unknown>;
  mount_setup_check(host: HTMLElement, strings: Strings, endpoint: () => string, record: (key: string) => void): View<Strings>;
  mount_panel<Input, Event>(name: string, host: Element, data: Input, onAction: (event: Event) => unknown): View<Input>;
  map_zoom(view: MapViewport, x: number, y: number, inward: boolean, minSpan: number, maxSpan: number): { view: MapView; span: number };
  map_pan(view: MapViewport, startX: number, startZ: number, dx: number, dy: number): MapView;
  map_label_position(view: MapViewport, x: number, y: number): [number, number];
};

let wasm: Promise<WebUi> | undefined;

export function loadWebUi(): Promise<WebUi> {
  const url = new URL("rust-ui/tpo_web_ui.js", document.baseURI).href;
  return wasm ??= import(/* @vite-ignore */ url).then(async (module: WebUi) => {
    await module.default();
    return module;
  }).catch((error: unknown) => {
    wasm = undefined;
    throw error;
  });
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
  return svg ? <g ref={attach} data-wasm-host="" /> : <div ref={attach} className="wasm-panel" style={{ display: "contents" }} />;
}
