import * as THREE from "three";

/**
 * The shared 2D/2.5D tabletop renderer, used identically by the GM console
 * and the player page. Deliberately browser-pure: nothing here imports app
 * code, so any rendering bug reproduces in plain Chrome DevTools.
 *
 * Coordinate system: 1 world unit = 1 map pixel, origin at the map image's
 * bottom-left. Grid origins from YAML are image-space (y down, from the
 * image top) — converted exactly once, here.
 *
 * Layer plan (bottom to top) — see docs/ARCHITECTURE.md §4:
 *   0 base map quad          4 dynamic lighting (per-light radial shadow FBO)
 *   1 shader-drawn grid      5 fog composite (explored × current visibility)
 *   2 tokens                 6 drawing layer (single canvas texture)
 *   3 walls (debug lines)    7 HTML overlay for pings/measurements
 *
 * This file ships layers 0–2, current-visibility fog, and token drag;
 * soft dynamic lighting and the persistent explored mask are next.
 */

export type GridType = "none" | "square" | "hex-pointy" | "hex-flat";

export interface GridConfig {
  type: GridType;
  /** Pixels per cell in map space. */
  cell: number;
  /** Map-space pixel of cell (0,0)'s corner — y measured from image top. */
  origin: [number, number];
}

export interface MapConfig {
  url: string;
  width: number;
  height: number;
}

export interface FogState {
  enabled: boolean;
  /** Visibility polygons in image-space pixels (y down from image top). */
  polygons: [number, number][][];
}

export type TokenSize = "medium" | "large" | "huge" | "gargantuan";

export const TOKEN_CELLS: Record<TokenSize, number> = {
  medium: 1,
  large: 2,
  huge: 3,
  gargantuan: 4,
};

export interface TokenView {
  id: string;
  actor: string;
  /** Grid cell [col, row], row 0 = top of the map image. */
  cell: [number, number];
  /** The GM console renders hidden tokens; players never receive them. */
  hidden: boolean;
  imageUrl: string;
  size: TokenSize;
}

type Listener = () => void;

/**
 * Framework-agnostic view state: UI frameworks write, the renderer reads.
 * Changes are pushed once; the render loop itself never allocates.
 */
export class SceneStore {
  map: MapConfig | null = null;
  grid: GridConfig = { type: "none", cell: 0, origin: [0, 0] };
  tokens: TokenView[] = [];
  fog: FogState = { enabled: false, polygons: [] };

  private listeners = new Set<Listener>();

  subscribe(listener: Listener): () => void {
    this.listeners.add(listener);
    return () => {
      this.listeners.delete(listener);
    };
  }

  setMap(map: MapConfig | null): void {
    this.map = map;
    this.changed();
  }

  setGrid(grid: GridConfig): void {
    this.grid = grid;
    this.changed();
  }

  setTokens(tokens: TokenView[]): void {
    this.tokens = tokens;
    this.changed();
  }

  setFog(fog: FogState): void {
    this.fog = fog;
    this.changed();
  }

  private changed(): void {
    for (const listener of this.listeners) listener();
  }
}

export interface TabletopHandles {
  renderer: THREE.WebGLRenderer;
  scene: THREE.Scene;
  camera: THREE.OrthographicCamera;
  /** Fires after a token drag settles on a grid cell (GM interaction). */
  onTokenDrop(handler: (tokenId: string, cell: [number, number]) => void): void;
  dispose(): void;
}

export interface TabletopOptions {
  /** Token dragging is a GM-console capability; players watch. */
  draggable?: boolean;
}

// GLSL1-style source compiled by THREE as GLSL3 (its prefix macros map
// varying/gl_FragColor); fwidth is core in ES3 — no extension pragmas.
const GRID_VERT = /* glsl */ `
  varying vec2 vMapPx;
  uniform vec2 uMapSize;
  void main() {
    vMapPx = vec2(uv.x * uMapSize.x, (1.0 - uv.y) * uMapSize.y);
    gl_Position = projectionMatrix * modelViewMatrix * vec4(position, 1.0);
  }
`;

const GRID_FRAG = /* glsl */ `
  varying vec2 vMapPx;
  uniform float uCell;
  uniform vec2 uOrigin;
  uniform float uGridOn;
  void main() {
    if (uGridOn < 0.5 || uCell <= 0.5) discard;
    vec2 c = (vMapPx - uOrigin) / uCell;
    vec2 w = abs(fract(c - 0.5) - 0.5) / fwidth(c);
    float line = 1.0 - min(min(w.x, w.y), 1.0);
    gl_FragColor = vec4(0.02, 0.02, 0.04, line * 0.5);
  }
`;

