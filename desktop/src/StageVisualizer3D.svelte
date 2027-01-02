<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';
  import {
    clampCoord,
    defaultPlacementForIndex,
    horizontalTrussEndpoints,
    snapToTruss,
    type FixturePlacement,
    type StageDesign,
    type StageTruss,
  } from './stage3dModel';

  export interface FixtureVisualState {
    id: string;
    name: string;
    category: string;
    group: string;
    address: number;
    pan: number;
    tilt: number;
    r: number;
    g: number;
    b: number;
    w: number;
    dimmer: number;
    strobe: number;
    movement: string;
    effect: string;
  }

  let {
    selectedIds = [],
    frozen = false,
    blackout = false,
    onSelectFixture,
    compact = false,
    stageDesign,
    designerMode = false,
    snapEnabled = true,
    onDropFixture,
    onMoveFixture,
    onContextMenuFixture,
  }: {
    selectedIds?: string[];
    frozen?: boolean;
    blackout?: boolean;
    onSelectFixture?: (id: string) => void;
    compact?: boolean;
    stageDesign?: StageDesign;
    designerMode?: boolean;
    snapEnabled?: boolean;
    onDropFixture?: (fixtureId: string, placement: FixturePlacement) => void;
    onMoveFixture?: (fixtureId: string, placement: FixturePlacement) => void;
    onContextMenuFixture?: (fixtureId: string, clientX: number, clientY: number) => void;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let fixtures = $state<FixtureVisualState[]>([]);
  let haze = $state(0.68);
  let showLabels = $state(true);
  let showMetrics = $state(true);

  // Cámara orbital 3D (radianes)
  let camYaw = $state(0.42);
  let camPitch = $state(0.32);
  let camDist = $state(13.0);

  let draggingCamera = false;
  let draggingFixtureId = $state<string | null>(null);
  let draggingFixturePlaneY = 2.0;
  let dragMoved = false;
  let lastX = 0;
  let lastY = 0;
  let dropPreview = $state<FixturePlacement | null>(null);
  let hoveredFixtureId = $state<string | null>(null);

  interface HitTarget {
    id: string;
    x: number;
    y: number;
    r: number;
    worldY: number;
  }
  let hitTargets: HitTarget[] = [];

  type Vec3 = [number, number, number];

  function setCamera(preset: 'iso' | 'front' | 'top' | 'dj') {
    if (preset === 'iso') {
      camYaw = 0.42;
      camPitch = 0.32;
      camDist = 13.0;
    } else if (preset === 'front') {
      camYaw = 0.0;
      camPitch = 0.14;
      camDist = 12.2;
    } else if (preset === 'top') {
      camYaw = 0.0;
      camPitch = 1.24;
      camDist = 14.0;
    } else if (preset === 'dj') {
      camYaw = Math.PI;
      camPitch = 0.22;
      camDist = 11.4;
    }
  }

  function findHitAt(px: number, py: number): HitTarget | null {
    let best: HitTarget | null = null;
    let bestDist = Infinity;
    for (const hit of hitTargets) {
      const d = Math.hypot(hit.x - px, hit.y - py);
      if (d <= hit.r && d < bestDist) {
        best = hit;
        bestDist = d;
      }
    }
    return best;
  }

  /**
   * Intersecta el rayo de cámara en coordenadas de canvas `(px, py)` contra un
   * plano horizontal `y = targetY` en espacio del escenario 3D.
   */
  function screenToWorldAtY(px: number, py: number, targetY: number): Vec3 {
    const canvas = canvasEl;
    if (!canvas) return [0, targetY, -2.2];
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(240, rect.width);
    const h = Math.max(160, rect.height);
    const fov = Math.min(w, h) * 1.15;

    // Dirección del rayo en espacio cámara (z hacia adelante)
    const dirCamX = (px - w * 0.5) / fov;
    const dirCamY = (h * 0.54 - py) / fov;
    const dirCamZ = 1.0;

    // Origen de la cámara en espacio cámara es (0, 0, -camDist)
    const cosY = Math.cos(camYaw);
    const sinY = Math.sin(camYaw);
    const cosP = Math.cos(camPitch);
    const sinP = Math.sin(camPitch);

    const invRot = (cx: number, cy: number, cz: number): Vec3 => {
      // Inversa de pitch (rotación +camPitch en X)
      const ty = cy * cosP + cz * sinP;
      const rz1 = -cy * sinP + cz * cosP;
      // Inversa de yaw (rotación +camYaw en Y)
      const tx = cx * cosY + rz1 * sinY;
      const tz = -cx * sinY + rz1 * cosY;
      return [tx, ty, tz];
    };

    const camOriginRel = invRot(0, 0, -camDist);
    const camOrigin: Vec3 = [camOriginRel[0], camOriginRel[1] + 1.85, camOriginRel[2]];
    const rayDir = invRot(dirCamX, dirCamY, dirCamZ);

    if (Math.abs(rayDir[1]) < 0.05) {
      // Si la cámara está casi horizontal, proyectar a profundidad fija z = -2.2
      const tz = -2.2;
      const t = Math.abs(rayDir[2]) > 0.05 ? (tz - camOrigin[2]) / rayDir[2] : camDist;
      const wx = clampCoord(camOrigin[0] + rayDir[0] * t, -9.5, 9.5);
      const wy = clampCoord(camOrigin[1] + rayDir[1] * t, 0.28, 8.5);
      return [wx, wy, tz];
    }

    const t = (targetY - camOrigin[1]) / rayDir[1];
    if (t <= 0.1 || t > 60) {
      return [0, targetY, -2.2];
    }
    return [
      clampCoord(camOrigin[0] + rayDir[0] * t, -9.5, 9.5),
      clampCoord(targetY, 0.28, 9.0),
      clampCoord(camOrigin[2] + rayDir[2] * t, -7.5, 5.5),
    ];
  }

  function resolveDropPlacement(clientX: number, clientY: number, preferredY?: number): FixturePlacement {
    const trusses = stageDesign?.trusses ?? [];
    const rect = canvasEl?.getBoundingClientRect();
    const px = rect ? clientX - rect.left : 0;
    const py = rect ? clientY - rect.top : 0;

    // Si hay trusses horizontales y el usuario suelta en la mitad superior, probar plano del truss
    const mainH = trusses.find((t) => t.kind === 'horizontal');
    const planeY =
      preferredY ??
      (mainH && rect && py < rect.height * 0.62 ? mainH.heightM : 0.28);
    const [wx, wy, wz] = screenToWorldAtY(px, py, planeY);
    if (snapEnabled && trusses.length > 0) {
      return snapToTruss(wx, wy, wz, trusses, 1.15);
    }
    return {
      x: wx,
      y: wy,
      z: wz,
      mount: wy < 0.8 ? 'floor' : 'hanging',
      trussId: null,
    };
  }

  function onPointerDown(e: PointerEvent) {
    if (e.button === 2) return; // clic derecho lo gestiona onContextMenu
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;
    dragMoved = false;
    lastX = e.clientX;
    lastY = e.clientY;

    if (designerMode && onMoveFixture) {
      const hit = findHitAt(px, py);
      if (hit) {
        draggingFixtureId = hit.id;
        draggingFixturePlaneY = hit.worldY;
        try {
          (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
        } catch {
          // ignore
        }
        return;
      }
    }

    draggingCamera = true;
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      // ignore
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!canvasEl) return;
    const rect = canvasEl.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;

    if (draggingFixtureId && onMoveFixture) {
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      if (Math.abs(dx) + Math.abs(dy) > 3) dragMoved = true;
      lastX = e.clientX;
      lastY = e.clientY;
      const next = resolveDropPlacement(e.clientX, e.clientY, draggingFixturePlaneY);
      onMoveFixture(draggingFixtureId, next);
      return;
    }

    if (draggingCamera) {
      const dx = e.clientX - lastX;
      const dy = e.clientY - lastY;
      if (Math.abs(dx) + Math.abs(dy) > 3) dragMoved = true;
      lastX = e.clientX;
      lastY = e.clientY;
      camYaw -= dx * 0.0075;
      camPitch = Math.max(-0.08, Math.min(1.42, camPitch + dy * 0.0065));
      return;
    }

    const hit = findHitAt(px, py);
    hoveredFixtureId = hit ? hit.id : null;
  }

  function onPointerUp(e: PointerEvent) {
    const wasDraggingFixture = draggingFixtureId !== null;
    const wasDraggingCamera = draggingCamera;
    draggingFixtureId = null;
    draggingCamera = false;

    if ((wasDraggingFixture || wasDraggingCamera) && !dragMoved && canvasEl && onSelectFixture) {
      const rect = canvasEl.getBoundingClientRect();
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      const hit = findHitAt(px, py);
      if (hit) onSelectFixture(hit.id);
    }
  }

  function onContextMenu(e: MouseEvent) {
    if (!canvasEl || !onContextMenuFixture) return;
    const rect = canvasEl.getBoundingClientRect();
    const px = e.clientX - rect.left;
    const py = e.clientY - rect.top;
    const hit = findHitAt(px, py);
    if (hit) {
      e.preventDefault();
      e.stopPropagation();
      onContextMenuFixture(hit.id, e.clientX, e.clientY);
    }
  }

  function onDragOver(e: DragEvent) {
    if (!designerMode) return;
    e.preventDefault();
    if (e.dataTransfer) e.dataTransfer.dropEffect = 'move';
    dropPreview = resolveDropPlacement(e.clientX, e.clientY);
  }

  function onDragLeave() {
    dropPreview = null;
  }

  function onDrop(e: DragEvent) {
    if (!designerMode || !onDropFixture) return;
    e.preventDefault();
    const fixtureId =
      e.dataTransfer?.getData('application/x-osvj-fixture') ||
      e.dataTransfer?.getData('text/plain') ||
      '';
    const placement = resolveDropPlacement(e.clientX, e.clientY);
    dropPreview = null;
    if (fixtureId) {
      onDropFixture(fixtureId, placement);
    }
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    camDist = Math.max(5.5, Math.min(24.0, camDist + e.deltaY * 0.008));
  }

  function project(
    p: Vec3,
    w: number,
    h: number,
    cosY: number,
    sinY: number,
    cosP: number,
    sinP: number,
    dist: number,
  ): { x: number; y: number; z: number; scale: number } | null {
    const tx = p[0];
    const ty = p[1] - 1.85;
    const tz = p[2];

    const rx = tx * cosY - tz * sinY;
    const rz1 = tx * sinY + tz * cosY;

    const ry = ty * cosP - rz1 * sinP;
    const rz = ty * sinP + rz1 * cosP + dist;

    if (rz <= 0.6) return null;
    const fov = Math.min(w, h) * 1.15;
    const scale = fov / rz;
    return {
      x: w * 0.5 + rx * scale,
      y: h * 0.54 - ry * scale,
      z: rz,
      scale,
    };
  }

  function placementForFixture(f: FixtureVisualState, index: number, count: number): FixturePlacement {
    const custom = stageDesign?.placements?.[f.id];
    if (custom) return custom;
    return defaultPlacementForIndex(index, count, stageDesign?.trusses ?? []);
  }

  function beamDirection(pan: number, tilt: number, mount: 'hanging' | 'floor' | 'totem'): Vec3 {
    const yaw = (pan - 0.5) * 2.15;
    const pitch =
      mount === 'floor'
        ? 0.25 + (1 - tilt) * 1.15
        : mount === 'totem'
          ? 0.08 - (tilt - 0.5) * 1.1
          : -0.35 - tilt * 1.05;
    const cp = Math.cos(pitch);
    const dx = Math.sin(yaw) * cp;
    const dy = Math.sin(pitch);
    const dz = Math.cos(yaw) * cp;
    const len = Math.hypot(dx, dy, dz) || 1;
    return [dx / len, dy / len, dz / len];
  }

  function mixRgb(f: FixtureVisualState): [number, number, number] {
    const r = Math.min(255, Math.round(f.r + f.w * 0.96));
    const g = Math.min(255, Math.round(f.g + f.w * 0.94));
    const b = Math.min(255, Math.round(f.b + f.w * 0.88));
    if (r === 0 && g === 0 && b === 0 && f.dimmer > 0.02) {
      return [245, 240, 255];
    }
    return [r, g, b];
  }

  function beamSpreadFor(category: string): { radius: number; length: number; isLaser: boolean; isHazer: boolean } {
    const cat = category.toLowerCase();
    if (cat.includes('laser')) return { radius: 1.9, length: 9.5, isLaser: true, isHazer: false };
    if (cat.includes('haze') || cat.includes('smoke') || cat.includes('fog')) {
      return { radius: 2.4, length: 4.0, isLaser: false, isHazer: true };
    }
    if (cat.includes('beam') || cat.includes('sharpy')) {
      return { radius: 0.42, length: 10.5, isLaser: false, isHazer: false };
    }
    if (cat.includes('strobe') || cat.includes('blinder')) {
      return { radius: 2.1, length: 7.2, isLaser: false, isHazer: false };
    }
    if (cat.includes('wash') || cat.includes('par') || cat.includes('bar')) {
      return { radius: 1.45, length: 8.2, isLaser: false, isHazer: false };
    }
    return { radius: 0.78, length: 9.6, isLaser: false, isHazer: false };
  }

  function drawTruss(
    ctx: CanvasRenderingContext2D,
    t: StageTruss,
    drawLine3D: (a: Vec3, b: Vec3, color: string, width?: number) => void,
    proj: (p: Vec3) => { x: number; y: number; z: number; scale: number } | null,
  ) {
    const mainCol = 'rgba(203,213,225,0.52)';
    const subCol = 'rgba(148,163,184,0.24)';

    if (t.kind === 'horizontal') {
      const { a, b } = horizontalTrussEndpoints(t);
      const thick = 0.28;
      // Dos cuerdas horizontales (superior e inferior) + diagonales por metro
      drawLine3D([a[0], a[1] + thick * 0.5, a[2]], [b[0], b[1] + thick * 0.5, b[2]], mainCol, 2.2);
      drawLine3D([a[0], a[1] - thick * 0.5, a[2]], [b[0], b[1] - thick * 0.5, b[2]], mainCol, 1.8);
      drawLine3D([a[0], a[1] - thick * 0.5, a[2]], [a[0], a[1] + thick * 0.5, a[2]], mainCol, 1.6);
      drawLine3D([b[0], b[1] - thick * 0.5, b[2]], [b[0], b[1] + thick * 0.5, b[2]], mainCol, 1.6);

      const segs = Math.max(2, Math.round(t.lengthM * 1.5));
      for (let i = 0; i < segs; i += 1) {
        const u0 = i / segs;
        const u1 = (i + 1) / segs;
        const x0 = a[0] + (b[0] - a[0]) * u0;
        const z0 = a[2] + (b[2] - a[2]) * u0;
        const x1 = a[0] + (b[0] - a[0]) * u1;
        const z1 = a[2] + (b[2] - a[2]) * u1;
        drawLine3D([x0, a[1] - thick * 0.5, z0], [x1, a[1] + thick * 0.5, z1], subCol, 1);
      }

      if (showMetrics && designerMode) {
        const mid = proj([(a[0] + b[0]) * 0.5, a[1] + 0.35, (a[2] + b[2]) * 0.5]);
        if (mid) {
          ctx.font = '600 10px Inter, system-ui, sans-serif';
          ctx.fillStyle = 'rgba(196,181,253,0.9)';
          ctx.textAlign = 'center';
          ctx.fillText(`${t.name} · ${t.lengthM.toFixed(1)}m @ ${t.heightM.toFixed(1)}m`, mid.x, mid.y);
        }
      }
      return;
    }

    if (t.kind === 'vertical') {
      const half = Math.max(0.14, Math.min(0.32, (t.lengthM || 0.35) * 0.5));
      const y0 = t.y;
      const y1 = t.y + t.heightM;
      // 4 esquinas de torre / tótem
      const corners: [number, number][] = [
        [t.x - half, t.z - half],
        [t.x + half, t.z - half],
        [t.x + half, t.z + half],
        [t.x - half, t.z + half],
      ];
      for (const [cx, cz] of corners) {
        drawLine3D([cx, y0, cz], [cx, y1, cz], mainCol, 1.8);
      }
      // Base y tope
      for (let i = 0; i < 4; i += 1) {
        const [x0, z0] = corners[i];
        const [x1, z1] = corners[(i + 1) % 4];
        drawLine3D([x0, y0, z0], [x1, y0, z1], mainCol, 1.5);
        drawLine3D([x0, y1, z0], [x1, y1, z1], mainCol, 1.8);
      }
      // Diagonales
      const steps = Math.max(2, Math.round(t.heightM * 1.4));
      for (let i = 0; i < steps; i += 1) {
        const ya = y0 + (t.heightM * i) / steps;
        const yb = y0 + (t.heightM * (i + 1)) / steps;
        drawLine3D([corners[0][0], ya, corners[0][1]], [corners[1][0], yb, corners[1][1]], subCol, 1);
        drawLine3D([corners[2][0], ya, corners[2][1]], [corners[3][0], yb, corners[3][1]], subCol, 1);
      }

      if (showMetrics && designerMode) {
        const top = proj([t.x, y1 + 0.32, t.z]);
        if (top) {
          ctx.font = '600 10px Inter, system-ui, sans-serif';
          ctx.fillStyle = 'rgba(125,211,252,0.9)';
          ctx.textAlign = 'center';
          ctx.fillText(`${t.name} · ${t.heightM.toFixed(1)}m`, top.x, top.y);
        }
      }
      return;
    }

    if (t.kind === 'arch') {
      const halfSpan = Math.max(1, t.lengthM * 0.5);
      const rad = (t.rotY * Math.PI) / 180;
      const cosR = Math.cos(rad);
      const sinR = Math.sin(rad);
      const segs = 18;
      for (let i = 0; i < segs; i += 1) {
        const a1 = (i / segs) * Math.PI;
        const a2 = ((i + 1) / segs) * Math.PI;
        const lx1 = -Math.cos(a1) * halfSpan;
        const ly1 = Math.sin(a1) * t.heightM;
        const lx2 = -Math.cos(a2) * halfSpan;
        const ly2 = Math.sin(a2) * t.heightM;
        drawLine3D(
          [t.x + lx1 * cosR, t.y + ly1, t.z + lx1 * sinR],
          [t.x + lx2 * cosR, t.y + ly2, t.z + lx2 * sinR],
          mainCol,
          2.1,
        );
      }
      if (showMetrics && designerMode) {
        const top = proj([t.x, t.y + t.heightM + 0.35, t.z]);
        if (top) {
          ctx.font = '600 10px Inter, system-ui, sans-serif';
          ctx.fillStyle = 'rgba(196,181,253,0.9)';
          ctx.textAlign = 'center';
          ctx.fillText(`${t.name} · ${t.lengthM.toFixed(1)}m × ${t.heightM.toFixed(1)}m`, top.x, top.y);
        }
      }
      return;
    }

    if (t.kind === 'booth') {
      const halfW = Math.max(0.8, t.lengthM * 0.5);
      const halfD = 0.55;
      const y0 = t.y;
      const y1 = t.y + t.heightM;
      const boothCol = 'rgba(148,163,184,0.32)';
      const pts: [number, number][] = [
        [t.x - halfW, t.z - halfD],
        [t.x + halfW, t.z - halfD],
        [t.x + halfW, t.z + halfD],
        [t.x - halfW, t.z + halfD],
      ];
      for (let i = 0; i < 4; i += 1) {
        const [x0, z0] = pts[i];
        const [x1, z1] = pts[(i + 1) % 4];
        drawLine3D([x0, y0, z0], [x1, y0, z1], boothCol, 1.2);
        drawLine3D([x0, y1, z0], [x1, y1, z1], boothCol, 1.5);
        drawLine3D([x0, y0, z0], [x0, y1, z0], boothCol, 1.2);
      }
    }
  }

  function drawScene(nowMs: number) {
    const canvas = canvasEl;
    if (!canvas) return;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const rect = canvas.getBoundingClientRect();
    const w = Math.max(240, Math.round(rect.width));
    const h = Math.max(160, Math.round(rect.height));
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }

    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);

    const bg = ctx.createLinearGradient(0, 0, 0, h);
    bg.addColorStop(0, '#070510');
    bg.addColorStop(0.58, '#0c081b');
    bg.addColorStop(1, '#06040c');
    ctx.fillStyle = bg;
    ctx.fillRect(0, 0, w, h);

    const cosY = Math.cos(camYaw);
    const sinY = Math.sin(camYaw);
    const cosP = Math.cos(camPitch);
    const sinP = Math.sin(camPitch);
    const proj = (p: Vec3) => project(p, w, h, cosY, sinY, cosP, sinP, camDist);

    const drawLine3D = (a: Vec3, b: Vec3, color: string, width = 1) => {
      const pa = proj(a);
      const pb = proj(b);
      if (!pa || !pb) return;
      ctx.strokeStyle = color;
      ctx.lineWidth = width;
      ctx.beginPath();
      ctx.moveTo(pa.x, pa.y);
      ctx.lineTo(pb.x, pb.y);
      ctx.stroke();
    };

    // 1. Grilla métrica de escenario 3D (1 cuadro = 1 metro · 16m × 10m)
    for (let x = -8; x <= 8; x += 1) {
      drawLine3D(
        [x, 0, -5],
        [x, 0, 5],
        x === 0 ? 'rgba(139,92,246,0.32)' : 'rgba(148,163,184,0.11)',
        1,
      );
    }
    for (let z = -5; z <= 5; z += 1) {
      drawLine3D(
        [-8, 0, z],
        [8, 0, z],
        z === -2 ? 'rgba(56,189,248,0.24)' : 'rgba(148,163,184,0.11)',
        1,
      );
    }

    // 2. Estructuras Truss / Cabina DJ configuradas por metros
    const trusses = stageDesign?.trusses ?? [];
    for (const truss of trusses) {
      drawTruss(ctx, truss, drawLine3D, proj);
    }

    // 3. Indicador de drop al arrastrar un fixture desde la barra lateral
    if (dropPreview) {
      const pDrop = proj([dropPreview.x, dropPreview.y, dropPreview.z]);
      const pFloor = proj([dropPreview.x, 0, dropPreview.z]);
      if (pDrop && pFloor) {
        ctx.save();
        ctx.setLineDash([4, 4]);
        ctx.strokeStyle = 'rgba(56,189,248,0.65)';
        ctx.lineWidth = 1.4;
        ctx.beginPath();
        ctx.moveTo(pDrop.x, pDrop.y);
        ctx.lineTo(pFloor.x, pFloor.y);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.fillStyle = 'rgba(56,189,248,0.28)';
        ctx.strokeStyle = '#38bdf8';
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc(pDrop.x, pDrop.y, 12, 0, Math.PI * 2);
        ctx.fill();
        ctx.stroke();
        ctx.fillStyle = '#e0f2fe';
        ctx.font = '600 10px Inter, system-ui, sans-serif';
        ctx.textAlign = 'center';
        const snapTag = dropPreview.trussId ? 'SNAP TRUSS' : 'SUELTA AQUÍ';
        ctx.fillText(
          `${snapTag} (${dropPreview.x.toFixed(1)}m, ${dropPreview.y.toFixed(1)}m, ${dropPreview.z.toFixed(1)}m)`,
          pDrop.x,
          pDrop.y - 18,
        );
        ctx.restore();
      }
    }

    // 4. Evaluar fixtures y ordenar por profundidad (painter's algorithm)
    const count = fixtures.length;
    const renderItems = fixtures
      .map((f, index) => {
        const placement = placementForFixture(f, index, count);
        const origin: Vec3 = [placement.x, placement.y, placement.z];
        const pOrigin = proj(origin);
        return { f, index, placement, origin, pOrigin };
      })
      .filter((item) => item.pOrigin !== null)
      .sort((a, b) => b.pOrigin!.z - a.pOrigin!.z);

    const nextHits: HitTarget[] = [];

    // 4a. Proyecciones en el piso (spotlights)
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    for (const item of renderItems) {
      const { f, origin, placement } = item;
      const strobeGate =
        f.strobe > 0.05
          ? Math.sin(nowMs * (0.025 + f.strobe * 0.09) + item.index * 0.7) > 0
            ? 1.0
            : 0.08
          : 1.0;
      const intensity = blackout ? 0 : f.dimmer * strobeGate;
      if (intensity <= 0.015) continue;

      const [r, g, b] = mixRgb(f);
      const spec = beamSpreadFor(f.category);
      const dir = beamDirection(f.pan, f.tilt, placement.mount);

      if (dir[1] < -0.04 && !spec.isHazer) {
        const tFloor = -origin[1] / dir[1];
        if (tFloor > 0.2 && tFloor < 18) {
          const hit: Vec3 = [origin[0] + dir[0] * tFloor, 0.01, origin[2] + dir[2] * tFloor];
          const pHit = proj(hit);
          if (pHit) {
            const spotR = Math.max(8, spec.radius * 0.52 * pHit.scale * (0.55 + tFloor * 0.08));
            const grad = ctx.createRadialGradient(pHit.x, pHit.y, 1, pHit.x, pHit.y, spotR);
            grad.addColorStop(0, `rgba(${r},${g},${b},${(intensity * 0.58).toFixed(3)})`);
            grad.addColorStop(0.55, `rgba(${r},${g},${b},${(intensity * 0.22).toFixed(3)})`);
            grad.addColorStop(1, `rgba(${r},${g},${b},0)`);
            ctx.fillStyle = grad;
            ctx.beginPath();
            ctx.ellipse(pHit.x, pHit.y, spotR, spotR * 0.45, 0, 0, Math.PI * 2);
            ctx.fill();
          }
        }
      }
    }

    // 4b. Haces volumétricos 3D
    for (const item of renderItems) {
      const { f, origin, placement, pOrigin } = item;
      if (!pOrigin) continue;
      const strobeGate =
        f.strobe > 0.05
          ? Math.sin(nowMs * (0.025 + f.strobe * 0.09) + item.index * 0.7) > 0
            ? 1.0
            : 0.08
          : 1.0;
      const intensity = blackout ? 0 : f.dimmer * strobeGate;
      if (intensity <= 0.015) continue;

      const [r, g, b] = mixRgb(f);
      const spec = beamSpreadFor(f.category);

      if (spec.isHazer) {
        const cloudR = Math.max(24, spec.radius * pOrigin.scale * (0.6 + haze * 0.6));
        const gCloud = ctx.createRadialGradient(pOrigin.x, pOrigin.y, 2, pOrigin.x, pOrigin.y, cloudR);
        gCloud.addColorStop(0, `rgba(180,210,255,${(intensity * 0.26).toFixed(3)})`);
        gCloud.addColorStop(1, 'rgba(180,210,255,0)');
        ctx.fillStyle = gCloud;
        ctx.beginPath();
        ctx.arc(pOrigin.x, pOrigin.y, cloudR, 0, Math.PI * 2);
        ctx.fill();
        continue;
      }

      const dir = beamDirection(f.pan, f.tilt, placement.mount);
      let len = spec.length;
      if (dir[1] < -0.04) {
        const tFloor = -origin[1] / dir[1];
        if (tFloor > 0.2 && tFloor < len) len = tFloor;
      }
      const endPt: Vec3 = [origin[0] + dir[0] * len, origin[1] + dir[1] * len, origin[2] + dir[2] * len];
      const pEnd = proj(endPt);
      if (!pEnd) continue;

      const dx = pEnd.x - pOrigin.x;
      const dy = pEnd.y - pOrigin.y;
      const dist2D = Math.hypot(dx, dy) || 1;
      const nx = -dy / dist2D;
      const ny = dx / dist2D;

      const startHalf = Math.max(2.2, 0.12 * pOrigin.scale);
      const endHalf = Math.max(6, spec.radius * pEnd.scale * (0.55 + len * 0.06));
      const beamAlpha = intensity * (0.14 + haze * 0.42);

      if (spec.isLaser) {
        for (let ray = -3; ray <= 3; ray += 1) {
          const frac = ray / 3;
          const ex = pEnd.x + nx * endHalf * frac;
          const ey = pEnd.y + ny * endHalf * frac;
          const gRay = ctx.createLinearGradient(pOrigin.x, pOrigin.y, ex, ey);
          gRay.addColorStop(0, `rgba(${r},${g},${b},${(intensity * 0.92).toFixed(3)})`);
          gRay.addColorStop(1, `rgba(${r},${g},${b},0.02)`);
          ctx.strokeStyle = gRay;
          ctx.lineWidth = 1.6;
          ctx.beginPath();
          ctx.moveTo(pOrigin.x, pOrigin.y);
          ctx.lineTo(ex, ey);
          ctx.stroke();
        }
      } else {
        const coneGrad = ctx.createLinearGradient(pOrigin.x, pOrigin.y, pEnd.x, pEnd.y);
        coneGrad.addColorStop(0, `rgba(${r},${g},${b},${Math.min(0.88, beamAlpha * 1.35).toFixed(3)})`);
        coneGrad.addColorStop(0.55, `rgba(${r},${g},${b},${(beamAlpha * 0.48).toFixed(3)})`);
        coneGrad.addColorStop(1, `rgba(${r},${g},${b},0)`);

        ctx.fillStyle = coneGrad;
        ctx.beginPath();
        ctx.moveTo(pOrigin.x - nx * startHalf, pOrigin.y - ny * startHalf);
        ctx.lineTo(pOrigin.x + nx * startHalf, pOrigin.y + ny * startHalf);
        ctx.lineTo(pEnd.x + nx * endHalf, pEnd.y + ny * endHalf);
        ctx.lineTo(pEnd.x - nx * endHalf, pEnd.y - ny * endHalf);
        ctx.closePath();
        ctx.fill();

        const coreGrad = ctx.createLinearGradient(pOrigin.x, pOrigin.y, pEnd.x, pEnd.y);
        coreGrad.addColorStop(0, `rgba(255,255,255,${(intensity * 0.72).toFixed(3)})`);
        coreGrad.addColorStop(0.45, `rgba(${r},${g},${b},${(beamAlpha * 0.6).toFixed(3)})`);
        coreGrad.addColorStop(1, `rgba(${r},${g},${b},0)`);
        ctx.strokeStyle = coreGrad;
        ctx.lineWidth = Math.max(1.4, startHalf * 0.9);
        ctx.beginPath();
        ctx.moveTo(pOrigin.x, pOrigin.y);
        ctx.lineTo(pEnd.x, pEnd.y);
        ctx.stroke();
      }

      const lensR = Math.max(6, 0.28 * pOrigin.scale);
      const lensGrad = ctx.createRadialGradient(pOrigin.x, pOrigin.y, 1, pOrigin.x, pOrigin.y, lensR);
      lensGrad.addColorStop(0, `rgba(255,255,255,${(intensity * 0.95).toFixed(3)})`);
      lensGrad.addColorStop(0.45, `rgba(${r},${g},${b},${(intensity * 0.65).toFixed(3)})`);
      lensGrad.addColorStop(1, `rgba(${r},${g},${b},0)`);
      ctx.fillStyle = lensGrad;
      ctx.beginPath();
      ctx.arc(pOrigin.x, pOrigin.y, lensR, 0, Math.PI * 2);
      ctx.fill();
    }
    ctx.restore();

    // 4c. Carcasas de fixtures + etiquetas
    const allSelected = selectedIds.length === 0;
    for (const item of renderItems) {
      const { f, index, origin, pOrigin } = item;
      if (!pOrigin) continue;
      const isSelected = allSelected || selectedIds.includes(f.id);
      const isHovered = hoveredFixtureId === f.id || draggingFixtureId === f.id;
      const [r, g, b] = mixRgb(f);
      const bodyR = Math.max(7, Math.min(14, 0.2 * pOrigin.scale));

      nextHits.push({
        id: f.id,
        x: pOrigin.x,
        y: pOrigin.y,
        r: Math.max(18, bodyR + 9),
        worldY: origin[1],
      });

      // Línea guía vertical al piso cuando se arrastra o en modo diseñador con hover
      if (designerMode && isHovered) {
        const pFloor = proj([origin[0], 0, origin[2]]);
        if (pFloor) {
          ctx.save();
          ctx.setLineDash([3, 3]);
          ctx.strokeStyle = 'rgba(167,139,250,0.6)';
          ctx.lineWidth = 1.2;
          ctx.beginPath();
          ctx.moveTo(pOrigin.x, pOrigin.y);
          ctx.lineTo(pFloor.x, pFloor.y);
          ctx.stroke();
          ctx.restore();
        }
      }

      ctx.fillStyle = '#181426';
      ctx.strokeStyle = isHovered ? '#38bdf8' : isSelected ? '#a78bfa' : 'rgba(148,163,184,0.48)';
      ctx.lineWidth = isHovered ? 2.4 : isSelected ? 2 : 1.1;
      ctx.beginPath();
      ctx.arc(pOrigin.x, pOrigin.y, bodyR, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      ctx.fillStyle =
        blackout || f.dimmer <= 0.02
          ? 'rgba(100,116,139,0.5)'
          : `rgb(${r},${g},${b})`;
      ctx.beginPath();
      ctx.arc(pOrigin.x, pOrigin.y, bodyR * 0.52, 0, Math.PI * 2);
      ctx.fill();

      if (showLabels) {
        const tag = designerMode
          ? `#${index + 1} ${f.name} · DMX ${f.address}`
          : `#${index + 1} ${f.name}`;
        ctx.font = '600 10px Inter, system-ui, sans-serif';
        const tw = ctx.measureText(tag).width + 10;
        const tx = pOrigin.x - tw / 2;
        const ty = pOrigin.y - bodyR - 18;
        ctx.fillStyle = isHovered
          ? 'rgba(14,116,144,0.9)'
          : isSelected
            ? 'rgba(91,33,182,0.82)'
            : 'rgba(15,12,28,0.8)';
        ctx.beginPath();
        ctx.roundRect(tx, ty, tw, 15, 4);
        ctx.fill();
        ctx.fillStyle = '#f8fafc';
        ctx.textAlign = 'center';
        ctx.textBaseline = 'middle';
        ctx.fillText(tag, pOrigin.x, ty + 7.5);
      }
    }

    hitTargets = nextHits;

    if (fixtures.length === 0) {
      ctx.fillStyle = 'rgba(226,232,240,0.65)';
      ctx.font = '500 13px Inter, system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.fillText(
        designerMode
          ? 'Crea fixtures en la pestaña Fixtures o Catálogo y arrástralos a este escenario 3D'
          : 'Añadí fixtures en la pestaña Fixtures o Catálogo para verlos en 3D',
        w / 2,
        h / 2,
      );
    }
  }

  onMount(() => {
    let alive = true;
    let rafId = 0;
    let polling = false;

    const poll = async () => {
      if (!alive || frozen || polling) return;
      polling = true;
      try {
        const next = await invoke<FixtureVisualState[]>('lightshow_preview');
        if (alive) fixtures = next;
      } catch {
        // ignore transient errors
      } finally {
        polling = false;
      }
    };

    void poll();
    const pollTimer = setInterval(() => void poll(), 36);

    const frame = (ts: number) => {
      if (!alive) return;
      drawScene(ts);
      rafId = requestAnimationFrame(frame);
    };
    rafId = requestAnimationFrame(frame);

    return () => {
      alive = false;
      clearInterval(pollTimer);
      cancelAnimationFrame(rafId);
    };
  });
