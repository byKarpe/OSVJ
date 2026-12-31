<script lang="ts">
  import { onMount } from 'svelte';
  import { invoke } from '@tauri-apps/api/core';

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

  type StageLayout = 'truss' | 'floor' | 'arch' | 'double';

  let {
    selectedIds = [],
    frozen = false,
    blackout = false,
    onSelectFixture,
    compact = false,
  }: {
    selectedIds?: string[];
    frozen?: boolean;
    blackout?: boolean;
    onSelectFixture?: (id: string) => void;
    compact?: boolean;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let fixtures = $state<FixtureVisualState[]>([]);
  let layout = $state<StageLayout>('truss');
  let haze = $state(0.68);
  let showLabels = $state(true);

  // Cámara orbital 3D (radianes)
  let camYaw = $state(0.42);
  let camPitch = $state(0.32);
  let camDist = $state(12.2);
  let dragging = false;
  let dragMoved = false;
  let lastX = 0;
  let lastY = 0;

  interface HitTarget {
    id: string;
    x: number;
    y: number;
    r: number;
  }
  let hitTargets: HitTarget[] = [];

  function setCamera(preset: 'iso' | 'front' | 'top' | 'dj') {
    if (preset === 'iso') {
      camYaw = 0.42;
      camPitch = 0.32;
      camDist = 12.2;
    } else if (preset === 'front') {
      camYaw = 0.0;
      camPitch = 0.14;
      camDist = 11.5;
    } else if (preset === 'top') {
      camYaw = 0.0;
      camPitch = 1.18;
      camDist = 12.8;
    } else if (preset === 'dj') {
      camYaw = Math.PI;
      camPitch = 0.22;
      camDist = 10.6;
    }
  }

  function onPointerDown(e: PointerEvent) {
    dragging = true;
    dragMoved = false;
    lastX = e.clientX;
    lastY = e.clientY;
    try {
      (e.currentTarget as HTMLElement).setPointerCapture(e.pointerId);
    } catch {
      // ignore
    }
  }

  function onPointerMove(e: PointerEvent) {
    if (!dragging) return;
    const dx = e.clientX - lastX;
    const dy = e.clientY - lastY;
    if (Math.abs(dx) + Math.abs(dy) > 3) dragMoved = true;
    lastX = e.clientX;
    lastY = e.clientY;
    camYaw -= dx * 0.0075;
    camPitch = Math.max(-0.08, Math.min(1.42, camPitch + dy * 0.0065));
  }

  function onPointerUp(e: PointerEvent) {
    if (!dragging) return;
    dragging = false;
    if (!dragMoved && canvasEl && onSelectFixture) {
      const rect = canvasEl.getBoundingClientRect();
      const px = e.clientX - rect.left;
      const py = e.clientY - rect.top;
      let best: HitTarget | null = null;
      let bestDist = Infinity;
      for (const hit of hitTargets) {
        const d = Math.hypot(hit.x - px, hit.y - py);
        if (d <= hit.r && d < bestDist) {
          best = hit;
          bestDist = d;
        }
      }
      if (best) onSelectFixture(best.id);
    }
  }

  function onWheel(e: WheelEvent) {
    e.preventDefault();
    camDist = Math.max(6.0, Math.min(22.0, camDist + e.deltaY * 0.008));
  }

  type Vec3 = [number, number, number];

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
    // Centro del escenario en y = 1.8
    const tx = p[0];
    const ty = p[1] - 1.85;
    const tz = p[2];

    // Rotación yaw (eje Y)
    const rx = tx * cosY - tz * sinY;
    const rz1 = tx * sinY + tz * cosY;

    // Rotación pitch (eje X)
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

  function fixtureOrigin(index: number, count: number, mode: StageLayout): Vec3 {
    const n = Math.max(1, count);
    const u = n === 1 ? 0 : (index / (n - 1)) * 2 - 1; // -1 .. +1
    if (mode === 'truss') {
      return [u * 4.4, 4.35, -2.2];
    }
    if (mode === 'floor') {
      return [u * 4.6, 0.28, -2.5];
    }
    if (mode === 'arch') {
      const angle = u * 1.15;
      return [Math.sin(angle) * 4.5, 2.2 + Math.cos(angle) * 2.5, -2.1 + Math.abs(u) * 0.7];
    }
    // double row: mitad arriba en truss, mitad abajo en escenario
    const topHalf = Math.ceil(n / 2);
    if (index < topHalf) {
      const uu = topHalf === 1 ? 0 : (index / (topHalf - 1)) * 2 - 1;
      return [uu * 4.3, 4.35, -2.35];
    }
    const bottomIdx = index - topHalf;
    const bottomCount = Math.max(1, n - topHalf);
    const uu = bottomCount === 1 ? 0 : (bottomIdx / (bottomCount - 1)) * 2 - 1;
    return [uu * 4.1, 0.28, -1.65];
  }

  function beamDirection(pan: number, tilt: number, mode: StageLayout, isFloor: boolean): Vec3 {
    // Pan 0..1 => -110° .. +110° en plano horizontal
    const yaw = (pan - 0.5) * 2.15;
    // Tilt 0..1 => desde hacia adelante/arriba hasta hacia abajo/escenario
    const pitch = isFloor
      ? 0.25 + (1 - tilt) * 1.15 // desde el piso apunta hacia arriba/público
      : -0.35 - tilt * 1.05; // desde el truss apunta hacia la pista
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

    // Fondo de club / escenario con atmósfera sutil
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

    // 1. Grilla de pista 3D (x: -6..6, z: -4..5)
    for (let x = -6; x <= 6; x += 1) {
      drawLine3D([x, 0, -4], [x, 0, 5], x === 0 ? 'rgba(139,92,246,0.28)' : 'rgba(148,163,184,0.11)', 1);
    }
    for (let z = -4; z <= 5; z += 1) {
      drawLine3D([-6, 0, z], [6, 0, z], z === -2 ? 'rgba(56,189,248,0.22)' : 'rgba(148,163,184,0.11)', 1);
    }

    // 2. Cabina DJ / Tarima trasera
    const boothCorners: [Vec3, Vec3][] = [
      [[-1.8, 0, -3.1], [1.8, 0, -3.1]],
      [[-1.8, 1.1, -3.1], [1.8, 1.1, -3.1]],
      [[-1.8, 0, -2.1], [1.8, 0, -2.1]],
      [[-1.8, 1.1, -2.1], [1.8, 1.1, -2.1]],
      [[-1.8, 0, -3.1], [-1.8, 1.1, -3.1]],
      [[1.8, 0, -3.1], [1.8, 1.1, -3.1]],
      [[-1.8, 0, -2.1], [-1.8, 1.1, -2.1]],
      [[1.8, 0, -2.1], [1.8, 1.1, -2.1]],
      [[-1.8, 1.1, -3.1], [-1.8, 1.1, -2.1]],
      [[1.8, 1.1, -3.1], [1.8, 1.1, -2.1]],
    ];
    for (const [a, b] of boothCorners) {
      drawLine3D(a, b, 'rgba(148,163,184,0.26)', 1.2);
    }

    // 3. Estructura Truss superior y torres laterales
    if (layout === 'truss' || layout === 'double') {
      drawLine3D([-5.2, 4.5, -2.2], [5.2, 4.5, -2.2], 'rgba(203,213,225,0.42)', 2.2);
      drawLine3D([-5.2, 4.2, -2.2], [5.2, 4.2, -2.2], 'rgba(203,213,225,0.25)', 1.4);
      // Torres
      drawLine3D([-5.2, 0, -2.2], [-5.2, 4.5, -2.2], 'rgba(203,213,225,0.34)', 2);
      drawLine3D([5.2, 0, -2.2], [5.2, 4.5, -2.2], 'rgba(203,213,225,0.34)', 2);
      for (let x = -5; x < 5; x += 1) {
        drawLine3D([x, 4.2, -2.2], [x + 1, 4.5, -2.2], 'rgba(148,163,184,0.18)', 1);
      }
    } else if (layout === 'arch') {
      for (let i = 0; i < 16; i += 1) {
        const a1 = ((i / 16) * 2 - 1) * 1.22;
        const a2 = (((i + 1) / 16) * 2 - 1) * 1.22;
        drawLine3D(
          [Math.sin(a1) * 4.7, 2.2 + Math.cos(a1) * 2.6, -2.1 + Math.abs(a1 / 1.22) * 0.7],
          [Math.sin(a2) * 4.7, 2.2 + Math.cos(a2) * 2.6, -2.1 + Math.abs(a2 / 1.22) * 0.7],
          'rgba(203,213,225,0.36)',
          2,
        );
      }
    }

    // 4. Evaluar fixtures y ordenar por profundidad (painter's algorithm)
    const count = fixtures.length;
    const renderItems = fixtures
      .map((f, index) => {
        const origin = fixtureOrigin(index, count, layout);
        const isFloor = origin[1] < 1.0;
        const pOrigin = proj(origin);
        return { f, index, origin, isFloor, pOrigin };
      })
      .filter((item) => item.pOrigin !== null)
      .sort((a, b) => (b.pOrigin!.z) - (a.pOrigin!.z));

    const nextHits: HitTarget[] = [];

    // 4a. Proyecciones en el piso (spotlights) con additive blending
    ctx.save();
    ctx.globalCompositeOperation = 'lighter';
    for (const item of renderItems) {
      const { f, origin, isFloor } = item;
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
      const dir = beamDirection(f.pan, f.tilt, layout, isFloor);

      // Intersección con el piso y = 0 (si apunta hacia abajo)
      if (dir[1] < -0.04 && !spec.isHazer) {
        const tFloor = -origin[1] / dir[1];
        if (tFloor > 0.2 && tFloor < 16) {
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

    // 4b. Haces volumétricos 3D (conos de luz en humo)
    for (const item of renderItems) {
      const { f, origin, isFloor, pOrigin } = item;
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

      const dir = beamDirection(f.pan, f.tilt, layout, isFloor);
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
        // Abanico de 7 rayos láser nítidos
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

        // Núcleo central brillante del haz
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

      // Halo en la lente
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

    // 4c. Carcasas de fixtures + etiquetas de orden (#1, #2, ...)
    const allSelected = selectedIds.length === 0;
    for (const item of renderItems) {
      const { f, index, pOrigin } = item;
      if (!pOrigin) continue;
      const isSelected = allSelected || selectedIds.includes(f.id);
      const [r, g, b] = mixRgb(f);
      const bodyR = Math.max(6, Math.min(13, 0.19 * pOrigin.scale));

      nextHits.push({ id: f.id, x: pOrigin.x, y: pOrigin.y, r: Math.max(16, bodyR + 8) });

      // Carcasa
      ctx.fillStyle = '#181426';
      ctx.strokeStyle = isSelected ? '#a78bfa' : 'rgba(148,163,184,0.45)';
      ctx.lineWidth = isSelected ? 2 : 1.1;
      ctx.beginPath();
      ctx.arc(pOrigin.x, pOrigin.y, bodyR, 0, Math.PI * 2);
      ctx.fill();
      ctx.stroke();

      // Punto de color activo
      ctx.fillStyle =
        blackout || f.dimmer <= 0.02
          ? 'rgba(100,116,139,0.5)'
          : `rgb(${r},${g},${b})`;
      ctx.beginPath();
      ctx.arc(pOrigin.x, pOrigin.y, bodyR * 0.52, 0, Math.PI * 2);
      ctx.fill();

      // Etiqueta con orden y nombre
      if (showLabels) {
        const tag = `#${index + 1} ${f.name}`;
        ctx.font = '600 10px Inter, system-ui, sans-serif';
        const tw = ctx.measureText(tag).width + 10;
        const tx = pOrigin.x - tw / 2;
        const ty = pOrigin.y - bodyR - 18;
        ctx.fillStyle = isSelected ? 'rgba(91,33,182,0.82)' : 'rgba(15,12,28,0.78)';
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

    // Mensaje vacío si no hay fixtures
    if (fixtures.length === 0) {
      ctx.fillStyle = 'rgba(226,232,240,0.65)';
      ctx.font = '500 13px Inter, system-ui, sans-serif';
      ctx.textAlign = 'center';
      ctx.fillText('Añadí fixtures en la pestaña Fixtures o Catálogo para verlos en 3D', w / 2, h / 2);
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

<div class="stage3d-wrap" class:compact>
  <div class="stage3d-toolbar">
    <div class="stage3d-title">
      <strong>Visualizador 3D en vivo</strong>
      <small>{fixtures.length} luz(es) · Arrastrá para rotar · Rueda para zoom · Clic en una luz para seleccionarla</small>
    </div>
    <div class="stage3d-controls">
      <div class="stage3d-group">
        <button class="mini-pill" onclick={() => setCamera('iso')} title="Vista isométrica 3D">3D</button>
        <button class="mini-pill" onclick={() => setCamera('front')} title="Vista frontal">Frente</button>
        <button class="mini-pill" onclick={() => setCamera('top')} title="Vista superior">Arriba</button>
        <button class="mini-pill" onclick={() => setCamera('dj')} title="Vista desde cabina DJ">DJ</button>
      </div>
      <select class="map-select compact" bind:value={layout} title="Disposición física de luces en escenario">
        <option value="truss">Truss superior</option>
        <option value="floor">Piso / Escenario</option>
        <option value="arch">Arco 3D</option>
        <option value="double">Doble fila</option>
      </select>
      <label class="stage3d-haze" title="Densidad de humo para ver los haces 3D">
        <span>Humo</span>
        <input type="range" min="0.1" max="1" step="0.05" bind:value={haze} />
      </label>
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
  <div class="stage3d-canvas-box">
    <canvas
      bind:this={canvasEl}
      class="stage3d-canvas"
      onpointerdown={onPointerDown}
      onpointermove={onPointerMove}
      onpointerup={onPointerUp}
      onpointercancel={onPointerUp}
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
  .stage3d-wrap.compact .stage3d-canvas-box {
    height: 230px;
  }
  .stage3d-canvas {
    width: 100%;
    height: 100%;
    display: block;
    cursor: grab;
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
