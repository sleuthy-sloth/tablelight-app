import { useEffect, useRef } from "react";
import { createTabletop } from "@gridloom/render-core";

export default function App() {
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    const handles = createTabletop(canvas);
    return () => handles.dispose();
  }, []);

  return (
    <>
      <canvas id="tabletop" ref={canvasRef} />
      <div id="hint">
        Gridloom GM console — scaffolding. Tauri shell + vtt-host IPC land
        next (see apps/gm/README.md).
      </div>
    </>
  );
}