export function createTabletop(
  canvas: HTMLCanvasElement,
  store: SceneStore,
  options: TabletopOptions = {},
): TabletopHandles {
  const renderer = new THREE.WebGLRenderer({
    canvas,
    antialias: false,
    powerPreference: "high-performance",
  });
  renderer.outputColorSpace = THREE.SRGBColorSpace;

  const scene = new THREE.Scene();
  const camera = new THREE.OrthographicCamera(-1, 1, 1, -1, 0.1, 10);
  camera.position.z = 1;

  const loader = new THREE.TextureLoader();
  const textures = new Map<string, { tex: THREE.Texture; ready: boolean }>();

  function textureFor(url: string): THREE.Texture | null {
    let entry = textures.get(url);
    if (!entry) {
      const tex = loader.load(url, () => {
        const e = textures.get(url);
        if (e) {
          e.ready = true;
          rebuild(); // pixels arrived — anything waiting on them re-renders
        }
      });
      tex.colorSpace = THREE.SRGBColorSpace;
      entry = { tex, ready: false };
      textures.set(url, entry);
    }
    return entry.ready ? entry.tex : null;
  }

  // --- Layer 0: map quad -------------------------------------------------
  const mapMaterial = new THREE.MeshBasicMaterial({ color: 0x14171d });
  let mapMesh = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), mapMaterial);
  mapMesh.renderOrder = 0;
  scene.add(mapMesh);

  // --- Layer 1: shader-drawn grid ----------------------------------------
  const gridUniforms = {
    uMapSize: { value: new THREE.Vector2(1, 1) },
    uCell: { value: 0 },
    uOrigin: { value: new THREE.Vector2(0, 0) },
    uGridOn: { value: 0 },
  };
  const gridMaterial = new THREE.ShaderMaterial({
    glslVersion: THREE.GLSL3,
    vertexShader: GRID_VERT,
    fragmentShader: GRID_FRAG,
    uniforms: gridUniforms,
    transparent: true,
    depthWrite: false,
  });
  const gridMesh = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), gridMaterial);
  gridMesh.renderOrder = 1;
  scene.add(gridMesh);

  // --- Layer 2: tokens ----------------------------------------------------
  const tokenGroup = new THREE.Group();
  tokenGroup.renderOrder = 2;
  scene.add(tokenGroup);
  const tokenMeshes = new Map<string, THREE.Mesh>();

  // --- Layer 2.5: fog of war ----------------------------------------------
  // Rasterized once per change on a Canvas2D (map-pixel resolution), never
  // per frame: polygons come from the host's CPU sweep, event-driven.
  const fogCanvas = document.createElement("canvas");
  const fogTexture = new THREE.CanvasTexture(fogCanvas);
  fogTexture.colorSpace = THREE.SRGBColorSpace;
  const fogMaterial = new THREE.MeshBasicMaterial({
    map: fogTexture,
    transparent: true,
    depthWrite: false,
  });
  const fogMesh = new THREE.Mesh(new THREE.PlaneGeometry(1, 1), fogMaterial);
  fogMesh.renderOrder = 3;
  fogMesh.visible = false;
  scene.add(fogMesh);

  function rebuildFog(): void {
    const map = store.map;
    if (!map || !store.fog.enabled) {
      fogMesh.visible = false;
      return;
    }
    if (fogCanvas.width !== map.width || fogCanvas.height !== map.height) {
      fogCanvas.width = map.width;
      fogCanvas.height = map.height;
    }
    const ctx = fogCanvas.getContext("2d");
    if (!ctx) return;
    ctx.globalCompositeOperation = "source-over";
    ctx.clearRect(0, 0, map.width, map.height);
    ctx.fillStyle = "rgba(2, 3, 6, 0.92)";
    ctx.fillRect(0, 0, map.width, map.height);
    // punch the lit polygons out of the darkness
    ctx.globalCompositeOperation = "destination-out";
    for (const poly of store.fog.polygons) {
      const first = poly[0];
      if (poly.length < 3 || !first) continue;
      ctx.beginPath();
      ctx.moveTo(first[0], first[1]);
      for (let i = 1; i < poly.length; i++) {
        const pt = poly[i];
        if (!pt) continue;
        ctx.lineTo(pt[0], pt[1]);
      }
      ctx.closePath();
      ctx.fill();
    }
    ctx.globalCompositeOperation = "source-over";
    fogMesh.geometry.dispose();
    fogMesh.geometry = new THREE.PlaneGeometry(map.width, map.height);
    fogMesh.position.set(map.width / 2, map.height / 2, 0.3);
    fogTexture.needsUpdate = true;
    fogMesh.visible = true;
  }

  function rebuildMapLayers(): void {
    const map = store.map;
    if (!map) return;
    const tex = textureFor(map.url);
    mapMaterial.map = tex ?? null;
    mapMaterial.color.set(tex ? 0xffffff : 0x14171d);
    mapMaterial.needsUpdate = true;
    for (const mesh of [mapMesh, gridMesh]) {
      mesh.geometry.dispose();
      mesh.geometry = new THREE.PlaneGeometry(map.width, map.height);
      mesh.position.set(map.width / 2, map.height / 2, mesh === mapMesh ? 0 : 0.1);
    }
    gridUniforms.uMapSize.value.set(map.width, map.height);
    gridUniforms.uCell.value = store.grid.cell;
    gridUniforms.uOrigin.value.set(store.grid.origin[0], store.grid.origin[1]);
    gridUniforms.uGridOn.value = store.grid.type === "square" && store.grid.cell > 0 ? 1 : 0;
    fitToMap(map);
    rebuildTokens();
  }

  function tokenWorldPos(token: TokenView): { x: number; y: number } | null {
    const map = store.map;
    if (!map) return null;
    const [col, row] = token.cell;
    const cells = TOKEN_CELLS[token.size] ?? 1;
    const imgX = store.grid.origin[0] + (col + cells / 2) * store.grid.cell;
    const imgY = store.grid.origin[1] + (row + cells / 2) * store.grid.cell;
    return { x: imgX, y: map.height - imgY };
  }

  function rebuildTokens(): void {
    if (!store.map) return;
    const seen = new Set<string>();
    for (const token of store.tokens) {
      seen.add(token.id);
      const pos = tokenWorldPos(token);
      if (!pos) continue;
      const cells = TOKEN_CELLS[token.size] ?? 1;
      const side = cells * store.grid.cell;
      let entry = tokenMeshes.get(token.id);
      if (entry && Math.abs(entry.scale.x * baseSize(entry) - side) > 0.5) {
        entry.geometry.dispose();
        entry.geometry = new THREE.PlaneGeometry(side, side);
      }
      if (!entry) {
        entry = new THREE.Mesh(
          new THREE.PlaneGeometry(side, side),
          new THREE.MeshBasicMaterial({ transparent: true, depthWrite: false }),
        );
        entry.renderOrder = 2;
        tokenMeshes.set(token.id, entry);
        tokenGroup.add(entry);
      }
      const mat = entry.material as THREE.MeshBasicMaterial;
      const tex = textureFor(token.imageUrl);
      if (tex && mat.map !== tex) {
        mat.map = tex;
        mat.needsUpdate = true;
      }
      entry.position.set(pos.x, pos.y, 0.2);
      // hidden tokens render at 35% — the GM sees everything (locked decision)
      (entry.material as THREE.MeshBasicMaterial).opacity = token.hidden ? 0.35 : 1;
    }
    for (const [id, mesh] of tokenMeshes) {
      if (!seen.has(id)) {
        tokenGroup.remove(mesh);
        mesh.geometry.dispose();
        (mesh.material as THREE.Material).dispose();
        tokenMeshes.delete(id);
      }
    }
  }

  const baseSize = (mesh: THREE.Mesh) =>
    (mesh.geometry as THREE.PlaneGeometry).parameters.width;

  function rebuild(): void {
    if (store.map && (mapMesh.geometry as THREE.PlaneGeometry).parameters.width !== store.map.width) {
      rebuildMapLayers();
    }
    rebuildTokens();
    rebuildFog();
  }
  const unsubscribe = store.subscribe(rebuild);

  // --- Camera: orthographic, pan/zoom anchored at the cursor --------------
  let zoom = 1; // css px per map px
  let targetX = 0;
  let targetY = 0;

  function applyCamera(): void {
    const w = canvas.clientWidth || 640;
    const h = canvas.clientHeight || 480;
    const hw = w / 2 / zoom;
    const hh = h / 2 / zoom;
    camera.left = targetX - hw;
    camera.right = targetX + hw;
    camera.top = targetY + hh;
    camera.bottom = targetY - hh;
    camera.updateProjectionMatrix();
  }

  function fitToMap(map: MapConfig): void {
    const w = canvas.clientWidth || 640;
    const h = canvas.clientHeight || 480;
    zoom = Math.min(w / map.width, h / map.height) * 0.95;
    zoom = Math.max(0.05, Math.min(zoom, 12));
    targetX = map.width / 2;
    targetY = map.height / 2;
    applyCamera();
  }

  function resize(): void {
    const w = canvas.clientWidth || 640;
    const h = canvas.clientHeight || 480;
    renderer.setPixelRatio(Math.min(window.devicePixelRatio, 2));
    renderer.setSize(w, h, false);
    applyCamera();
  }

  const observer = new ResizeObserver(resize);
  observer.observe(canvas);
  resize();

  canvas.addEventListener(
    "wheel",
    (e) => {
      e.preventDefault();
      const rect = canvas.getBoundingClientRect();
      const w = canvas.clientWidth || 640;
      const h = canvas.clientHeight || 480;
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      const worldX = targetX + (px - w / 2) / zoom;
      const worldY = targetY - (py - h / 2) / zoom;
      zoom = Math.max(0.05, Math.min(12, zoom * Math.exp(-e.deltaY * 0.0015)));
      targetX = worldX - (px - w / 2) / zoom;
      targetY = worldY + (py - h / 2) / zoom;
      applyCamera();
    },
    { passive: false },
  );

  let dragging = false;
  let lastX = 0;
  let lastY = 0;
  let dragTokenId: string | null = null;
  let dragOffset: { x: number; y: number } | null = null;
  // ref object, not a plain let: TS narrows a let-null across closures and
  // calls the handler type `never`
  const tokenDropRef: {
    current: ((tokenId: string, cell: [number, number]) => void) | null;
  } = { current: null };
  const draggable = options.draggable ?? false;

  function worldAt(clientX: number, clientY: number): { x: number; y: number } {
    const rect = canvas.getBoundingClientRect();
    const w = canvas.clientWidth || 640;
    const h = canvas.clientHeight || 480;
    return {
      x: targetX + (clientX - rect.left - w / 2) / zoom,
      y: targetY - (clientY - rect.top - h / 2) / zoom,
    };
  }

  canvas.addEventListener("pointerdown", (e) => {
    if (e.button !== 0) return;
    if (draggable && store.map) {
      const world = worldAt(e.clientX, e.clientY);
      // topmost first: insertion order reversed
      for (const [id, mesh] of [...tokenMeshes.entries()].reverse()) {
        const size = (mesh.geometry as THREE.PlaneGeometry).parameters.width;
        if (
          Math.abs(world.x - mesh.position.x) <= size / 2 &&
          Math.abs(world.y - mesh.position.y) <= size / 2
        ) {
          dragTokenId = id;
          dragOffset = { x: world.x - mesh.position.x, y: world.y - mesh.position.y };
          canvas.setPointerCapture(e.pointerId);
          return; // a token drag wins over panning
        }
      }
    }
    dragging = true;
    lastX = e.clientX;
    lastY = e.clientY;
    canvas.setPointerCapture(e.pointerId);
  });
  canvas.addEventListener("pointermove", (e) => {
    if (dragTokenId && dragOffset) {
      const world = worldAt(e.clientX, e.clientY);
      const mesh = tokenMeshes.get(dragTokenId);
      if (mesh) mesh.position.set(world.x - dragOffset.x, world.y - dragOffset.y, 0.2);
      return;
    }
    if (!dragging) return;
    targetX -= (e.clientX - lastX) / zoom;
    targetY += (e.clientY - lastY) / zoom;
    lastX = e.clientX;
    lastY = e.clientY;
    applyCamera();
  });
  canvas.addEventListener("pointerup", () => {
    if (dragTokenId) {
      const mesh = tokenMeshes.get(dragTokenId);
      const map = store.map;
      if (mesh && map && store.grid.cell > 0) {
        const imgX = mesh.position.x;
        const imgY = map.height - mesh.position.y; // world → image space
        const col = Math.floor((imgX - store.grid.origin[0]) / store.grid.cell);
        const row = Math.floor((imgY - store.grid.origin[1]) / store.grid.cell);
        tokenDropRef.current?.(dragTokenId, [col, row]);
      }
      dragTokenId = null;
      dragOffset = null;
    }
    dragging = false;
  });

  renderer.setAnimationLoop(() => {
    renderer.render(scene, camera);
  });

  return {
    renderer,
    scene,
    camera,
    onTokenDrop(handler) {
      tokenDropRef.current = handler;
    },
    dispose() {
      unsubscribe();
      renderer.setAnimationLoop(null);
      observer.disconnect();
      mapMesh.geometry.dispose();
      gridMesh.geometry.dispose();
      fogMesh.geometry.dispose();
      mapMaterial.dispose();
      gridMaterial.dispose();
      fogMaterial.dispose();
      fogTexture.dispose();
      for (const [, mesh] of tokenMeshes) {
        mesh.geometry.dispose();
        (mesh.material as THREE.Material).dispose();
      }
      for (const [, entry] of textures) entry.tex.dispose();
      renderer.dispose();
    },
  };
}