</script>

<div class="stage3d-wrap" class:compact class:designer={designerMode}>
  <div class="stage3d-toolbar">
    <div class="stage3d-title">
      <strong>{designerMode ? 'Diseñador de Escenario 3D' : 'Visualizador 3D en vivo'}</strong>
      <small>
        {designerMode
          ? `${fixtures.length} luz(es) · Arrastrá fixtures aquí o movelos en 3D · Clic derecho en una luz para cambiar Universo y DMX`
          : `${fixtures.length} luz(es) · Arrastrá para rotar · Clic derecho en una luz para editar Universo/DMX`}
      </small>
    </div>
    <div class="stage3d-controls">
      <div class="stage3d-group">
        <button class="mini-pill" onclick={() => setCamera('iso')} title="Vista isométrica 3D">3D</button>
        <button class="mini-pill" onclick={() => setCamera('front')} title="Vista frontal">Frente</button>
        <button class="mini-pill" onclick={() => setCamera('top')} title="Vista superior">Arriba</button>
        <button class="mini-pill" onclick={() => setCamera('dj')} title="Vista desde cabina DJ">DJ</button>
      </div>
      <label class="stage3d-haze" title="Densidad de humo para ver los haces 3D">
        <span>Humo</span>
        <input type="range" min="0.1" max="1" step="0.05" bind:value={haze} />
      </label>
      {#if designerMode}
        <button
          class="mini-pill"
          class:active={showMetrics}
          onclick={() => (showMetrics = !showMetrics)}
          title="Mostrar u ocultar cotas en metros de los trusses"
        >
          Metros
        </button>
      {/if}
      <button
        class="mini-pill"
        class:active={showLabels}
        onclick={() => (showLabels = !showLabels)}
        title="Mostrar u ocultar etiquetas #orden y nombre"
      >
        Etiquetas
      </button>
    </div>
  </div>
  <div
    class="stage3d-canvas-box"
    role="application"
    aria-label="Escenario 3D de luces"
    ondragover={onDragOver}
    ondragleave={onDragLeave}
    ondrop={onDrop}
  >
    <canvas
      bind:this={canvasEl}
      class="stage3d-canvas"
      class:hovering-fixture={designerMode && hoveredFixtureId !== null}
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
      oncontextmenu={onContextMenu}
      onwheel={onWheel}
    ></canvas>
    {#if blackout}
      <div class="stage3d-badge blackout">BLACKOUT</div>
    {:else if frozen}
      <div class="stage3d-badge frozen">FREEZE</div>
    {/if}
  </div>
</div>

<style>
  .stage3d-wrap {
    display: flex;
    flex-direction: column;
    gap: 8px;
    background: var(--glass-card, rgba(20, 14, 38, 0.72));
    border: 1px solid var(--border-subtle, rgba(167, 139, 250, 0.18));
    border-radius: 14px;
    padding: 10px 12px;
  }
  .stage3d-wrap.designer {
    flex: 1;
    min-height: 540px;
  }
  .stage3d-toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    justify-content: space-between;
    gap: 8px;
  }
  .stage3d-title {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .stage3d-title strong {
    font-size: 13px;
    color: var(--text-primary, #f8fafc);
  }
  .stage3d-title small {
    font-size: 11px;
    color: var(--text-muted, rgba(226, 232, 240, 0.65));
  }
  .stage3d-controls {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }
  .stage3d-group {
    display: inline-flex;
    gap: 4px;
  }
  .stage3d-haze {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    font-size: 11px;
    color: var(--text-muted, rgba(226, 232, 240, 0.75));
  }
  .stage3d-haze input[type='range'] {
    width: 64px;
  }
  .stage3d-canvas-box {
    position: relative;
    width: 100%;
    height: 290px;
    border-radius: 10px;
    overflow: hidden;
    border: 1px solid rgba(167, 139, 250, 0.16);
    background: #070510;
  }
  .stage3d-wrap.designer .stage3d-canvas-box {
    flex: 1;
    min-height: 460px;
    height: 520px;
  }
  .stage3d-wrap.compact .stage3d-canvas-box {
    height: 230px;
  }
  .stage3d-canvas {
    width: 100%;
    height: 100%;
    display: block;
    cursor: grab;
  }
  .stage3d-canvas.hovering-fixture {
    cursor: move;
  }
  .stage3d-canvas:active {
    cursor: grabbing;
  }
  .stage3d-badge {
    position: absolute;
    top: 10px;
    right: 12px;
    font-size: 11px;
    font-weight: 700;
    letter-spacing: 0.08em;
    padding: 3px 9px;
    border-radius: 999px;
    pointer-events: none;
  }
  .stage3d-badge.blackout {
    background: rgba(239, 68, 68, 0.85);
    color: #fff;
  }
  .stage3d-badge.frozen {
    background: rgba(56, 189, 248, 0.85);
    color: #061224;
  }
  .mini-pill.active {
    background: rgba(139, 92, 246, 0.35);
    border-color: rgba(167, 139, 250, 0.75);
    color: #fff;
  }
</style>
