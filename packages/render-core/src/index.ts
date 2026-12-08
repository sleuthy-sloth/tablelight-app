import * as THREE from "three";

/**
 * The shared 2D/2.5D tabletop renderer, used identically by the GM console
 * and the player page. Deliberately browser-pure: nothing here imports app
 * code, so any rendering bug reproduces in plain Chrome DevTools.
 *
 * Layer plan (bottom to top) — see docs/ARCHITECTURE.md §4:
 *   0 base map quad          4 dynamic lighting (per-light radial shadow FBO)
 *   1 shader-drawn grid      5 fog composite (explored × current visibility)
 *   2 tokens                 6 drawing layer (single canvas texture)
 *   3 walls (debug lines)    7 HTML overlay for pings/measurements
 *
 * This file ships layer 0 plus the render loop; layers land incrementally.
 */

export interface TabletopHandles {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.OrthographicCamera;
  dispose(): void;
}

export function createTabletop(canvas: HTMLCanvasElement): TabletopHandles {
  const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: false,
    powerPreference: "high-performance",
  });
  renderer.outputColorSpace = THREE.SRGBColorSpace;

  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 1;

  // Placeholder "map" quad — replaced by the textured map pyramid in Phase 1.
  const quad = new THREE.Mesh(
    new THREE.PlaneGeometry(1.6, 1),
    new THREE.MeshBasicMaterial({ color: 0x2a3142 }),
  );
  scene.add(quad);

  function resize() {
    const w = canvas.clientWidth || 640;
    const h = canvas.clientHeight || 480;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setSize(w, h, false);
    const aspect = w / h;
    camera.left = -aspect;
    camera.right = aspect;
    camera.top = 1;
    camera.bottom = -1;
    camera.updateProjectionMatrix();
  }

  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  resize();

  renderer.setAnimationLoop(() => {
    renderer.render(scene, camera);
  });

  return {
    renderer,
    scene,
    camera,
    dispose() {
      renderer.setAnimationLoop(null);
      observer.disconnect();
      quad.geometry.dispose();
      (quad.material as THREE.Material).dispose();
      renderer.dispose();
    },
  };
}
