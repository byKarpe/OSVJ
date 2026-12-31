<script lang="ts">
  import { onMount } from 'svelte';
  import {
    fetchDxvGpuFrame,
    registerDxvLayerCanvas,
    WebGlDxvRenderer,
    type DxvProbeInfo,
  } from './dxvGpu';

  let {
    info,
    layerIndex,
    playing = true,
    speed = 1,
    bpmSync = false,
    bpm = 120,
    playMode = 'loop',
    inPoint = 0,
    outPoint = 1,
    seekRequest,
  }: {
    info: DxvProbeInfo;
    layerIndex: number;
    playing: boolean;
    speed: number;
    bpmSync?: boolean;
    bpm?: number;
    playMode?: 'loop' | 'once' | 'bounce';
    inPoint?: number;
    outPoint?: number;
    seekRequest?: { frac: number; nonce: number };
  } = $props();

  let canvasEl = $state<HTMLCanvasElement | null>(null);
  let lastSeekNonce = -1;
  let playheadFrame = 0;
  let bounceDir = 1;

  onMount(() => {
    const canvas = canvasEl;
    if (!canvas) return;
    if (layerIndex >= 0) registerDxvLayerCanvas(layerIndex, canvas);

    let renderer: WebGlDxvRenderer | null = null;
    try {
      renderer = new WebGlDxvRenderer(canvas);
    } catch {
      return () => {
        if (layerIndex >= 0) registerDxvLayerCanvas(layerIndex, null);
      };
    }

    let alive = true;
    let rafId = 0;
    let lastTs = performance.now();
    let inFlight = false;
    let lastDrawnFrame = -1;
    let useRgbaFallback = !renderer.supportsS3tc;

    const tick = (ts: number) => {
      if (!alive) return;
      rafId = requestAnimationFrame(tick);
      const dt = Math.min(0.1, Math.max(0, (ts - lastTs) / 1000));
      lastTs = ts;

      const total = Math.max(1, info.frames);
      const startF = Math.floor(Math.max(0, Math.min(0.95, inPoint)) * (total - 1));
      const endF = Math.max(startF, Math.floor(Math.max(0.05, Math.min(1, outPoint)) * (total - 1)));

      if (seekRequest && seekRequest.nonce !== lastSeekNonce) {
        lastSeekNonce = seekRequest.nonce;
        playheadFrame = Math.floor(Math.max(0, Math.min(1, seekRequest.frac)) * (total - 1));
      } else if (playing) {
        const bpmFactor = bpmSync ? bpm / 120 : 1;
        const rate = Math.min(4, Math.max(0.1, speed * bpmFactor));
        const step = dt * info.fps * rate;
        if (playMode === 'bounce') {
          playheadFrame += step * bounceDir;
          if (playheadFrame >= endF) {
            playheadFrame = endF;
            bounceDir = -1;
          } else if (playheadFrame <= startF) {
            playheadFrame = startF;
            bounceDir = 1;
          }
        } else if (playMode === 'once') {
          playheadFrame = Math.min(endF, playheadFrame + step);
        } else {
          playheadFrame += step;
          if (playheadFrame > endF || playheadFrame < startF) {
            playheadFrame = startF;
          }
        }
      }

      const targetFrame = Math.max(0, Math.min(total - 1, Math.floor(playheadFrame)));
      if (targetFrame !== lastDrawnFrame && !inFlight) {
        inFlight = true;
        void fetchDxvGpuFrame(info.resolved_path, targetFrame, useRgbaFallback).then((parsed) => {
          inFlight = false;
          if (!alive || !parsed || !renderer) return;
          const ok = renderer.drawFrame(parsed);
          if (!ok && !useRgbaFallback) {
            // Si la GPU/driver rechazó S3TC en runtime, cambiamos automáticamente a RGBA sin pantalla negra
            useRgbaFallback = true;
            lastDrawnFrame = -1;
            return;
          }
          lastDrawnFrame = targetFrame;
        });
      }
    };

    rafId = requestAnimationFrame(tick);

    return () => {
      alive = false;
      cancelAnimationFrame(rafId);
      renderer?.destroy();
      if (layerIndex >= 0) registerDxvLayerCanvas(layerIndex, null);
    };
  });
</script>

<canvas bind:this={canvasEl} class="dxv-gpu-canvas"></canvas>

<style>
  .dxv-gpu-canvas {
    width: 100%;
    height: 100%;
    object-fit: cover;
    display: block;
  }
</style>
