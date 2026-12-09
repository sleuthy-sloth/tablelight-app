import { SceneStore, createTabletop } from "@tablelight/render-core";

const canvas = document.querySelector<HTMLCanvasElement>("#tabletop");
if (!canvas) throw new Error("#tabletop canvas missing");

// Phase 1: render the local scene from the GM's vault.
// Phase 2: mount the net layer, apply event envelopes through the wasm
// core, and interpolate remote token movement at 20 Hz.
createTabletop(canvas, new SceneStore());
