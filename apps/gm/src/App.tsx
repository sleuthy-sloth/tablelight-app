import { useEffect, useRef } from "react";
import {
  SceneStore,
  createTabletop,
  type TokenSize,
} from "@gridloom/render-core";

async function getJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${res.status} ${url}`);
  return res.json() as Promise<T>;
}

/**
 * Dev wiring: pulls the scene definition, journal state, and actor sheets
 * from the local vtt-dev server (proxied by Vite) and pushes them into the
 * SceneStore. When the Tauri shell lands, this block is replaced by typed
 * IPC through packages/protocol — the SceneStore contract stays.
 */
export default function App() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const hintRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const store = new SceneStore();
    const handles = createTabletop(canvas, store);
    let cancelled = false;

    (async () => {
      try {
        const scene = await getJson<Record<string, any>>(
          "/api/definition?path=Scenes/Yarrow Hollow.md",
        );
        store.setGrid(scene.grid);
        if (cancelled) return;

        const mapUrl = `/vault/${scene.map}`;
        const img = new Image();
        img.src = mapUrl;
        await img.decode();
        if (cancelled) return;
        store.setMap({
          url: mapUrl,
          width: img.naturalWidth,
          height: img.naturalHeight,
        });

        const [state, actors] = await Promise.all([
          getJson<Record<string, any>>("/api/state"),
          getJson<Record<string, Record<string, any>>>("/api/actors"),
        ]);
        if (cancelled) return;

        const rawTokens: Record<string, any> = state.tokens ?? {};
        const tokens = Object.entries(rawTokens).map(([id, t]) => {
          const actor = actors[t.actor] ?? {};
          return {
            id,
            actor: t.actor,
            cell: t.cell,
            hidden: t.hidden,
            imageUrl: `/vault/${actor.token ?? ""}`,
            size: (actor.token_size ?? "medium") as TokenSize,
          };
        });
        store.setTokens(tokens);
        if (hintRef.current) {
          hintRef.current.textContent =
            "Yarrow Hollow · scroll = zoom · drag = pan · the 35% token is hidden from players";
        }
      } catch {
        if (hintRef.current) {
          hintRef.current.textContent =
            "vault dev server not reachable — run: cargo run -p vtt-dev -- examples/yarrow-hollow";
        }
      }
    })();

    return () => {
      cancelled = true;
      handles.dispose();
    };
  }, []);

  return (
    <>
      <canvas id="tabletop" ref={canvasRef} />
      <div id="hint" ref={hintRef}>
        Gridloom GM console — loading the vault…
      </div>
    </>
  );
}
