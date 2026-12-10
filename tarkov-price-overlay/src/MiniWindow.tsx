// 나란히 보기와 함께 띄우는 미니맵 창(index.html?window=minimap, 11-12 피드백 #61-5 '게임 위엔 작은 미니맵, 옆 모니터엔 큰 지도를 같이')
// 지도 데이터는 본 창(App.tsx)이 받아 이벤트로 넘겨 준다 — 이 창은 사이드카를 따로 부르지 않고 그리기·끌기·크기만 한다.
// 클릭 투과는 본 창과 같은 방식(set_click_through, 활성화 없이 스타일 비트만) — 커서가 올라와 있을 때만 마우스를 받는다(#55).
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { emitTo, listen } from "@tauri-apps/api/event";
import { availableMonitors, getCurrentWindow, LogicalSize, PhysicalPosition } from "@tauri-apps/api/window";
import { RadarPanel, type RadarState, RADAR_MAP_ALPHA_KEY, RADAR_MINI_SIZE_KEY, loadMapAlpha, loadMiniSize } from "./Radar";
import { T, type Lang } from "./i18n";
import { loadWebUi, type MinimapSession } from "./WasmPanel";
import type { PartyMapQuests } from "./party";

export const MINI_LABEL = "minimap";

/** 본 창 → 미니맵 창 */
export type MiniPayload = {
  data: RadarState | null;
  lang: Lang;
  showScav: boolean;
  snap: boolean; // 자석(설정 '미니맵을 화면 모서리에 붙이기')
  fontSize: number;
  opacity: number; // %
  bgOpacity: number; // %
  partyQuests?: PartyMapQuests[];
};

export function MiniWindow() {
  const [p, setP] = useState<MiniPayload | null>(null);
  const [miniSize, setMiniSize] = useState<number>(loadMiniSize);
  const [mapAlpha, setMapAlpha] = useState<number>(loadMapAlpha);
  const session = useRef<MinimapSession | null>(null);
  const snapRef = useRef(true);
  snapRef.current = p?.snap ?? true;

  useEffect(() => {
    const un = listen<MiniPayload>("mini-data", (e) => setP(e.payload));
    void emitTo("main", "mini-ready"); // 본 창이 지금 데이터를 다시 보낸다(창이 늦게 뜬 경우)
    return () => {
      un.then((f) => f());
    };
  }, []);

  // 창 크기 = 지도 크기(본 창 미니맵과 같은 정사각형)
  useEffect(() => {
    getCurrentWindow().setSize(new LogicalSize(miniSize, miniSize)).catch(() => {});
  }, [miniSize]);

  useEffect(() => {
    const win = getCurrentWindow();
    let active = true;
    let unlisten: (() => void) | undefined;
    void loadWebUi().then(async (wasm) => {
      if (!active) return;
      session.current = wasm.start_minimap_window({
        cursor: () => invoke("get_cursor_position"),
        bounds: async () => {
          const [position, size] = await Promise.all([win.outerPosition(), win.outerSize()]);
          return { position, size };
        },
        monitors: availableMonitors,
        setPosition: ({ x, y }) => win.setPosition(new PhysicalPosition(x, y)),
        setClickThrough: (ignore) => invoke("set_click_through", { ignore, label: MINI_LABEL }),
        reportSnap: () => emitTo("main", "mini-snapped"),
      }, snapRef.current);
      const stop = await win.onMoved(() => session.current?.moved());
      if (active) unlisten = stop;
      else stop();
    }).catch((error: unknown) => console.error("Could not initialize the Rust minimap window", error));
    return () => {
      active = false;
      unlisten?.();
      session.current?.free();
      session.current = null;
    };
  }, []);

  useEffect(() => {
    session.current?.set_snap(p?.snap ?? true);
  }, [p?.snap]);

  if (!p) return null;
  const t = T[p.lang];
  return (
    <div className="overlay pip">
      <div
        className="card card-mini"
        style={
          {
            "--card-fs": `${p.fontSize}px`,
            width: `${miniSize}px`,
            ["--card-op" as string]: String(p.opacity / 100),
            ["--card-bg-alpha" as string]: String(p.bgOpacity / 100),
          } as React.CSSProperties
        }
      >
        <RadarPanel
          data={p.data}
          companionQuests={p.partyQuests}
          loading={false}
          t={t}
          lang={p.lang}
          showScav={p.showScav}
          onToggleScav={() => {}}
          onPickMap={() => {}}
          onClose={() => {}}
          story=""
          onPickStory={() => {}}
          size={miniSize}
          onSize={() => {}}
          mini
          miniSize={miniSize}
          onMiniSize={(px) => {
            setMiniSize(px);
            try {
              localStorage.setItem(RADAR_MINI_SIZE_KEY, String(px));
            } catch {}
          }}
          mapAlpha={mapAlpha}
          onMapAlpha={(v) => {
            setMapAlpha(v);
            try {
              localStorage.setItem(RADAR_MAP_ALPHA_KEY, String(v));
            } catch {}
          }}
          dragRegion
          onMiniClose={() => void emitTo("main", "mini-close")}
          onReference={(entry) => {
            if (entry && entry !== "raid" && entry.kind === "quest") {
              void emitTo("main", "mini-reference-quest", entry.id).catch(() => {});
            }
          }}
        />
      </div>
    </div>
  );
}
