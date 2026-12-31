<script lang="ts">
  import { onMount } from 'svelte';
  import { convertFileSrc } from '@tauri-apps/api/core';
  import type { CompositeFx, CompositeLayer, MasterCompositionFx } from './LiveComposite.svelte';
  import { getDxvLayerCanvas } from './dxvGpu';
  import { attachMediaStream } from './liveCapture';

  export interface MappedSliceState {
    name: string;
    enabled: boolean;
    src: [number, number, number, number];
    dst: [number, number, number, number];
    opacity: number;
    softness: number;
    shape: 'rect' | 'ellipse';
    corner: number;
    sourceLayer?: string;
    rotation?: number;
  }

  export interface MappedOutputState {
    name: string;
    width: number;
    height: number;
    test_pattern: boolean;
    slices: MappedSliceState[];
  }

  export interface LayerGroupState {
    id: string;
    name: string;
    color: string;
    opacity: number;
    visible: boolean;
    parentGroupId: string | null;
    layerIndices: number[];
  }

  let {
    layers,
    outputConfig,
    layerGroups = [],
    masterOpacity = 1,
    crossfader = 0.5,
    soloLayer = null,
    playing = false,
    blackout = false,
    bpm = 120,
    isOutputWindow = false,
    masterFx,
    fftLevel = 0,
    reframeOverlayLayer = null,
  }: {
    layers: CompositeLayer[];
    outputConfig: MappedOutputState | null;
    layerGroups?: LayerGroupState[];
    masterOpacity: number;
    crossfader: number;
    soloLayer: number | null;
    playing: boolean;
    blackout: boolean;
    bpm?: number;
    isOutputWindow?: boolean;
    masterFx?: MasterCompositionFx;
    fftLevel?: number;
    reframeOverlayLayer?: number | null;
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let videoRefs: Record<number, HTMLVideoElement | null> = {};
  let imgRefs: Record<number, HTMLImageElement | null> = {};

  function canDisplayMedia(kind: string, path: string | null): boolean {
    if (!path) return false;
    const lower = path.toLowerCase();
    if (lower.includes('osvj\\dxv\\') || lower.includes('osvj/dxv/')) return false;
    return kind === 'video' || kind === 'image' || kind === 'animated';
  }

  function crossfadeGain(side: string, xf: number): number {
    if (side === 'A') return Math.min(1, Math.max(0, (1 - xf) * 2));
    if (side === 'B') return Math.min(1, Math.max(0, xf * 2));
    return 1;
  }

  function canvasBlend(blend: string): GlobalCompositeOperation {
    switch (blend) {
      case 'add':
        return 'lighter';
      case 'multiply':
        return 'multiply';
      case 'screen':
        return 'screen';
      case 'darken':
        return 'darken';
      case 'lighten':
        return 'lighten';
      case 'overlay':
        return 'overlay';
      case 'difference':
        return 'difference';
      case 'exclusion':
        return 'exclusion';
      case 'color-dodge':
        return 'color-dodge';
      case 'color-burn':
        return 'color-burn';
      case 'hard-light':
        return 'hard-light';
      case 'soft-light':
        return 'soft-light';
      default:
        return 'source-over';
    }
  }

  function buildFilter(fx: CompositeFx): string {
    const parts: string[] = [];
    if (Math.abs(fx.brightness - 1) > 0.005) parts.push(`brightness(${fx.brightness.toFixed(2)})`);
    if (Math.abs(fx.contrast - 1) > 0.005) parts.push(`contrast(${fx.contrast.toFixed(2)})`);
    if (Math.abs(fx.saturation - 1) > 0.005) parts.push(`saturate(${fx.saturation.toFixed(2)})`);
    if (Math.abs(fx.hue) > 0.5) parts.push(`hue-rotate(${Math.round(fx.hue)}deg)`);
    if (fx.grayscale > 0.01) parts.push(`grayscale(${Math.round(fx.grayscale * 100)}%)`);
    if (fx.sepia > 0.01) parts.push(`sepia(${Math.round(fx.sepia * 100)}%)`);
    if (fx.blur > 0.05) parts.push(`blur(${fx.blur.toFixed(1)}px)`);
    if (fx.invert > 0.01) parts.push(`invert(${Math.round(fx.invert * 100)}%)`);
    return parts.length > 0 ? parts.join(' ') : 'none';
  }

  function resolveGroupLayerIndices(groupId: string, visited = new Set<string>()): { indices: Set<number>; gain: number } {
    if (visited.has(groupId)) return { indices: new Set(), gain: 1 };
    visited.add(groupId);
    const group = layerGroups.find((g) => g.id === groupId);
    if (!group || !group.visible || group.opacity <= 0.001) {
      return { indices: new Set(), gain: 0 };
    }
    const indices = new Set<number>(group.layerIndices);
    // Incluye recursivamente cualquier sub-grupo asignado a este grupo padre.
    for (const child of layerGroups) {
      if (child.parentGroupId === groupId) {
        const sub = resolveGroupLayerIndices(child.id, visited);
        if (sub.gain > 0.001) {
          for (const idx of sub.indices) indices.add(idx);
        }
      }
    }
    return { indices, gain: group.opacity };
  }

  function filterLayersForRouting(routing: string | undefined): CompositeLayer[] {
    if (!routing || routing === 'composition') return layers;
    if (routing === 'group:A') return layers.filter((l) => l.crossfade === 'A');
    if (routing === 'group:B') return layers.filter((l) => l.crossfade === 'B');
    if (routing.startsWith('grp:')) {
      const groupId = routing.slice(4);
      const resolved = resolveGroupLayerIndices(groupId);
      if (resolved.gain <= 0.001) return [];
      return layers
        .filter((l) => resolved.indices.has(l.index))
        .map((l) => ({ ...l, opacity: l.opacity * resolved.gain }));
    }
    if (routing.startsWith('layer:')) {
      const idx = Number(routing.slice(6));
      return layers.filter((l) => l.index === idx);
    }
    if (routing.startsWith('layers:')) {
      const set = new Set(
        routing
          .slice(7)
          .split(',')
          .map((s) => Number(s.trim()))
          .filter((n) => Number.isInteger(n)),
      );
      return layers.filter((l) => set.has(l.index));
    }
    return layers;
  }

  function routingLabel(routing: string | undefined): string {
    if (!routing || routing === 'composition') return 'Composición';
    if (routing === 'group:A') return 'Bus A';
    if (routing === 'group:B') return 'Bus B';
    if (routing.startsWith('grp:')) {
      const groupId = routing.slice(4);
      const g = layerGroups.find((item) => item.id === groupId);
      return g ? `Grupo: ${g.name}` : 'Grupo';
    }
    if (routing.startsWith('layer:')) return `Capa ${Number(routing.slice(6)) + 1}`;
    if (routing.startsWith('layers:')) {
      return `Capas ${routing
        .slice(7)
        .split(',')
        .map((n) => Number(n) + 1)
        .join('+')}`;
    }
    return 'Composición';
  }

  function bindVideo(node: HTMLVideoElement, params: { idx: number; shouldPlay: boolean; speed: number; loop: boolean }) {
    videoRefs[params.idx] = node;
    function apply(p: typeof params) {
      videoRefs[p.idx] = node;
      node.loop = p.loop;
      const safeRate = Math.min(4, Math.max(0.1, Number.isFinite(p.speed) ? p.speed : 1));
      if (Math.abs(node.playbackRate - safeRate) > 0.01) node.playbackRate = safeRate;
      if (p.shouldPlay) {
        if (node.paused) void node.play().catch(() => {});
      } else if (!node.paused) {
        node.pause();
      }
    }
    apply(params);
    return {
      update(next: typeof params) {
        apply(next);
      },
      destroy() {
        node.pause();
        if (videoRefs[params.idx] === node) delete videoRefs[params.idx];
      },
    };
  }

  function bindImg(node: HTMLImageElement, idx: number) {
    imgRefs[idx] = node;
    return {
      destroy() {
        if (imgRefs[idx] === node) delete imgRefs[idx];
      },
    };
  }

  function drawBuiltin(ctx: CanvasRenderingContext2D, name: string, w: number, h: number, nowSec: number) {
    const lower = name.toLowerCase();
    const grad = ctx.createLinearGradient(0, 0, w, h);
    const shift = (nowSec * 0.25) % 1;
    if (lower.includes('plasma') || lower.includes('espiral')) {
      grad.addColorStop(0, `hsl(${(shift * 360) % 360}, 85%, 45%)`);
      grad.addColorStop(0.5, `hsl(${(shift * 360 + 110) % 360}, 85%, 40%)`);
      grad.addColorStop(1, `hsl(${(shift * 360 + 220) % 360}, 85%, 35%)`);
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);
    } else if (lower.includes('anillos') || lower.includes('rings')) {
      ctx.fillStyle = '#0e0722';
      ctx.fillRect(0, 0, w, h);
      const maxR = Math.hypot(w, h) * 0.6;
      const step = Math.max(16, maxR / 10);
      const offset = (nowSec * 60) % step;
      ctx.strokeStyle = '#c04bff';
      ctx.lineWidth = Math.max(2, step * 0.28);
      for (let r = offset; r < maxR; r += step) {
        ctx.beginPath();
        ctx.arc(w / 2, h / 2, r, 0, Math.PI * 2);
        ctx.stroke();
      }
    } else if (lower.includes('franjas') || lower.includes('stripes')) {
      ctx.fillStyle = '#14082b';
      ctx.fillRect(0, 0, w, h);
      ctx.fillStyle = '#d926aa';
      const stripeW = Math.max(20, w / 12);
      const off = (nowSec * 90) % (stripeW * 2);
      for (let x = -stripeW * 2 + off; x < w + stripeW * 2; x += stripeW * 2) {
        ctx.fillRect(x, 0, stripeW, h);
      }
    } else {
      grad.addColorStop(0, '#7c2ae8');
      grad.addColorStop(0.5, '#d926aa');
      grad.addColorStop(1, '#2bd4ff');
      ctx.fillStyle = grad;
      ctx.fillRect(0, 0, w, h);
    }
  }

  function drawTestCard(
    ctx: CanvasRenderingContext2D,
    w: number,
    h: number,
    title: string,
    pxLabel: string,
    subLabel: string,
  ) {
    ctx.fillStyle = '#0b0e18';
    ctx.fillRect(0, 0, w, h);

    // Rejilla
    const step = Math.max(16, Math.round(Math.min(w, h) / 6));
    ctx.strokeStyle = 'rgba(43, 212, 255, 0.28)';
    ctx.lineWidth = 1;
    ctx.beginPath();
    for (let x = 0; x <= w; x += step) {
      ctx.moveTo(x, 0);
      ctx.lineTo(x, h);
    }
    for (let y = 0; y <= h; y += step) {
      ctx.moveTo(0, y);
      ctx.lineTo(w, y);
    }
    ctx.stroke();

    // Diagonales + cruceta
    ctx.strokeStyle = 'rgba(255, 95, 87, 0.72)';
    ctx.beginPath();
    ctx.moveTo(0, h / 2);
    ctx.lineTo(w, h / 2);
    ctx.moveTo(w / 2, 0);
    ctx.lineTo(w / 2, h);
    ctx.stroke();

    // Círculo central
    ctx.strokeStyle = 'rgba(255, 255, 255, 0.55)';
    ctx.lineWidth = 2;
    ctx.beginPath();
    ctx.arc(w / 2, h / 2, Math.max(8, Math.min(w, h) * 0.28), 0, Math.PI * 2);
    ctx.stroke();

    // Borde exterior cian
    ctx.strokeStyle = '#2bd4ff';
    ctx.lineWidth = Math.max(2, Math.min(w, h) * 0.02);
    ctx.strokeRect(1, 1, w - 2, h - 2);

    // Etiqueta legible proporcional al tamaño del corte
    const fontBase = Math.max(9, Math.min(18, Math.round(Math.min(w, h) * 0.12)));
    const boxW = Math.min(w * 0.9, Math.max(92, fontBase * 11));
    const boxH = Math.min(h * 0.85, fontBase * 4.2);
    ctx.fillStyle = 'rgba(6, 9, 18, 0.86)';
    ctx.fillRect((w - boxW) / 2, (h - boxH) / 2, boxW, boxH);
    ctx.strokeStyle = 'rgba(43, 212, 255, 0.65)';
    ctx.lineWidth = 1;
    ctx.strokeRect((w - boxW) / 2, (h - boxH) / 2, boxW, boxH);

    ctx.textAlign = 'center';
    ctx.textBaseline = 'middle';
    ctx.fillStyle = '#2bd4ff';
    ctx.font = `700 ${Math.max(8, fontBase - 2)}px sans-serif`;
    ctx.fillText(title, w / 2, h / 2 - fontBase * 1.05, boxW - 8);
    ctx.fillStyle = '#ffffff';
    ctx.font = `700 ${fontBase}px sans-serif`;
    ctx.fillText(pxLabel, w / 2, h / 2 + 1, boxW - 8);
    ctx.fillStyle = '#c8d6f0';
    ctx.font = `500 ${Math.max(8, fontBase - 3)}px sans-serif`;
    ctx.fillText(subLabel, w / 2, h / 2 + fontBase * 1.1, boxW - 8);
  }

  function clipSliceShape(ctx: CanvasRenderingContext2D, w: number, h: number, shape: 'rect' | 'ellipse', corner: number) {
    ctx.beginPath();
    if (shape === 'ellipse') {
      ctx.ellipse(0, 0, w / 2, h / 2, 0, 0, Math.PI * 2);
    } else if (corner > 0.01) {
      const r = Math.min(w, h) * Math.min(0.5, corner);
      const x = -w / 2;
      const y = -h / 2;
      ctx.moveTo(x + r, y);
      ctx.arcTo(x + w, y, x + w, y + h, r);
      ctx.arcTo(x + w, y + h, x, y + h, r);
      ctx.arcTo(x, y + h, x, y, r);
      ctx.arcTo(x, y, x + w, y, r);
      ctx.closePath();
    } else {
      ctx.rect(-w / 2, -h / 2, w, h);
    }
    ctx.clip();
  }

  onMount(() => {
    let rafId = 0;
    let lastDraw = 0;
    const compCache = new Map<string, HTMLCanvasElement>();

    function getCompCanvas(key: string, w: number, h: number): HTMLCanvasElement {
      let c = compCache.get(key);
      if (!c) {
        c = document.createElement('canvas');
        compCache.set(key, c);
      }
      if (c.width !== w || c.height !== h) {
        c.width = w;
        c.height = h;
      }
      return c;
    }

    function compositeLayersOnto(
      target: HTMLCanvasElement,
      subset: CompositeLayer[],
      ignoreSolo: boolean,
      nowMs: number,
    ) {
      const ctx = target.getContext('2d');
      if (!ctx) return;
      const w = target.width;
      const h = target.height;
      ctx.clearRect(0, 0, w, h);
      ctx.fillStyle = '#000000';
      ctx.fillRect(0, 0, w, h);

      const nowSec = nowMs / 1000;
      const beatSec = 60 / Math.min(240, Math.max(40, bpm || 120));

      for (const layer of subset) {
        if (!layer.clip || !layer.visible) continue;
        if (!ignoreSolo && soloLayer !== null && soloLayer !== layer.index) continue;
        let alpha = Math.max(
          0,
          Math.min(1, layer.opacity * masterOpacity * crossfadeGain(layer.crossfade, crossfader)),
        );
        if (alpha <= 0.001) continue;

        const fx = layer.fx;
        if (fx.strobe > 0.02 && playing) {
          const period = Math.max(0.05, beatSec / (1 + fx.strobe * 7));
          if (((nowSec / period) % 1) >= 0.5) alpha *= 0.04;
        }

        const pulseScale =
          fx.zoomPulse > 0.02 && playing
            ? 1 + fx.zoomPulse * 0.16 * (1 - ((nowSec / beatSec) % 1))
            : 1;

        ctx.save();
        ctx.globalAlpha = alpha;
        ctx.globalCompositeOperation = canvasBlend(layer.blend);
        ctx.filter = buildFilter(fx);

        const tf = layer.transform;
        const cx = w / 2 + tf.x * w * 0.5;
        const cy = h / 2 + tf.y * h * 0.5;
        const sx = tf.scale * pulseScale * (fx.mirrorX ? -1 : 1);
        const sy = tf.scale * pulseScale * (fx.mirrorY ? -1 : 1);
        ctx.translate(cx, cy);
        ctx.rotate((tf.rotation * Math.PI) / 180);
        ctx.scale(sx, sy);

        const dxvCanvas =
          layer.clip.kind === 'video' || layer.clip.kind === 'ndi'
            ? getDxvLayerCanvas(layer.index)
            : null;
        const vid = videoRefs[layer.index];
        const img = imgRefs[layer.index];
        if (dxvCanvas && dxvCanvas.width > 0 && dxvCanvas.height > 0) {
          const vAspect = dxvCanvas.width / dxvCanvas.height;
          const cAspect = w / h;
          let dw = w;
          let dh = h;
          if (vAspect > cAspect) {
            dw = h * vAspect;
            dh = h;
          } else {
            dw = w;
            dh = w / vAspect;
          }
          ctx.drawImage(dxvCanvas, -dw / 2, -dh / 2, dw, dh);
        } else if (
          (layer.clip.kind === 'video' || layer.clip.kind === 'capture' || layer.clip.kind === 'mobile') &&
          vid &&
          vid.readyState >= 2 &&
          vid.videoWidth > 0
        ) {
          // Ajuste mínimo sin distorsión (contain/cover inteligente según relación de aspecto).
          const vAspect = vid.videoWidth / vid.videoHeight;
          const cAspect = w / h;
          let dw = w;
          let dh = h;
          if (vAspect > cAspect) {
            dw = h * vAspect;
            dh = h;
          } else {
            dw = w;
            dh = w / vAspect;
          }
          ctx.drawImage(vid, -dw / 2, -dh / 2, dw, dh);
        } else if (
          (layer.clip.kind === 'image' || layer.clip.kind === 'animated' || layer.clip.kind === 'stream') &&
          img &&
          img.complete &&
          img.naturalWidth > 0
        ) {
          const iAspect = img.naturalWidth / img.naturalHeight;
          const cAspect = w / h;
          let dw = w;
          let dh = h;
          if (iAspect > cAspect) {
            dw = h * iAspect;
            dh = h;
          } else {
            dw = w;
            dh = w / iAspect;
          }
          ctx.drawImage(img, -dw / 2, -dh / 2, dw, dh);
        } else if (layer.clip.kind === 'solid') {
          ctx.fillStyle = layer.clip.solidColor || '#c04bff';
          ctx.fillRect(-w / 2, -h / 2, w, h);
        } else if (layer.clip.kind === 'text') {
          const text = layer.clip.textContent || layer.clip.name || 'OSVJ';
          const fontSize = Math.max(24, Math.round(h * 0.14));
          ctx.font = `800 ${fontSize}px Inter, system-ui, sans-serif`;
          ctx.textAlign = 'center';
          ctx.textBaseline = 'middle';
          ctx.shadowColor = 'rgba(0,0,0,0.65)';
          ctx.shadowBlur = Math.round(fontSize * 0.18);
          ctx.fillStyle = layer.clip.textColor || '#ffffff';
          ctx.fillText(text, 0, 0, w * 0.9);
        } else if (layer.clip.kind === 'builtin') {
          ctx.save();
          ctx.translate(-w / 2, -h / 2);
          drawBuiltin(ctx, layer.clip.name, w, h, playing ? nowSec * (layer.clip.speed || 1) : 0);
          ctx.restore();
        }
        ctx.restore();

        // Overlays FX por capa (borde neón / viñeta)
        if (fx.border > 0.02) {
          ctx.save();
          ctx.strokeStyle = fx.borderColor || '#c04bff';
          ctx.lineWidth = Math.max(2, fx.border * 18);
          ctx.strokeRect(0, 0, w, h);
          ctx.restore();
        }
      }

      // Efectos globales de composición (Master FX + Audio FFT)
      if (masterFx) {
        const b = (masterFx.brightness ?? 1) + fftLevel * (masterFx.fftBrightness ?? 0) * 0.9;
        const c = masterFx.contrast ?? 1;
        const s = masterFx.saturation ?? 1;
        const hDeg = masterFx.hue ?? 0;
        const inv = masterFx.invert ?? 0;
        const parts: string[] = [];
        if (Math.abs(b - 1) > 0.01) parts.push(`brightness(${b.toFixed(2)})`);
        if (Math.abs(c - 1) > 0.01) parts.push(`contrast(${c.toFixed(2)})`);
        if (Math.abs(s - 1) > 0.01) parts.push(`saturate(${s.toFixed(2)})`);
        if (Math.abs(hDeg) > 0.5) parts.push(`hue-rotate(${Math.round(hDeg)}deg)`);
        if (inv > 0.01) parts.push(`invert(${Math.round(inv * 100)}%)`);
        const strobeDark =
          masterFx.strobe > 0.02 &&
          playing &&
          ((nowSec / Math.max(0.05, beatSec / (1 + masterFx.strobe * 7))) % 1) >= 0.5;
        if (parts.length > 0) {
          ctx.save();
          ctx.filter = parts.join(' ');
          ctx.drawImage(target, 0, 0);
          ctx.restore();
        }
        if (strobeDark) {
          ctx.fillStyle = 'rgba(0,0,0,0.94)';
          ctx.fillRect(0, 0, w, h);
        }
      }
    }

    function renderFrame(nowMs: number) {
      rafId = requestAnimationFrame(renderFrame);
      const minInterval = isOutputWindow ? 16 : 33;
      if (nowMs - lastDraw < minInterval) return;
      lastDraw = nowMs;

      const canvas = canvasEl;
      if (!canvas) return;
      const outW = Math.max(64, outputConfig?.width || 1280);
      const outH = Math.max(64, outputConfig?.height || 720);

      // En preview de Mapeo limitamos a max 800px para mantener 0 lag de CPU; en salida usamos resolución real.
      const maxDim = isOutputWindow ? 1920 : 800;
      const scale = Math.min(1, maxDim / Math.max(outW, outH));
      const cw = Math.max(64, Math.round(outW * scale));
      const ch = Math.max(64, Math.round(outH * scale));
      if (canvas.width !== cw || canvas.height !== ch) {
        canvas.width = cw;
        canvas.height = ch;
      }

      const ctx = canvas.getContext('2d');
      if (!ctx) return;
      ctx.fillStyle = '#000000';
      ctx.fillRect(0, 0, cw, ch);

      if (blackout) return;

      const slices = outputConfig ? outputConfig.slices.filter((s) => s.enabled) : [];
      const nowDate = new Date();
      const pad = (n: number) => String(n).padStart(2, '0');
      const clockStr = `${pad(nowDate.getHours())}:${pad(nowDate.getMinutes())}:${pad(nowDate.getSeconds())}`;

      if (!outputConfig || slices.length === 0) {
        if (outputConfig?.test_pattern) {
          drawTestCard(ctx, cw, ch, outputConfig.name, `${outW} × ${outH} px`, clockStr);
        } else {
          const full = getCompCanvas('composition', cw, ch);
          compositeLayersOnto(full, layers, false, nowMs);
          ctx.drawImage(full, 0, 0);
        }
        return;
      }

      // 1. Pre-compone cada fuente única usando la proporción REAL (sin apaisar/estirar)
      //    calculada a partir de los cortes que consumen esa fuente (dstW/srcW vs dstH/srcH).
      const uniqueRoutings = new Set<string>();
      const routingDims = new Map<string, [number, number]>();
      if (!outputConfig.test_pattern) {
        for (const s of slices) uniqueRoutings.add(s.sourceLayer || 'composition');
        for (const routing of uniqueRoutings) {
          const matching = slices.filter((s) => (s.sourceLayer || 'composition') === routing);
          let aspectSum = 0;
          let aspectCount = 0;
          for (const s of matching) {
            const rotDeg = ((s.rotation ?? 0) % 360 + 360) % 360;
            const swapped = rotDeg === 90 || rotDeg === 270;
            const effDstW = swapped ? s.dst[3] : s.dst[2];
            const effDstH = swapped ? s.dst[2] : s.dst[3];
            const srcW = Math.max(0.005, s.src[2]);
            const srcH = Math.max(0.005, s.src[3]);
            const logicalW = effDstW / srcW;
            const logicalH = effDstH / srcH;
            if (logicalW > 1 && logicalH > 1) {
              aspectSum += logicalW / logicalH;
              aspectCount += 1;
            }
          }
          const logicalAspect = aspectCount > 0 ? Math.max(0.2, Math.min(5, aspectSum / aspectCount)) : cw / Math.max(1, ch);
          const compMax = isOutputWindow ? 1920 : 800;
          const compW = logicalAspect >= 1 ? compMax : Math.max(64, Math.round(compMax * logicalAspect));
          const compH = logicalAspect >= 1 ? Math.max(64, Math.round(compMax / logicalAspect)) : compMax;
          routingDims.set(routing, [compW, compH]);

          const subset = filterLayersForRouting(routing);
          const buf = getCompCanvas(routing, compW, compH);
          compositeLayersOnto(buf, subset, routing !== 'composition', nowMs);
        }
      }

      // 1b. Si está activo «Ver capa sobre cortes» en Mapeo, dibuja primero el vídeo base COMPLETO
      //     semitransparente detrás de los cortes para que el usuario pueda reencuadrarlo sin verlo cortado.
      if (!isOutputWindow && reframeOverlayLayer !== null && !outputConfig.test_pattern) {
        const ovSubset = layers.filter((l) => l.index === reframeOverlayLayer);
        if (ovSubset.length > 0) {
          const ovBuf = getCompCanvas('__reframe_overlay__', cw, ch);
          compositeLayersOnto(ovBuf, ovSubset, true, nowMs);
          ctx.save();
          ctx.globalAlpha = 0.42;
          ctx.drawImage(ovBuf, 0, 0, cw, ch);
          ctx.restore();
        }
      }

      // 2. Dibuja cada corte/cabinet recortando su región exacta `src` hacia su `dst` con rotación!
      for (let i = 0; i < slices.length; i += 1) {
        const s = slices[i];
        const dx = (s.dst[0] / outW) * cw;
        const dy = (s.dst[1] / outH) * ch;
        const dw = Math.max(2, (s.dst[2] / outW) * cw);
        const dh = Math.max(2, (s.dst[3] / outH) * ch);
        const rotDeg = ((s.rotation ?? 0) % 360 + 360) % 360;

        ctx.save();
        ctx.globalAlpha = Math.max(0, Math.min(1, s.opacity));
        ctx.translate(dx + dw / 2, dy + dh / 2);
        clipSliceShape(ctx, dw, dh, s.shape, s.corner);

        if (rotDeg !== 0) {
          ctx.rotate((rotDeg * Math.PI) / 180);
        }
        const swapped = rotDeg === 90 || rotDeg === 270;
        const drawW = swapped ? dh : dw;
        const drawH = swapped ? dw : dh;

        if (outputConfig.test_pattern) {
          ctx.translate(-drawW / 2, -drawH / 2);
          drawTestCard(
            ctx,
            drawW,
            drawH,
            `#${i + 1} · ${s.name || `Corte ${i + 1}`}`,
            `${Math.round(s.dst[2])}×${Math.round(s.dst[3])} px`,
            `${routingLabel(s.sourceLayer)}${rotDeg ? ` · ${rotDeg}°` : ''} · ${clockStr}`,
          );
        } else {
          const routing = s.sourceLayer || 'composition';
          const srcCanvas = compCache.get(routing);
          if (srcCanvas) {
            const sx = Math.max(0, Math.min(1, s.src[0])) * srcCanvas.width;
            const sy = Math.max(0, Math.min(1, s.src[1])) * srcCanvas.height;
            const sw = Math.max(0.005, Math.min(1 - s.src[0], s.src[2])) * srcCanvas.width;
            const sh = Math.max(0.005, Math.min(1 - s.src[1], s.src[3])) * srcCanvas.height;
            ctx.drawImage(srcCanvas, sx, sy, sw, sh, -drawW / 2, -drawH / 2, drawW, drawH);
          }
        }
        ctx.restore();
      }
    }

    rafId = requestAnimationFrame(renderFrame);
    return () => cancelAnimationFrame(rafId);
  });
