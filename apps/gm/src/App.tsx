import { useEffect, useRef } from "react";
import {
  SceneStore,
  createTabletop,
  type TokenSize,
  type TokenView,
} from "@tablelight/render-core";

async function getJson<T>(url: string): Promise<T> {
  const res = await fetch(url);
  if (!res.ok) throw new Error(`${res.status} ${url}`);
  return res.json() as Promise<T>;
}

function tokensFromState(
  state: Record<string, any>,
  actors: Record<string, Record<string, any>>,
): TokenView[] {
  const raw: Record<string, any> = state.tokens ?? {};
  return Object.entries(raw).map(([id, t]) => {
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
}

/**
 * Dev wiring: pulls the scene definition, journal state, actor sheets and
 * light fields-of-view from the local vtt-dev server (proxied by Vite).
 * Token drops POST authoritative TokenMoved events to the journal; an SSE
 * subscription (/api/events) pushes vault changes from Obsidian etc., so
 * there is no polling. When the Tauri shell lands this block becomes typed
 * IPC through packages/protocol — the SceneStore contract stays.
 */
export default function App() {
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const hintRef = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const store = new SceneStore();
    const handles = createTabletop(canvas, store, { draggable: true });
    let cancelled = false;
    let tokens: TokenView[] = [];
    let actors: Record<string, Record<string, any>> = {};
    let lastSeq = -1;

    const setHint = (text: string) => {
      if (hintRef.current) hintRef.current.textContent = text;
    };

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

        actors = await getJson("/api/actors");
        const state = await getJson<Record<string, any>>("/api/state");
        if (cancelled) return;
        lastSeq = state.seq ?? 0;
        tokens = tokensFromState(state, actors);
        store.setTokens(tokens);

        if (scene.fog && scene.fog.mode !== "off") {
          const fovs = await getJson<Array<Record<string, any>>>("/api/visibility");
          const polygons = fovs
            .map((f) => f.polygon as [number, number][] | null)
            .filter((p): p is [number, number][] => Array.isArray(p));
          store.setFog({ enabled: true, polygons });
        }
        setHint(
          "Yarrow Hollow · drag tokens (writes the journal) · scroll zooms · drag pans",
        );
      } catch {
        setHint(
          "vault dev server not reachable — run: cargo run -p vtt-dev -- examples/yarrow-hollow",
        );
      }
    })();

    handles.onTokenDrop((tokenId, cell) => {
      // optimistic — the GM console IS the authority in dev mode
      tokens = tokens.map((t) => (t.id === tokenId ? { ...t, cell } : t));
      store.setTokens(tokens);
      fetch("/api/event", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({
          author: "gm",
          event: { type: "token_moved", token: tokenId, to: cell },
        }),
      })
        .then(async (res) => {
          if (!res.ok) throw new Error(String(res.status));
          const ack = (await res.json()) as { seq: number };
          lastSeq = Math.max(lastSeq, ack.seq);
          setHint(
            `token ${tokenId} → [${cell[0]}, ${cell[1]}] · journal seq ${ack.seq}`,
          );
        })
        .catch(async () => {
          // rejected: snap back to what the journal actually says
          try {
            const state = await getJson<Record<string, any>>("/api/state");
            tokens = tokensFromState(state, actors);
            store.setTokens(tokens);
            setHint("move rejected — restored from journal");
          } catch {
            /* server gone; keep the last view */
          }
        });
    });

    // Wave 2 (D7): no polling. The host pushes vault events over SSE;
    // state changes arrive through the POST acks — the console is the
    // authority in dev mode.
    const source = new EventSource("/api/events");
    source.addEventListener("vault", (msg) => {
      try {
        const ev = JSON.parse((msg as MessageEvent).data) as {
          kind: string;
          path?: string;
          why?: string;
        };
        if (ev.kind === "definition_invalid") {
          setHint(`needs attention: ${ev.path} — ${ev.why}`);
          return;
        }
        if (ev.kind === "definition_removed") {
          setHint(`removed from vault: ${ev.path}`);
          return;
        }
        if (ev.kind === "definition_updated") {
          // an Obsidian edit touched a definition: refresh the sheets the
          // tokens point at (scene reload lands with the renderer wave)
          getJson<Record<string, Record<string, any>>>("/api/actors")
            .then((fresh) => {
              actors = fresh;
              tokens = tokens.map((t) => {
                const actor = actors[t.actor] ?? {};
                return {
                  ...t,
                  imageUrl: `/vault/${actor.token ?? ""}`,
                  size: (actor.token_size ?? "medium") as TokenSize,
                };
              });
              store.setTokens(tokens);
              setHint(`vault edit picked up: ${ev.path}`);
            })
            .catch(() => {
              /* keep the last good view */
            });
        }
        // asset_changed: bytes changed — renderer re-fetch lands wave 3
      } catch {
        /* malformed event; ignore */
      }
    });

    return () => {
      cancelled = true;
      source.close();
      handles.dispose();
    };
  }, []);

  return (
    <>
      <canvas id="tabletop" ref={canvasRef} />
      <div id="hint" ref={hintRef}>
        Tablelight GM console — loading the vault…
      </div>
    </>
  );
}