</script>

<div class="mapped-canvas-wrap" class:output-full={isOutputWindow}>
  <canvas bind:this={canvasEl} class="mapped-canvas"></canvas>

  <!-- Pool único de medios (1 elemento por capa activa, nunca duplicado por cabinet) -->
  <div class="media-pool-hidden" aria-hidden="true">
    {#each layers as layer (layer.index)}
      {#if layer.clip && (layer.clip.kind === 'capture' || layer.clip.kind === 'mobile') && layer.clip.path}
        <video
          muted
          autoplay
          playsinline
          use:attachMediaStream={{
            key: layer.clip.path,
            shouldPlay: playing && !blackout && layer.visible,
          }}
          bind:this={videoRefs[layer.index]}
        ></video>
      {:else if layer.clip && layer.clip.kind === 'stream' && layer.clip.path}
        <img
          src={layer.clip.path}
          alt=""
          crossorigin="anonymous"
          bind:this={imgRefs[layer.index]}
        />
      {:else if layer.clip && canDisplayMedia(layer.clip.kind, layer.clip.path)}
        {@const src = convertFileSrc(layer.clip.path as string)}
        {#if layer.clip.kind === 'video'}
          {#key src}
            <video
              {src}
              muted
              playsinline
              use:bindVideo={{
                idx: layer.index,
                shouldPlay: playing && !blackout && layer.visible,
                speed: layer.clip.speed,
                loop: layer.clip.loop_play,
              }}
            ></video>
          {/key}
        {:else}
          <img {src} alt="" use:bindImg={layer.index} />
        {/if}
      {/if}
    {/each}
  </div>
</div>
